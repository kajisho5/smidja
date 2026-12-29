//! Keyboard and pointer navigation for the native welcome screen.
use super::*;
use crate::library::{self, Entry, Kind};
use std::path::PathBuf;
use volund::view::sheet::ALARM;

const FIRST: i32 = 155;
const STEP: i32 = 51;
const PAGE: usize = 8;

#[derive(Clone)]
pub(super) struct Browser {
    items: Arc<Vec<Entry>>,
    current: usize,
}
impl Browser {
    pub(super) fn scan() -> Result<Self> {
        Ok(Self {
            items: Arc::new(library::scan(Path::new("."))?),
            current: 0,
        })
    }
    fn page(&self) -> usize {
        self.current / PAGE * PAGE
    }
    fn move_to(&mut self, n: usize) {
        self.current = n.min(self.items.len().saturating_sub(1))
    }
    fn open(&self) -> Result<Option<PathBuf>> {
        let Some(row) = self.items.get(self.current) else {
            return Ok(None);
        };
        anyhow::ensure!(
            row.path.symlink_metadata()?.is_file(),
            "File changed / F5 refresh"
        );
        Ok(Some(match row.kind {
            Kind::Session => row.path.clone(),
            _ => library::rescue(&row.path)?,
        }))
    }
    pub(super) fn handle(&mut self, event: &Event) -> Result<Option<PathBuf>> {
        match *event {
            Event::KeyDown {
                keycode: Some(k),
                repeat,
                ..
            } => match k {
                Keycode::Up => self.move_to(self.current.saturating_sub(1)),
                Keycode::Down => self.move_to(self.current + 1),
                Keycode::PageUp => self.move_to(self.current.saturating_sub(PAGE)),
                Keycode::PageDown => self.move_to(self.current + PAGE),
                Keycode::Home => self.move_to(0),
                Keycode::End => self.move_to(self.items.len()),
                Keycode::C if !repeat && !self.items.is_empty() => {
                    return library::rescue(&self.items[self.current].path).map(Some);
                }
                Keycode::F5 if !repeat => *self = Self::scan()?,
                Keycode::Return | Keycode::KpEnter if !repeat => return self.open(),
                _ => {}
            },
            Event::MouseWheel { y, .. } => {
                self.move_to(self.current.saturating_add_signed(-(y.signum() as isize)))
            }
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x: 80..=945,
                y,
                clicks,
                ..
            } if (FIRST..FIRST + PAGE as i32 * STEP).contains(&y) => {
                let index = self.page() + ((y - FIRST) / STEP) as usize;
                if index < self.items.len() {
                    self.current = index;
                    if clicks >= 2 {
                        return self.open();
                    }
                }
            }
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x: 732..=945,
                y: 574..=624,
                ..
            } => return self.open(),
            _ => {}
        }
        Ok(None)
    }
    pub(super) fn draw(&self, to: &mut Sheet, notice: &str) {
        to.line(at(24., 78.), at(1000., 78.), 1., HINT);
        to.text(
            "Sessions and recovery",
            at(80., 124.),
            TITLE,
            INK,
            Side::Left,
        );
        to.text(
            "Newest first    /    F5 refresh    /    Esc back",
            at(945., 124.),
            NAME,
            SOFT,
            Side::Right,
        );
        if self.items.is_empty() {
            to.text(
                "No sessions found. Press Esc to start or drop a file.",
                at(80., 208.),
                NAME,
                SOFT,
                Side::Left,
            );
        }
        for (i, row) in self.items.iter().skip(self.page()).take(PAGE).enumerate() {
            let y = (FIRST + i as i32 * STEP) as f32;
            let active = self.current == self.page() + i;
            to.line(at(80., y), at(945., y), 1., HINT);
            if active {
                to.line(at(81., y + 6.), at(81., y + 45.), 3., ALARM)
            }
            let label = match row.kind {
                Kind::Session => "Session",
                Kind::Autosave => "Autosave",
                Kind::Previous => "Previous",
                Kind::Microphone => "Partial mic",
            };
            to.text(
                label,
                at(96., y + 31.),
                NAME,
                if row.kind == Kind::Session {
                    SOFT
                } else {
                    ALARM
                },
                Side::Left,
            );
            let path = row.original.as_ref().unwrap_or(&row.path);
            let path = path.strip_prefix(".").unwrap_or(path);
            let age = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
                .saturating_sub(row.modified_ms)
                / 60000;
            let when = match age {
                0 => "Just now".into(),
                1..=59 => format!("{age}m ago"),
                60..=1439 => format!("{}h ago", age / 60),
                _ => format!("{}d ago", age / 1440),
            };
            to.text(&when, at(843., y + 31.), UNIT, SOFT, Side::Right);
            to.text(
                &short(&path.to_string_lossy(), 45),
                at(235., y + 31.),
                NAME,
                if active { INK } else { SOFT },
                Side::Left,
            );
            if let Some(n) = row.tracks {
                to.text(
                    &format!("{n} tr"),
                    at(940., y + 31.),
                    UNIT,
                    SOFT,
                    Side::Right,
                );
            }
        }
        if let Some(row) = self.items.get(self.current) {
            to.text(
                &format!(
                    "{} / {}    Up and Down to select    /    Double-click or Enter",
                    self.current + 1,
                    self.items.len()
                ),
                at(80., 602.),
                NAME,
                SOFT,
                Side::Left,
            );
            to.text(
                if row.kind == Kind::Session {
                    "Open session"
                } else {
                    "Recover a copy"
                },
                at(940., 602.),
                NAME,
                ALARM,
                Side::Right,
            );
        }
        to.text(
            &short(
                if notice.is_empty() {
                    "C opens a separate copy and keeps the original files."
                } else {
                    notice
                },
                90,
            ),
            at(80., 650.),
            NAME,
            INK,
            Side::Left,
        );
    }
}
