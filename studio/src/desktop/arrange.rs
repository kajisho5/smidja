//! Gestures only edit an in-memory candidate. Commit the history and display
//! once both the waveform render and the device swap have succeeded.
use super::*;
use crate::midi::Part;
use crate::mix::arrange::{Arrangement, Clip};
use crate::mix::grid::Grid;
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
    pub(super) clips: Vec<Vec<Clip>>,
    pub layout: Vec<Arrangement>,
    pub(super) selected: Option<(usize, usize)>,
    drag: Option<Drag>,
}
type State = (usize, Arrangement, Option<Part>, Option<Grid>);
#[derive(Default)]
pub struct History {
    undo: Vec<State>,
    redo: Vec<State>,
}
pub enum Edit {
    Command(usize, Vec<String>),
    NewMidi,
    Notes(usize, Part),
    Tempo(Box<Grid>),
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
use super::transport::Scale;
impl Drag {
    fn bounds(self, c: Clip, scale: Scale) -> (usize, usize) {
        let (a, b) = (c.start, c.end());
        if self.now == self.x {
            return (a, b);
        }
        let delta = ((self.now as i64 - self.x as i64) * scale.span as i64 / WIDTH as i64) as isize;
        let snap = |t: usize| {
            scale.grid.quantize(
                t.saturating_add_signed(delta)
                    .min(crate::mix::multitrack::LIMIT + 1),
            )
        };
        match self.handle {
            Handle::Left => {
                let l = snap(a);
                (if l >= b { a } else { l.max(a) }, b)
            }
            Handle::Right => {
                let r = snap(b);
                (a, if r <= a { b } else { r.min(b) })
            }
            Handle::Body => {
                let start = snap(a);
                (start, start + c.frames)
            }
        }
    }
}
impl Timeline {
    pub fn range(&self) -> Option<(usize, usize)> {
        let (i, j) = self.selected?;
        let c = self.clips[i].get(j)?;
        Some((c.start, c.end()))
    }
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
    pub fn draw(&self, to: &mut Sheet, row: usize, y: f32, scale: Scale) {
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
                d.bounds(*c, scale)
            } else {
                (c.start, c.end())
            };
            if end <= scale.start || start >= scale.start + scale.span {
                continue;
            }
            let l = scale.pixel(start).max(X as i32) as f32;
            let r = (scale.pixel(end).min((X + WIDTH) as i32) as f32 - 1.).max(l);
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
            let right = c
                .fade_out
                .max(self.clips[i].get(j + 1).map_or(0, |v| v.cross_in));
            let left = c.fade_in.max(c.cross_in);
            if left > 0 && start >= scale.start {
                let edge = (scale.pixel(start + left) as f32).max(l + 4.).min(r);
                to.line(at(l, y + 38.), at(edge, y + 6.), 2., INK);
            }
            if right > 0 && end <= scale.start + scale.span {
                let edge = (scale.pixel(end.saturating_sub(right)) as f32)
                    .min(r - 4.)
                    .max(l);
                to.line(at(edge, y + 6.), at(r, y + 38.), 2., INK);
            }
            for x in [l, r] {
                to.line(at(x, y + 6.), at(x, y + 70.), 1., color);
                if sel {
                    to.line(at(x, y + 29.), at(x, y + 47.), 4., INK);
                }
            }
        }
    }
    pub fn handle(&mut self, event: &Event, top: usize, scale: Scale, frame: usize) -> Response {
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
                    self.selected = None;
                    return Pass;
                }
                let i = row - 1;
                let clips = &self.clips[i];
                let j = clips
                    .iter()
                    .position(|c| scale.pixel(c.start) <= x && x < scale.pixel(c.end()))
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
                    let (l, r) = (scale.pixel(c.start), scale.pixel(c.end()));
                    if x >= X as i32 && (l..=r).contains(&x) {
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
                let (a, b) = d.bounds(c, scale);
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
                keymod,
                repeat: false,
                ..
            } => {
                self.drag = None;
                if keymod
                    .intersects(sdl2::keyboard::Mod::LSHIFTMOD | sdl2::keyboard::Mod::RSHIFTMOD)
                    && let Some((i, j)) = self.selected
                {
                    let num = (j + 1).to_string();
                    let args = match k {
                        Keycode::Delete | Keycode::Backspace => {
                            Some(vec!["ripple-delete".into(), num])
                        }
                        Keycode::LeftBracket => Some(vec!["slip".into(), num, "-480".into()]),
                        Keycode::RightBracket => Some(vec!["slip".into(), num, "480".into()]),
                        _ => None,
                    };
                    if let Some(args) = args {
                        return Apply(Edit::Command(i, args));
                    }
                }
                self.command(k, scale.grid.quantize(frame))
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
            Keycode::F => {
                let Some(c) = self.clips[i].get(j) else {
                    return Pass;
                };
                let n = if c.fade_in != 0 || c.fade_out != 0 {
                    0
                } else {
                    240.min(c.frames / 2)
                };
                vec!["fade".into(), num, n.to_string(), n.to_string()]
            }
            Keycode::J => {
                let n = if self.clips[i].get(j + 1).is_some_and(|c| c.cross_in > 0) {
                    0
                } else {
                    480
                };
                vec!["crossfade".into(), num, n.to_string()]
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
        let mut tempo = matches!(edit, Edit::Tempo(_));
        let changed = match &edit {
            Edit::NewMidi => {
                candidate.midi_track("MIDI")?;
                None
            }
            Edit::Notes(i, part) => {
                part.validate(candidate.grid)?;
                candidate.nodes[*i].source = Source::Midi(part.clone());
                Some(*i)
            }
            Edit::Tempo(g) => {
                candidate.grid = **g;
                Some(0)
            }
            Edit::Import(file) if crate::study::is_patch(file) => {
                let (next, i) = crate::study::candidate(&candidate, Path::new(file), false)?;
                selected = Some((i, 0));
                candidate = next;
                Some(i)
            }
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
                let (i, a, part, grid) = history.last().context("No more edits")?;
                if let Some(old) = grid {
                    candidate.grid.bpm = old.bpm;
                    candidate.grid.changes = old.changes;
                    tempo = true;
                } else {
                    candidate.nodes[*i].arrangement = a.clone();
                    if let Some(p) = part {
                        candidate.nodes[*i].source = Source::Midi(p.clone());
                    }
                    selected = Some((*i, 0));
                }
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
            let previous = (
                i,
                m.nodes[i].arrangement.clone(),
                if let Source::Midi(part) = &m.nodes[i].source {
                    Some(part.clone())
                } else {
                    None
                },
                tempo.then_some(m.grid),
            );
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
            p.view = if matches!(candidate.nodes[i].source, Source::Midi(_)) {
                4
            } else {
                0
            };
            p.top = next.rows.len().saturating_sub(VISIBLE);
            p.rack = next.rack;
            p.levels = next.levels;
            device.lock().cursor.solo = 0;
        }
        let focus = match edit {
            Edit::Import(_) if changed.is_some() => {
                p.view = 4;
                changed
            }
            Edit::NewMidi | Edit::Import(_) => Some(m.nodes.len()),
            Edit::Undo | Edit::Redo => changed,
            _ => None,
        };
        p.roll.refresh(next.roll, focus);
        p.bar.grid = candidate.grid;
        device.lock().monitor.grid = candidate.grid;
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
