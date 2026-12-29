//! The roll edits source notes. Live and offline rendering use the same part.
use super::arrange::{Edit, Response};
use super::transport::Scale;
use super::*;
use crate::midi::{self, Note, PPQ, Part, Voice};
use anyhow::Context;
use sdl2::audio::AudioDevice;
use volund::view::sheet::ALARM;

const KEYS: i32 = 24;
const STEP: i32 = 16;
const BASE: i32 = 500;
const KEYBOARD: i32 = 146;
#[derive(Clone, Copy)]
enum Tool {
    Draw,
    Move,
    Resize,
    Velocity,
}
#[derive(Clone, Copy)]
struct Drag {
    tool: Tool,
    old: Option<Note>,
    next: Note,
    x: i32,
    y: i32,
}
#[derive(Clone)]
pub struct Roll {
    pub parts: Arc<Vec<(usize, Part)>>,
    channel: u8,
    catalogs: std::collections::BTreeMap<String, midi::soundfont::Catalog>,
    index: usize,
    low: i32,
    selected: Option<Note>,
    drag: Option<Drag>,
}
impl Default for Roll {
    fn default() -> Self {
        Self {
            parts: Arc::default(),
            channel: 0,
            catalogs: Default::default(),
            index: 0,
            low: 48,
            selected: None,
            drag: None,
        }
    }
}
fn label(k: i32) -> String {
    format!(
        "{}{}",
        [
            "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"
        ][k as usize % 12],
        k / 12 - 1
    )
}
fn y_of(key: i32, low: i32) -> i32 {
    BASE - (key - low) * STEP - STEP / 2
}
fn pitch(y: i32, low: i32) -> u8 {
    (low + (BASE - 1 - y.clamp(TOP as i32, BASE - 1)) / STEP) as u8
}
fn bounds(n: Note, s: Scale) -> (i32, i32) {
    let l = s.pixel(midi::frame(s.grid, n.at));
    let r = s.pixel(midi::frame(s.grid, n.end()));
    (l, r.max(l + 3))
}
fn quantum(s: Scale, pos: usize) -> usize {
    if s.grid.snap == 0 {
        1
    } else {
        s.grid.quantum(pos)
    }
}
fn tick(x: i32, s: Scale) -> usize {
    let pos = midi::tick(
        s.grid,
        s.time(x.clamp(X as i32, (X + WIDTH) as i32) as usize),
    );
    if s.grid.snap == 0 {
        pos
    } else {
        s.grid.snap_tick(pos)
    }
}
impl Drag {
    fn update(&mut self, x: i32, y: i32, s: Scale, low: i32) {
        let start = self.next.at;
        match self.tool {
            Tool::Draw => {
                if (x - self.x).abs() > 3 {
                    self.next.len = tick(x, s).saturating_sub(start).max(quantum(s, start));
                }
            }
            Tool::Move => {
                let n = self.old.unwrap();
                self.next.key = (n.key as i32 + pitch(y, low) as i32 - pitch(self.y, low) as i32)
                    .clamp(0, 127) as u8;
                let offset = tick(x, s) as isize - tick(self.x, s) as isize;
                self.next.at = n.at.saturating_add_signed(offset);
            }
            Tool::Resize => {
                if x != self.x {
                    self.next.len = tick(x, s).saturating_sub(start).max(quantum(s, start));
                }
            }
            Tool::Velocity => self.next.velocity = ((570 - y) * 127 / 62).clamp(1, 127) as u8,
        }
    }
}
impl Roll {
    pub fn load(m: &Mix) -> Self {
        let mut roll = Self {
            parts: Arc::new(
                m.nodes
                    .iter()
                    .enumerate()
                    .filter_map(|(i, n)| {
                        if let Source::Midi(p) = &n.source {
                            Some((i, p.clone()))
                        } else {
                            None
                        }
                    })
                    .collect(),
            ),
            ..Self::default()
        };
        for (_, part) in roll.parts.iter() {
            if let Some(key) = &part.sf2
                && !roll.catalogs.contains_key(key)
                && let Ok(bank) = midi::soundfont::Catalog::open(key)
            {
                roll.catalogs.insert(key.clone(), bank);
            }
        }
        roll.select(0);
        roll
    }
    pub fn attach(&self, file: &str) -> Result<(usize, Part)> {
        let (i, part) = self.current().context("Select a MIDI track")?;
        let mut next = part.clone();
        next.sf2 = Some(midi::soundfont::install(Path::new(file))?);
        Ok((*i, next))
    }
    pub fn part(&self, row: usize) -> Option<&Part> {
        self.parts.iter().find(|(i, _)| *i == row).map(|(_, p)| p)
    }
    pub fn current(&self) -> Option<&(usize, Part)> {
        self.parts.get(self.index)
    }
    fn select(&mut self, index: usize) {
        self.index = index;
        self.selected = None;
        self.drag = None;
        if let Some((_, part)) = self.parts.get(index) {
            self.channel = part.notes.first().map_or(0, |n| n.channel);
            let center = part.notes.first().map_or(60, |n| n.key as i32);
            self.low = (center - 10).clamp(0, 128 - KEYS);
        }
    }
    pub fn refresh(&mut self, next: Self, focus: Option<usize>) {
        self.catalogs = next.catalogs;
        self.parts = next.parts;
        self.drag = None;
        if let Some(i) = focus
            && let Some(k) = self.parts.iter().position(|(j, _)| *j == i)
        {
            self.select(k);
        }
        self.cancel();
    }
    pub fn focus(&mut self, m: &Mix, id: &str) -> Result<()> {
        let index = self
            .parts
            .iter()
            .position(|(i, _)| m.nodes[*i].id == id)
            .context("unknown MIDI track")?;
        self.select(index);
        Ok(())
    }
    pub fn cancel(&mut self) {
        self.drag = None;
        if let Some((_, part)) = self.parts.get(self.index)
            && self.selected.is_some_and(|n| !part.notes.contains(&n))
        {
            self.selected = None;
        }
    }
    pub fn draw(&self, to: &mut Sheet, p: &Panel) {
        let s = p.bar.scale(p.len);
        to.text("+ MIDI   N", at(22., 104.), NAME, INK, Side::Left);
        s.ruler(to);
        let Some((_, part)) = self.parts.get(self.index) else {
            to.text(
                "Create a MIDI track",
                at(322., 286.),
                TITLE,
                INK,
                Side::Left,
            );
            to.text(
                "Press N or drop a .mid file to start editing notes.",
                at(322., 326.),
                NAME,
                SOFT,
                Side::Left,
            );
            return;
        };
        to.line(at(0., 116.), at(1000., 116.), 1., HINT);
        let top = self.index / 6 * 6;
        for (j, (i, _)) in self.parts.iter().enumerate().skip(top).take(6) {
            let y = 145. + (j - top) as f32 * 32.;
            if self.index == j {
                to.line(at(11., y - 15.), at(11., y + 2.), 3., INK);
            }
            to.text(
                &short(&p.rows[*i + 1].id, 12),
                at(22., y),
                NAME,
                if self.index == j { INK } else { SOFT },
                Side::Left,
            );
        }
        to.text("<   Tracks   >", at(22., 343.), UNIT, SOFT, Side::Left);
        if let Some(catalog) = part.sf2.as_ref().and_then(|k| self.catalogs.get(k)) {
            let (_, number, name) = catalog.initial(part, self.channel);
            to.text(
                &format!("BANK  CH < {:02} >", self.channel + 1),
                at(17., 380.),
                UNIT,
                SOFT,
                Side::Left,
            );
            to.text(
                &format!("<   {:03}   >", number + 1),
                at(17., 402.),
                NAME,
                INK,
                Side::Left,
            );
            to.text(&short(name, 15), at(17., 421.), UNIT, INK, Side::Left);
        } else {
            to.text("VOICE V   Drop bank", at(22., 385.), UNIT, SOFT, Side::Left);
            to.text(
                &format!("{:?}   >", part.voice),
                at(22., 409.),
                NAME,
                INK,
                Side::Left,
            );
        }
        to.text("+ 1 bar", at(22., 457.), NAME, INK, Side::Left);
        to.text(
            &format!(
                "{} note{}",
                part.notes.len(),
                if part.notes.len() == 1 { "" } else { "s" }
            ),
            at(22., 485.),
            UNIT,
            SOFT,
            Side::Left,
        );
        to.text("Quantize   Q", at(22., 516.), NAME, INK, Side::Left);
        to.text("MIDI out   I", at(22., 554.), NAME, INK, Side::Left);
        let selected = self.drag.map(|d| d.next).or(self.selected);
        for key in self.low..self.low + KEYS {
            let y = y_of(key, self.low) as f32;
            let black = matches!(key % 12, 1 | 3 | 6 | 8 | 10);
            if black {
                to.line(at(X as f32, y), at(1000., y), 15., HINT.times(0.32));
            }
            to.line(
                at(KEYBOARD as f32, y),
                at(204., y),
                15.,
                if selected.is_some_and(|n| n.key as i32 == key) {
                    ALARM
                } else if black {
                    HINT
                } else {
                    INK.times(0.78)
                },
            );
            if key % 12 == 0 {
                to.text(
                    &label(key),
                    at(195., y + 4.),
                    UNIT,
                    volund::view::sheet::GROUND,
                    Side::Right,
                );
            }
            to.line(
                at(X as f32, y + 8.),
                at(1000., y + 8.),
                1.,
                if key % 12 == 0 {
                    HINT
                } else {
                    HINT.times(0.45)
                },
            );
        }
        to.line(at(145., 501.), at(1000., 501.), 1., HINT);
        let velocity_y = if part.controls.is_empty() { 540. } else { 519. };
        to.text("VEL", at(156., velocity_y), UNIT, SOFT, Side::Left);
        // Other parts remain visible but never participate in hit testing.
        for (i, (_, other)) in self.parts.iter().enumerate() {
            if i == self.index {
                continue;
            }
            for &n in &other.notes {
                let (l, r) = bounds(n, s);
                if r <= X as i32
                    || l >= 1000
                    || !(self.low..self.low + KEYS).contains(&(n.key as i32))
                {
                    continue;
                }
                let y = y_of(n.key as i32, self.low) as f32;
                to.line(
                    at(l.max(X as i32) as f32, y),
                    at((r - 1).min(1000) as f32, y),
                    10.,
                    HINT,
                );
            }
        }
        for &n in part
            .notes
            .iter()
            .filter(|&&n| !self.drag.is_some_and(|d| d.old == Some(n)))
            .chain(self.drag.as_ref().map(|d| &d.next))
        {
            let (l, r) = bounds(n, s);
            if r <= X as i32 || l >= 1000 {
                continue;
            }
            let color = if selected == Some(n) {
                ALARM
            } else {
                INK.times(0.48 + 0.52 * n.velocity as f32 / 127.)
            };
            if (self.low..self.low + KEYS).contains(&(n.key as i32)) {
                let y = y_of(n.key as i32, self.low) as f32;
                let a = l.max(X as i32) as f32;
                let b = (r - 1).min(1000) as f32;
                to.line(at(a, y), at(b.max(a + 1.), y), 12., color);
                if b - a > 40. {
                    to.text(
                        &label(n.key as i32),
                        at(a + 4., y + 4.),
                        MARKS,
                        volund::view::sheet::GROUND,
                        Side::Left,
                    );
                }
            }
            if l >= X as i32 && selected.is_none_or(|v| v.at != n.at || v == n) {
                to.line(
                    at(l as f32 + 2., 569.),
                    at(l as f32 + 2., 569. - 61. * n.velocity as f32 / 127.),
                    4.,
                    color,
                );
            }
        }
        to.line(at(0., 572.), at(W as f32, 572.), 1., HINT);
        to.text("MIDI REC   B", at(22., 600.), NAME, INK, Side::Left);
        to.text(
            if part.sf2.is_some() {
                "Bank   Channel / initial preset     V  Built-in     Z / Y  Undo / redo"
            } else {
                "Drop SF2 / SF3 / SFZ     Drag / resize    D Copy    Z / Y Undo / redo"
            },
            at(158., 600.),
            UNIT,
            SOFT,
            Side::Left,
        );
        if !part.controls.is_empty() {
            let mut bend = [0i16; 16];
            let mut pedal = [false; 16];
            let mut last = [X as f32; 16];
            let mut lane = |ch: usize, x: f32, b: i16, p: bool| {
                if x <= last[ch] {
                    return;
                }
                let y = 530. - b as f32 / 8192. * 21.;
                if b != 0 {
                    to.line(at(last[ch], y), at(x, y), 2., INK);
                }
                if p {
                    to.line(at(last[ch], 565.), at(x, 565.), 3., ALARM);
                }
                last[ch] = x;
            };
            for point in &part.controls {
                let ch = point.channel as usize;
                let x = s.pixel(midi::frame(s.grid, point.at)).clamp(X as i32, 1000) as f32;
                lane(ch, x, bend[ch], pedal[ch]);
                match point.value {
                    midi::Change::Program(_) | midi::Change::Bank(_) | midi::Change::BankLsb(_) => {
                    }
                    midi::Change::Pedal(v) => pedal[ch] = v >= 64,
                    midi::Change::Bend(v) => bend[ch] = v,
                }
            }
            let end = s
                .pixel(midi::frame(s.grid, part.length))
                .clamp(X as i32, 1000) as f32;
            for ch in 0..16 {
                lane(ch, end, bend[ch], pedal[ch])
            }
            to.text("BEND", at(156., 541.), UNIT, SOFT, Side::Left);
            to.text("PED", at(156., 564.), UNIT, ALARM, Side::Left);
        }
        if let Some(n) = selected {
            to.text(
                &format!(
                    "{}    Vel {}    {} ticks",
                    label(n.key as i32),
                    n.velocity,
                    n.len
                ),
                at(998., 600.),
                UNIT,
                INK,
                Side::Right,
            );
        }
    }

