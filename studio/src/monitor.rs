//! Monitor-only clock. Neither the metronome nor audition loops enter the
//! signal graph, the recorded take, or the master file.
use crate::{audio::Frame, mix::grid::Grid};

pub struct Audition {
    pub audio: Vec<Frame>,
    pub start: usize,
    pub offset: usize,
    pub playing: bool,
}
#[derive(Default)]
pub struct Monitor {
    pub keyboard: crate::midi::input::Keyboard,
    pub grid: Grid,
    pub click: bool,
    pub count_in: bool,
    pub audition: Option<Audition>,
    pub recording: Option<usize>,
    pub preview: Option<(Vec<Frame>, usize)>,
    pub(crate) lead_left: usize,
    pub(crate) count_grid: Grid,
}
impl Monitor {
    pub fn begin_take(&mut self, start: usize) -> usize {
        self.preview = None;
        self.recording = Some(start);
        self.count_grid = count_grid(self.grid, start);
        self.lead_left = if self.count_in {
            self.count_grid.at(self.count_grid.beats as usize, 1)
        } else {
            0
        };
        self.lead_left
    }
    pub fn finish_take(&mut self) {
        self.recording = None;
        self.keyboard = Default::default();
        self.lead_left = 0;
    }
    pub fn counting(&self) -> bool {
        self.lead_left > 0
    }
    /// Return the number of output frames filled before the transport starts.
    pub fn lead(&mut self, out: &mut [f32]) -> usize {
        if self.lead_left == 0 {
            return 0;
        }
        let at = self.count_grid.at(self.count_grid.beats as usize, 1) - self.lead_left;
        let n = self.lead_left.min(out.len() / 2);
        ticks(self.count_grid, at, &mut out[..n * 2]);
        self.lead_left -= n;
        n
    }
    pub fn audition(&mut self, mut out: &mut [f32]) -> bool {
        let Some(a) = &mut self.audition else {
            return false;
        };
        if !a.playing {
            return true;
        }
        while out.len() >= 2 {
            let n = (out.len() / 2).min(a.audio.len() - a.offset);
            let (block, rest) = out.split_at_mut(n * 2);
            block.copy_from_slice(a.audio[a.offset..a.offset + n].as_flattened());
            if self.click {
                ticks(self.grid, a.start + a.offset, block)
            }
            for v in block {
                *v = v.clamp(-1., 1.);
            }
            a.offset = (a.offset + n) % a.audio.len();
            out = rest;
        }
        true
    }
    pub fn overlay(&mut self, transport: usize, n: usize, out: &mut [f32]) {
        let (at, n) = if let Some(pos) = &mut self.recording {
            let at = *pos;
            *pos += out.len() / 2;
            (at, out.len() / 2)
        } else {
            (transport, n)
        };
        if let Some((samples, at)) = &mut self.preview {
            let used = (samples.len() - *at).min(out.len() / 2);
            for (dst, v) in out.iter_mut().zip(samples[*at..*at + used].as_flattened()) {
                *dst = (*dst + v).clamp(-1., 1.);
            }
            *at += used;
        }
        self.keyboard.mix(out);
        if self.click {
            ticks(self.grid, at, &mut out[..2 * n]);
        }
    }
}

/// Freeze the signature and quarter-note tempo of the punch point
/// for one bar. Never carry later tempo or meter changes into the count.
pub fn count_grid(grid: Grid, start: usize) -> Grid {
    let tick = grid.tick(start);
    let (beats, unit) = grid.meter(tick);
    Grid {
        beats,
        unit,
        bpm: grid.tempo(tick),
        changes: Default::default(),
        meters: Default::default(),
        ..grid
    }
}

/// Short, decaying pulses. Phase comes from the absolute frame so starting
/// halfway through a pulse or splitting a callback yields the same samples.
pub fn ticks(grid: Grid, at: usize, out: &mut [f32]) {
    let mut beat = grid.beat_at(at);
    let end = at + out.len() / 2;
    loop {
        let t = grid.at(beat, 1);
        if t >= end {
            break;
        }
        let accent = grid.bar_beat(beat).1 == 0;
        let period = if accent { 24 } else { 40 };
        let gain = if accent { 0.27 } else { 0.17 };
        for frame in t.max(at)..(t + 480).min(end) {
            let age = frame - t;
            let env = 1. - age as f32 / 480.;
            let wave = 1. - 4. * (age % period).min(period - age % period) as f32 / period as f32;
            let value = wave * gain * env * env;
            for sample in &mut out[(frame - at) * 2..][..2] {
                *sample = (*sample + value).clamp(-1., 1.);
            }
        }
        beat += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn click_is_block_independent_with_bar_accents() {
        let grid = Grid {
            bpm: 137,
            beats: 7,
            unit: 8,
            snap: 0,
            changes: Default::default(),
            meters: Default::default(),
        };
        let mut all = vec![0.; grid.at(8, 1) * 2];
        let mut parts = all.clone();
        ticks(grid, 0, &mut all);
        for (i, p) in parts.chunks_mut(514).enumerate() {
            ticks(grid, i * 257, p);
        }
        assert_eq!(parts, all);
        assert_eq!(all[0], 0.27);
        assert_eq!(all[2 * grid.at(1, 1)], 0.17);
        assert_eq!(all[2 * grid.at(7, 1)], 0.27);
    }
}
