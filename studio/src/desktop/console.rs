//! Fader gestures form a single undo step. Saving never replaces the original mix.
use super::{Panel, ROW, TOP, VISIBLE};
use crate::mix::Mix;
use anyhow::{Context, Result};
use sdl2::{event::Event, keyboard::Keycode, mouse::MouseButton};
use std::path::{Path, PathBuf};

pub const LEFT: i32 = 340;
pub const RIGHT: i32 = 740;

#[derive(Default)]
pub struct Editor {
    drag: Option<(usize, f32)>,
    undo: Vec<(usize, f32)>,
    redo: Vec<(usize, f32)>,
}
pub enum Action {
    None,
    Level(usize),
    Save,
}

fn amplitude(x: i32) -> f32 {
    let d = (x.clamp(LEFT, RIGHT) - LEFT) as f32 / ((RIGHT - LEFT) / 2) as f32;
    d * d
}
pub fn position(level: f32) -> f32 {
    LEFT as f32 + level.sqrt() * ((RIGHT - LEFT) / 2) as f32
}
impl Editor {
    fn finish(&mut self, levels: &[f32]) {
        if let Some((i, old)) = self.drag.take()
            && levels[i] != old
        {
            self.undo.push((i, old));
            self.redo.clear();
        }
    }
    pub fn handle(&mut self, event: &Event, p: &mut Panel) -> Action {
        match *event {
            Event::MouseButtonUp {
                mouse_btn: MouseButton::Left,
                ..
            }
            | Event::Window {
                win_event: sdl2::event::WindowEvent::FocusLost,
                ..
            } => {
                self.finish(&p.levels);
            }
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x,
                y,
                clicks,
                ..
            } => {
                self.finish(&p.levels);
                if (548..=755).contains(&x) && (10..=70).contains(&y) {
                    return Action::Save;
                }
                if p.view == 1
                    && (LEFT - 10..=RIGHT + 10).contains(&x)
                    && (TOP as i32..(TOP + VISIBLE * ROW) as i32).contains(&y)
                {
                    let row = p.top + (y as usize - TOP) / ROW;
                    if row > 0 && row <= p.levels.len() {
                        let i = row - 1;
                        self.drag = Some((i, p.levels[i]));
                        p.levels[i] = if clicks >= 2 { 1. } else { amplitude(x) };
                        return Action::Level(i);
                    }
                }
            }
            Event::MouseMotion { x, .. } if p.view == 1 => {
                if let Some((i, _)) = self.drag {
                    p.levels[i] = amplitude(x);
                    return Action::Level(i);
                }
            }
            Event::KeyDown {
                keycode: Some(key),
                repeat: false,
                ..
            } => {
                self.finish(&p.levels);
                let (from, to) = match key {
                    Keycode::S => return Action::Save,
                    Keycode::Z => (&mut self.undo, &mut self.redo),
                    Keycode::Y => (&mut self.redo, &mut self.undo),
                    _ => return Action::None,
                };
                if let Some((i, gain)) = from.pop() {
                    to.push((i, p.levels[i]));
                    p.levels[i] = gain;
                    return Action::Level(i);
                }
            }
            _ => {}
        }
        Action::None
    }
}

pub fn save(mix: &Mix, path: &Path, levels: &[f32]) -> Result<PathBuf> {
    let stem = path
        .file_stem()
        .context("invalid source mix")?
        .to_string_lossy();
    for i in 1..=9999 {
        let dest = path.with_file_name(format!("{stem}-{i:03}.json"));
        if !dest.try_exists()? {
            mix.save_levels(path, &dest, levels)?;
            return Ok(dest);
        }
    }
    anyhow::bail!("no free mix filename")
}
