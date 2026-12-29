//! Use the output clock, including count-in and time after the arrangement.
use super::*;
use crate::{
    audio::MAX_FRAMES,
    midi::{self, Voice, input::Input},
    mix::grid::Grid,
};
use anyhow::{Context, ensure};
use sdl2::audio::AudioDevice;
pub struct Recording {
    pub start: usize,
    row: usize,
    voice: Voice,
    base: midi::Part,
    input: Input,
    grid: Grid,
    last_tick: usize,
    pub interrupted: bool,
}
pub fn toggle(event: &Event) -> bool {
    matches!(
        event,
        Event::KeyDown {
            keycode: Some(Keycode::B),
            repeat: false,
            ..
        } | Event::MouseButtonDown {
            mouse_btn: MouseButton::Left,
            x: 0..=145,
            y: 573..=617,
            ..
        }
    )
}
impl Recording {
    pub fn open(p: &Panel, device: &mut AudioDevice<Player>) -> Result<Self> {
        ensure!(!p.bar.looping, "Disable loop with L");
        let (row, part) = p.roll.current().context("Press N for MIDI")?;
        let voice = part.voice;
        let mut input = Input::open(midi::Part::empty(p.bar.grid))?;
        let start = device.lock().cursor.frame;
        input.prepare(part, p.bar.grid.tick(start));
        let keyboard = input.keyboard()?;
        // A tempo change can put the session limit between ticks.
        let grid = p.bar.grid;
        let nearest = grid.tick(MAX_FRAMES);
        let last_tick = nearest - usize::from(grid.frame(nearest) > MAX_FRAMES);
        let mut player = device.lock();
        let start = player.cursor.frame;
        ensure!(start < MAX_FRAMES, "Record before 15:00");
        player.monitor.keyboard = keyboard;
        player.monitor.begin_take(start);
        player.cursor.playing = start < p.len;
        Ok(Self {
            start,
            row: *row,
            base: part.clone(),
            voice,
            input,
            grid,
            last_tick,
            interrupted: false,
        })
    }
    pub fn pump(&mut self, device: &mut AudioDevice<Player>, notice: &mut String) -> bool {
        let (pos, counting) = {
            let p = device.lock();
            (p.monitor.recording.unwrap(), p.monitor.counting())
        };
        if pos >= MAX_FRAMES {
            return true;
        }
        let t = (!counting).then(|| midi::tick(self.grid, pos).min(self.last_tick - 1));
        if let Err(e) = self.input.drain(t, |ch, msg| {
            device.lock().monitor.keyboard.message(self.voice, ch, msg)
        }) {
            eprintln!("MIDI stopped: {e:#}");
            self.interrupted = true;
            return true;
        }
        *notice = if counting {
            "Count in / B cancel".into()
        } else {
            format!("MIDI REC   {} notes / B", self.input.take.count())
        };
        false
    }
    pub fn finish(self, device: &mut AudioDevice<Player>) -> Result<arrange::Response> {
        let mut p = device.lock();
        let pos = p.monitor.recording.unwrap().min(MAX_FRAMES);
        p.cursor.playing = false;
        p.monitor.finish_take();
        drop(p);
        ensure!(
            self.input.take.count() > 0,
            if self.interrupted {
                "MIDI input interrupted"
            } else {
                "No notes recorded"
            }
        );
        let part = self
            .input
            .take
            .finish(midi::tick(self.grid, pos).min(self.last_tick), self.grid)?;
        Ok(arrange::Response::Apply(arrange::Edit::Notes(
            self.row,
            self.base.overdub(part, self.grid)?,
        )))
    }
}
