//! A constant quarter-note tempo. Musical positions are mapped directly to
//! PCM frames, never by repeatedly adding a rounded period.
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Grid {
    pub bpm: u16,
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
#[cfg(any(feature = "desktop", test))]
impl Grid {
    const NUM: u64 = crate::host::RATE as u64 * 60 * 4;
    fn den(self, div: u8) -> u64 {
        u64::from(self.bpm) * u64::from(self.unit) * u64::from(div)
    }
    pub fn at(self, tick: usize, div: u8) -> usize {
        let d = self.den(div);
        ((tick as u64 * Self::NUM + d / 2) / d) as usize
    }
    pub fn beat_at(self, frame: usize) -> usize {
        let tick = (frame as u64 * self.den(1) / Self::NUM) as usize;
        tick + usize::from(self.at(tick + 1, 1) <= frame)
    }
    pub fn quantize(self, frame: usize) -> usize {
        if self.snap == 0 {
            return frame;
        }
        let i = (frame as u64 * self.den(self.snap) / Self::NUM) as usize;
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
