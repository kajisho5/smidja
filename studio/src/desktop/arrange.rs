//! Gestures only edit an in-memory candidate. Commit the history and display
//! once both the waveform render and the device swap have succeeded.
use super::*;
use crate::mix::arrange::{Arrangement, Clip};
use anyhow::{Context, ensure};
use sdl2::event::WindowEvent;
use std::path::PathBuf;

#[derive(Clone, Copy)]
enum Handle {
    Left,
    Body,
    Right,
}
#[derive(Clone, Copy)]
struct Drag {
    x: i32,
    now: i32,
    handle: Handle,
}
#[derive(Default, Clone)]
pub struct Timeline {
    clips: Vec<Vec<Clip>>,
    pub layout: Vec<Arrangement>,
    selected: Option<(usize, usize)>,
    drag: Option<Drag>,
}
#[derive(Default)]
pub struct History {
    undo: Vec<(usize, Arrangement)>,
    redo: Vec<(usize, Arrangement)>,
}
pub enum Edit {
    Command(usize, Vec<String>),
    Undo,
    Redo,
    Import(String),
    Take(usize, Vec<Frame>),
}
pub enum Response {
    Pass,
    Redraw,
    Apply(Edit),
}
fn pixel(frame: usize, len: usize) -> i32 {
    (X + frame * WIDTH / len) as i32
}
impl Drag {
    fn bounds(self, c: Clip, len: usize) -> (usize, usize) {
        let delta = ((self.now as i64 - self.x as i64) * len as i64 / WIDTH as i64) as isize;
        let (a, b) = (c.start, c.end());
        match self.handle {
            Handle::Left => (a.saturating_add_signed(delta).clamp(a, b - 1), b),
            Handle::Right => (a, b.saturating_add_signed(delta).clamp(a + 1, b)),
            Handle::Body => {
                let start = a.saturating_add_signed(delta);
                (start, start + c.frames)
            }
        }
    }
}
impl Timeline {
    pub fn load(m: &Mix, path: &Path) -> Result<Self> {
        Ok(Self {
            clips: m
                .nodes
                .iter()
                .map(|n| n.clips(path))
                .collect::<Result<_>>()?,
            layout: m.nodes.iter().map(|n| n.arrangement.clone()).collect(),
            ..Default::default()
        })
    }
    pub fn draw(&self, to: &mut Sheet, row: usize, y: f32, len: usize) {
        let Some(i) = row.checked_sub(1) else { return };
        let Some(a) = self.layout.get(i) else { return };
        let focus = self.selected.is_some_and(|(r, _)| r == i);
        if focus {
            to.line(at(16., y + 15.), at(16., y + 61.), 2., INK);
        }
        to.text(
            if a.mute { "Muted" } else { "M" },
            at(190., y + 30.),
            UNIT,
            if a.mute { INK } else { SOFT },
            Side::Right,
        );
        let pan = if a.pan.abs() < 0.01 {
            "C".into()
        } else {
            format!(
                "{} {:.0}",
                if a.pan < 0. { "L" } else { "R" },
                a.pan.abs() * 100.
            )
        };
        to.text(&pan, at(190., y + 53.), UNIT, SOFT, Side::Right);
        for (j, c) in self.clips[i].iter().enumerate() {
            let sel = self.selected == Some((i, j));
            let (start, end) = if sel && let Some(d) = self.drag {
                d.bounds(*c, len)
            } else {
                (c.start, c.end())
            };
            let l = pixel(start, len) as f32;
            let r = (pixel(end, len).min((X + WIDTH) as i32) as f32 - 1.).max(l);
            if l > (X + WIDTH) as f32 {
                continue;
            }
            let color = if sel { INK } else { SOFT };
            to.line(
                at(l, y + 6.),
                at(r, y + 6.),
                if sel { 3. } else { 1. },
                color,
            );
            to.line(
                at(l, y + 70.),
                at(r, y + 70.),
                1.,
                if sel { INK } else { HINT },
            );
            for x in [l, r] {
                to.line(at(x, y + 6.), at(x, y + 70.), 1., color);
                if sel {
                    to.line(at(x, y + 29.), at(x, y + 47.), 4., INK);
                }
            }
        }
    }
    pub fn handle(&mut self, event: &Event, top: usize, len: usize, frame: usize) -> Response {
        use Response::*;
        match *event {
            Event::Window {
                win_event: WindowEvent::FocusLost,
                ..
            }
            | Event::KeyDown {
                keycode: Some(Keycode::Escape),
                ..
            } if self.drag.is_some() => {
                self.drag = None;
                Redraw
            }
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x,
                y,
                ..
            } if (TOP as i32..(TOP + VISIBLE * ROW) as i32).contains(&y) => {
                self.drag = None;
                let row = top + (y as usize - TOP) / ROW;
                if row == 0 || row > self.layout.len() {
                    return Pass;
                }
                let i = row - 1;
                let clips = &self.clips[i];
                let j = clips
                    .iter()
                    .position(|c| pixel(c.start, len) <= x && x < pixel(c.end(), len))
                    .or_else(|| {
                        clips
                            .iter()
                            .position(|c| c.start <= frame && frame < c.end())
                    })
                    .unwrap_or(0);
                self.selected = Some((i, j));
                if (148..X as i32).contains(&x) && (y as usize - TOP) % ROW < 39 {
                    return self.command(Keycode::M, frame);
                }
                if let Some(c) = clips.get(j) {
                    let (l, r) = (pixel(c.start, len), pixel(c.end(), len));
                    if (l..=r).contains(&x) {
                        let grab = 5.min((r - l) / 3);
                        let handle = if x - l < grab {
                            Handle::Left
                        } else if r - x <= grab {
                            Handle::Right
                        } else {
                            Handle::Body
                        };
                        self.drag = Some(Drag { x, now: x, handle });
                    }
                }
                Pass
            }
            Event::MouseMotion { x, .. } if self.drag.is_some() => {
                self.drag.as_mut().unwrap().now = x;
                Redraw
            }
            Event::MouseButtonUp {
                mouse_btn: MouseButton::Left,
                x,
                ..
            } if self.drag.is_some() => {
                let mut d = self.drag.take().unwrap();
                d.now = x;
                let (i, j) = self.selected.unwrap();
                let c = self.clips[i][j];
                let (a, b) = d.bounds(c, len);
                if (a, b) == (c.start, c.end()) {
                    return Redraw;
                }
                let num = (j + 1).to_string();
                let args = match d.handle {
                    Handle::Body => vec!["move".into(), num, a.to_string()],
                    _ => vec!["trim".into(), num, a.to_string(), b.to_string()],
                };
                Apply(Edit::Command(i, args))
            }
            Event::KeyDown {
                keycode: Some(k),
                repeat: false,
                ..
            } => {
                self.drag = None;
                self.command(k, frame)
            }
            _ => Pass,
        }
    }
    fn command(&self, k: Keycode, frame: usize) -> Response {
        use Response::*;
        match k {
            Keycode::Z => return Apply(Edit::Undo),
            Keycode::Y => return Apply(Edit::Redo),
            _ => {}
        }
        let Some((i, j)) = self.selected else {
            return Pass;
        };
        let a = &self.layout[i];
        let num = (j + 1).to_string();
        let args = match k {
            Keycode::X => {
                let index = self.clips[i]
                    .iter()
                    .position(|c| c.start < frame && frame < c.end())
                    .unwrap_or(j);
                vec!["split".into(), (index + 1).to_string(), frame.to_string()]
            }
            Keycode::D => vec!["duplicate".into(), num],
            Keycode::Backspace | Keycode::Delete => vec!["delete".into(), num],
            Keycode::M => vec!["mute".into(), if a.mute { "off" } else { "on" }.into()],
            Keycode::LeftBracket | Keycode::RightBracket => {
                let value =
                    (a.pan * 10.).round() + if k == Keycode::LeftBracket { -1. } else { 1. };
                vec!["pan".into(), (value.clamp(-10., 10.) / 10.).to_string()]
            }
            _ => return Pass,
        };
        Apply(Edit::Command(i, args))
    }
}
impl History {
    pub fn apply(
        &mut self,
        edit: Edit,
        p: &mut Panel,
        m: &mut Mix,
        (path, plugins): (&Path, &[&str]),
        device: &mut sdl2::audio::AudioDevice<Player>,
        engine: &mut engine::Engine,
    ) -> Result<()> {
        let mut candidate = p.rack.apply(m, &p.levels);
        let mut selected = p.timeline.selected;
        let changed = match &edit {
            Edit::Import(file) => {
                candidate.import(path, Path::new(file), 0)?;
                None
            }
            Edit::Take(start, pcm) => {
                candidate.add_audio(path, "Take", pcm, *start)?;
                None
            }
            Edit::Command(i, args) => {
                candidate.nodes[*i]
                    .edit(path, &args.iter().map(String::as_str).collect::<Vec<_>>())?;
                if args[0] == "move" {
                    let target = args[2].parse::<usize>()?;
                    selected = candidate.nodes[*i]
                        .clips(path)?
                        .iter()
                        .position(|c| c.start == target)
                        .map(|j| (*i, j));
                }
                Some(*i)
            }
            Edit::Undo | Edit::Redo => {
                let history = if matches!(edit, Edit::Undo) {
                    &self.undo
                } else {
                    &self.redo
                };
                let (i, a) = history.last().context("No more edits")?;
                candidate.nodes[*i].arrangement = a.clone();
                selected = Some((*i, 0));
                Some(*i)
            }
        };
        let mut timeline = Timeline::load(&candidate, path)?;
        timeline.selected =
            selected.map(|(i, j)| (i, j.min(timeline.clips[i].len().saturating_sub(1))));
        let player = Player::new(&candidate, candidate.render(path, plugins)?);
        let mut next = panel(&candidate, &player);
        drop(player);
        if changed.is_none() {
            next.rack.discover(plugins)?;
        }
        ensure!(next.len > 0, "empty timeline");
        engine.replace(&candidate, path, plugins, device)?;
        if let Some(i) = changed {
            let previous = (i, m.nodes[i].arrangement.clone());
            match edit {
                Edit::Undo => {
                    self.undo.pop();
                    self.redo.push(previous);
                }
                Edit::Redo => {
                    self.redo.pop();
                    self.undo.push(previous);
                }
                _ => {
                    self.redo.clear();
                    self.undo.push(previous);
                    if self.undo.len() > 256 {
                        self.undo.remove(0);
                    }
                }
            }
        } else {
            let i = candidate.nodes.len() - 1;
            timeline.selected = Some((i, 0));
            p.view = 0;
            p.top = next.rows.len().saturating_sub(VISIBLE);
            p.rack = next.rack;
            p.levels = next.levels;
            device.lock().cursor.solo = 0;
        }
        p.timeline = timeline;
        p.rows = next.rows;
        p.len = next.len;
        p.rack.span = p.len;
        *m = candidate;
        Ok(())
    }
}
pub fn export(m: &Mix, path: &Path, plugins: &[&str]) -> Result<PathBuf> {
    let stem = path
        .file_stem()
        .context("invalid source mix")?
        .to_string_lossy();
    for i in 1..=9999 {
        let dest = path.with_file_name(format!("{stem}-{i:03}.wav"));
        if !dest.try_exists()? {
            let master = m.render(path, plugins)?.master;
            crate::project::publish(&dest, false, |file| crate::audio::encode(file, &master))?;
            return Ok(dest);
        }
    }
    anyhow::bail!("no free export filename")
}
