//! Step changes of quarter-note tempo. Musical positions are mapped directly to
//! PCM frames, never by repeatedly adding a rounded period.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use crate::midi::PPQ;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tempo {
    pub tick: u32,
    pub bpm: u16,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<Tempo>", into = "Vec<Tempo>")]
pub struct Changes {
    points: [Tempo; 24],
    len: u8,
}
impl Changes {
    pub fn points(&self) -> &[Tempo] {
        &self.points[..self.len as usize]
    }
    pub fn empty(&self) -> bool {
        self.len == 0
    }
}
impl TryFrom<Vec<Tempo>> for Changes {
    type Error = anyhow::Error;
    fn try_from(points: Vec<Tempo>) -> Result<Self> {
        let mut v = Self::default();
        ensure!(points.len() <= v.points.len(), "up to 24 tempo changes");
        let mut last = 0;
        for p in &points {
            ensure!(
                p.tick > last && p.tick <= 6_000 * PPQ as u32 && (20..=400).contains(&p.bpm),
                "bad tempo map"
            );
            last = p.tick;
        }
        v.points[..points.len()].copy_from_slice(&points);
        v.len = points.len() as u8;
        Ok(v)
    }
}
impl From<Changes> for Vec<Tempo> {
    fn from(c: Changes) -> Self {
        c.points().to_vec()
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Grid {
    pub bpm: u16,
    #[serde(default, skip_serializing_if = "Changes::empty")]
    pub changes: Changes,
    pub beats: u8,
    pub unit: u8,
    /// Subdivisions per notated beat, or zero for free placement.
    pub snap: u8,
}
impl Default for Grid {
    fn default() -> Self {
        Self {
            bpm: 120,
            beats: 4,
            unit: 4,
            snap: 0,
            changes: Default::default(),
        }
    }
}
impl Grid {
    pub fn unchanged(&self) -> bool {
        *self == Self::default()
    }
    pub fn validate(self) -> Result<()> {
        ensure!((20..=400).contains(&self.bpm), "BPM must be 20..400");
        ensure!(
            (1..=32).contains(&self.beats) && matches!(self.unit, 2 | 4 | 8 | 16),
            "invalid time signature"
        );
        ensure!(
            matches!(self.snap, 0 | 1 | 2 | 4),
            "snap must be 0, 1, 2 or 4"
        );
        Ok(())
    }
}
// At 48 kHz and 960 PPQ each tick lasts 3000 / BPM frames.
// Accumulate fixed-point fractions and round only the final position.
const SCALE: u64 = 1_000_000;
const UNIT: u64 = crate::host::RATE as u64 * 60 * SCALE / PPQ as u64;
impl Grid {
    pub fn set(&mut self, tick: usize, bpm: Option<u16>) -> Result<()> {
        ensure!(bpm.is_none_or(|v| (20..=400).contains(&v)), "invalid tempo");
        if tick == 0 {
            self.bpm = bpm.ok_or_else(|| anyhow::anyhow!("cannot remove initial tempo"))?;
            return Ok(());
        }
        let tick = u32::try_from(tick)?;
        let mut changes = self.changes.points().to_vec();
        changes.retain(|p| p.tick != tick);
        if let Some(bpm) = bpm {
            changes.push(Tempo { tick, bpm });
            changes.sort_by_key(|p| p.tick);
        }
        self.changes = changes.try_into()?;
        Ok(())
    }
    pub fn frame(&self, t: usize) -> usize {
        let (mut time, mut last, mut bpm) = (0u64, 0usize, self.bpm);
        for p in self.changes.points() {
            let at = p.tick as usize;
            if at > t {
                break;
            }
            time += (at - last) as u64 * UNIT / u64::from(bpm);
            last = at;
            bpm = p.bpm;
        }
        ((time + (t - last) as u64 * UNIT / u64::from(bpm) + SCALE / 2) / SCALE) as usize
    }
}
#[cfg(any(feature = "desktop", test))]
impl Grid {
    #[cfg(feature = "desktop")]
    pub fn tempo(&self, tick: usize) -> u16 {
        self.changes
            .points()
            .iter()
            .rev()
            .find(|p| p.tick as usize <= tick)
            .map_or(self.bpm, |p| p.bpm)
    }
    pub fn tick(&self, f: usize) -> usize {
        let (mut time, mut last, mut bpm) = (0u64, 0usize, self.bpm);
        let target = f as u64 * SCALE;
        for p in self.changes.points() {
            let at = p.tick as usize;
            let next = time + (at - last) as u64 * UNIT / u64::from(bpm);
            if next > target {
                break;
            }
            last = at;
            time = next;
            bpm = p.bpm;
        }
        last + (((target - time) * u64::from(bpm) + UNIT / 2) / UNIT) as usize
    }
    fn step(&self, div: u8) -> usize {
        PPQ * 4 / (self.unit as usize * div as usize)
    }
    pub fn at(&self, beat: usize, div: u8) -> usize {
        self.frame(beat * self.step(div))
    }
    fn floor(&self, f: usize, div: u8) -> usize {
        let i = self.tick(f) / self.step(div);
        if self.at(i, div) > f {
            i.saturating_sub(1)
        } else {
            i
        }
    }
    pub fn beat_at(&self, f: usize) -> usize {
        self.floor(f, 1)
    }
    pub fn quantize(&self, frame: usize) -> usize {
        if self.snap == 0 {
            return frame;
        }
        let i = self.floor(frame, self.snap);
        let a = self.at(i, self.snap);
        let b = self.at(i + 1, self.snap);
        if frame - a < b - frame { a } else { b }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_accumulated_rounding_and_exact_boundaries() {
        let g = Grid {
            bpm: 137,
            beats: 7,
            unit: 8,
            snap: 4,
            changes: Default::default(),
        };
        assert_eq!(g.at(137, 1), 1_440_000);
        for i in 1..=1370 {
            let pos = g.at(i, 1);
            assert_eq!(g.beat_at(pos - 1), i - 1);
            assert_eq!(g.beat_at(pos), i);
            assert_eq!(g.quantize(pos + 1), pos);
            assert_eq!(g.quantize(g.at(i, 4)), g.at(i, 4));
        }
        assert_eq!(Grid::default().quantize(391), 391);
    }
}

#[cfg(test)]
#[test]
fn mapped_tempo_round_trips_at_boundaries_and_subdivisions() {
    let mut grid = Grid {
        snap: 4,
        ..Default::default()
    };
    grid.set(960, Some(60)).unwrap();
    grid.set(1920, Some(137)).unwrap();
    assert_eq!(grid.frame(960), 24000);
    assert_eq!(grid.frame(1920), 72000);
    for tick in (0..60000).step_by(5) {
        let f = grid.frame(tick);
        assert_eq!(grid.tick(f), tick);
        if tick % 240 == 0 {
            assert_eq!(grid.quantize(f + 1), f)
        }
        if tick > 0 && tick % 960 == 0 {
            assert_eq!(grid.beat_at(f - 1) + 1, grid.beat_at(f))
        }
    }
    assert!(grid.set(960, Some(0)).is_err());
    grid.set(960, None).unwrap();
    assert_eq!(grid.frame(1920), 48000);
}