    fn change(&mut self, old: Option<Note>, new: Option<Note>) -> Result<Response> {
        let (row, current) = &self.parts[self.index];
        let mut part = current.clone();
        if let Some(n) = old {
            let i = part
                .notes
                .iter()
                .position(|item| *item == n)
                .context("Select a note")?;
            part.notes.remove(i);
        }
        if let Some(n) = new {
            part.length = part.length.max(n.end());
            part.notes.push(n);
            part.notes.sort_by_key(|n| (n.at, n.key, n.channel));
        }
        self.selected = new;
        Ok(Response::Apply(Edit::Notes(*row, part)))
    }
    pub fn handle(
        &mut self,
        event: &Event,
        s: Scale,
        device: &mut AudioDevice<Player>,
    ) -> Result<Response> {
        self.edit_event(event, s, |preview| {
            let old = device.lock().monitor.preview.replace((preview, 0));
            drop(old);
            Ok(())
        })
    }
    pub fn edit_event(
        &mut self,
        event: &Event,
        s: Scale,
        mut audition: impl FnMut(Vec<Frame>) -> Result<()>,
    ) -> Result<Response> {
        use Response::*;
        if matches!(
            event,
            Event::KeyDown {
                keycode: Some(Keycode::N),
                repeat: false,
                ..
            } | Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x: 0..=145,
                y: 79..=115,
                ..
            }
        ) {
            return Ok(Apply(Edit::NewMidi));
        }
        if matches!(
            event,
            Event::KeyDown {
                keycode: Some(Keycode::Z | Keycode::Y),
                repeat: false,
                ..
            }
        ) {
            self.drag = None;
            return Ok(Apply(
                if matches!(
                    event,
                    Event::KeyDown {
                        keycode: Some(Keycode::Z),
                        ..
                    }
                ) {
                    Edit::Undo
                } else {
                    Edit::Redo
                },
            ));
        }
        let Some((row, part)) = self.parts.get(self.index) else {
            return Ok(Pass);
        };
        match *event {
            Event::KeyDown {
                keycode: Some(Keycode::Escape),
                ..
            } if self.drag.is_some() => {
                self.drag = None;
                Ok(Redraw)
            }
            Event::Window {
                win_event: sdl2::event::WindowEvent::FocusLost,
                ..
            } => {
                self.drag = None;
                Ok(Redraw)
            }
            Event::MouseWheel { y, .. } => {
                self.low = (self.low + y.clamp(-20, 20) * 2).clamp(0, 128 - KEYS);
                Ok(Redraw)
            }
            Event::MouseMotion { x, y, .. } if self.drag.is_some() => {
                self.drag.as_mut().unwrap().update(x, y, s, self.low);
                Ok(Redraw)
            }
            Event::MouseButtonUp {
                mouse_btn: MouseButton::Left,
                x,
                y,
                ..
            } if self.drag.is_some() => {
                let mut d = self.drag.take().unwrap();
                d.update(x, y, s, self.low);
                if Some(d.next) == d.old {
                    return Ok(Redraw);
                }
                self.change(d.old, Some(d.next))
            }
            Event::KeyDown {
                keycode: Some(Keycode::Q),
                repeat: false,
                ..
            }
            | Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x: 0..=145,
                y: 496..=517,
                ..
            } => {
                let mut next = part.clone();
                next.edit(s.grid, &["quantize"])?;
                if next == *part {
                    return Ok(Redraw);
                }
                Ok(Apply(Edit::Notes(*row, next)))
            }
            Event::KeyDown {
                keycode: Some(k @ (Keycode::Up | Keycode::Down)),
                keymod,
                repeat: false,
                ..
            } if keymod
                .intersects(sdl2::keyboard::Mod::LSHIFTMOD | sdl2::keyboard::Mod::RSHIFTMOD) =>
            {
                let mut next = part.clone();
                next.edit(
                    s.grid,
                    &["transpose", if k == Keycode::Up { "1" } else { "-1" }],
                )?;
                Ok(Apply(Edit::Notes(*row, next)))
            }
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x: x @ 0..=145,
                y: y @ 365..=428,
                ..
            } if part.sf2.is_some() => {
                let forward = x >= 70;
                if y < 389 {
                    self.channel = (self.channel + if forward { 1 } else { 15 }) % 16;
                    self.selected = None;
                    return Ok(Redraw);
                }
                let mut next = part.clone();
                let key = part.sf2.as_ref().unwrap();
                self.catalogs.get(key).context("Missing SF2")?.step(
                    &mut next,
                    self.channel,
                    forward,
                )?;
                next.validate(s.grid)?;
                Ok(Apply(Edit::Notes(*row, next)))
            }
            Event::KeyDown {
                keycode: Some(Keycode::V),
                repeat: false,
                ..
            }
            | Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x: 0..=145,
                y: 365..=428,
                ..
            } => {
                let mut part = part.clone();
                if part.sf2.take().is_some() {
                    return Ok(Apply(Edit::Notes(*row, part)));
                }
                part.voice = match part.voice {
                    Voice::Keys => Voice::Bass,
                    Voice::Bass => Voice::Pad,
                    Voice::Pad => Voice::Keys,
                };
                Ok(Apply(Edit::Notes(*row, part)))
            }
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x: 0..=145,
                y: 429..=472,
                ..
            } => {
                let mut part = part.clone();
                part.length += midi::bar(s.grid);
                Ok(Apply(Edit::Notes(*row, part)))
            }
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x: x @ 0..=145,
                y: y @ 116..=355,
                ..
            } => {
                let i = if y < 320 {
                    self.index / 6 * 6 + ((y - 120).max(0) / 32) as usize
                } else if x < 70 {
                    self.index.saturating_sub(1)
                } else {
                    self.index + 1
                };
                self.select(i.min(self.parts.len() - 1));
                Ok(Redraw)
            }
            Event::MouseButtonDown {
                x, y, mouse_btn, ..
            } if (KEYBOARD..=1000).contains(&x) && (116..=570).contains(&y) => {
                self.drag = None;
                let key = pitch(y, self.low);
                let hit = part
                    .notes
                    .iter()
                    .rev()
                    .find(|n| {
                        let (l, r) = bounds(**n, s);
                        if y >= BASE {
                            (l - x).abs() <= 5
                        } else {
                            key == n.key && x >= l && x < r
                        }
                    })
                    .copied();
                let hit = if y >= BASE {
                    self.selected
                        .filter(|n| (bounds(*n, s).0 - x).abs() <= 5)
                        .or(hit)
                } else {
                    hit
                };
                if mouse_btn == MouseButton::Right && x >= X as i32 {
                    return if let Some(n) = hit {
                        self.change(Some(n), None)
                    } else {
                        Ok(Redraw)
                    };
                }
                if mouse_btn != MouseButton::Left {
                    return Ok(Redraw);
                }
                if y < BASE {
                    let velocity = hit.map_or(98, |n| n.velocity);
                    let preview = if let Some(hash) = &part.sf2 {
                        let ch = hit.map_or(self.channel, |n| n.channel);
                        let at = hit.map_or_else(|| tick(x, s), |n| n.at);
                        let mut synth = midi::soundfont::Monitor::open(part, hash, at)?;
                        synth.message(
                            ch,
                            midly::MidiMessage::NoteOn {
                                key: key.into(),
                                vel: velocity.into(),
                            },
                        )?;
                        let mut sound = vec![[0.; 2]; 12000];
                        synth.mix(&mut sound[..9600]);
                        synth.message(
                            ch,
                            midly::MidiMessage::NoteOff {
                                key: key.into(),
                                vel: 0.into(),
                            },
                        )?;
                        synth.mix(&mut sound[9600..]);
                        for (i, f) in sound.iter_mut().rev().enumerate() {
                            for v in f {
                                *v = if v.is_finite() {
                                    v.clamp(-1., 1.) * (i.min(240) as f32 / 240.)
                                } else {
                                    0.
                                };
                            }
                        }
                        sound
                    } else {
                        midi::preview(part.voice, key, velocity)
                    };
                    audition(preview)?;
                }
                if x < X as i32 {
                    return Ok(Redraw);
                }
                let tool = if y >= BASE {
                    if hit.is_none() {
                        return Ok(Redraw);
                    }
                    Tool::Velocity
                } else if let Some(n) = hit {
                    if bounds(n, s).1 - x <= 6 {
                        Tool::Resize
                    } else {
                        Tool::Move
                    }
                } else {
                    Tool::Draw
                };
                let pos = tick(x, s);
                let next = hit.unwrap_or(Note {
                    at: pos,
                    len: if s.grid.snap == 0 {
                        PPQ / 2
                    } else {
                        quantum(s, pos)
                    },
                    key,
                    velocity: 98,
                    channel: if part.sf2.is_some() { self.channel } else { 0 },
                });
                self.selected = hit;
                self.drag = Some(Drag {
                    tool,
                    old: hit,
                    next,
                    x,
                    y,
                });
                Ok(Redraw)
            }
            Event::KeyDown {
                keycode: Some(k),
                repeat: false,
                ..
            } if self.selected.is_some() => {
                let n = self.selected.unwrap();
                match k {
                    Keycode::Delete | Keycode::Backspace => self.change(Some(n), None),
                    Keycode::D => self.change(None, Some(Note { at: n.end(), ..n })),
                    Keycode::LeftBracket | Keycode::RightBracket => {
                        let velocity = n
                            .velocity
                            .saturating_add_signed(if k == Keycode::LeftBracket { -5 } else { 5 })
                            .clamp(1, 127);
                        self.change(Some(n), Some(Note { velocity, ..n }))
                    }
                    _ => Ok(Pass),
                }
            }
            _ => Ok(Pass),
        }
    }
}

pub fn export(m: &Mix, path: &Path) -> Result<String> {
    let stem = path
        .file_stem()
        .context("session filename")?
        .to_string_lossy();
    for n in 1..=9999 {
        let name = format!("{stem}-{n:03}.mid");
        let dest = path.with_file_name(&name);
        if !dest.try_exists()? {
            m.write_midi(&dest)?;
            return Ok(name);
        }
    }
    anyhow::bail!("No free MIDI file name")
}
