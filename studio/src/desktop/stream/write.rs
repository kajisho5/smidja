//! One non-destructive pass, committed as one undoable edit. Keep automation
//! outside the touched interval and return to the old curve over 10 ms.
use crate::automation::{Lane, Point, gain, put, validate};
use anyhow::{Result, ensure};
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};

pub(super) struct Pass {
    pub row: usize,
    pub points: Lane,
    pub latch: bool,
    pub held: bool,
    original: Lane,
    tap: Arc<AtomicU32>,
}
impl Drop for Pass {
    fn drop(&mut self) {
        self.tap.store(f32::NAN.to_bits(), Ordering::Relaxed);
    }
}
impl Pass {
    pub fn begin(row: usize, frame: usize, lane: &Lane, latch: bool, tap: Arc<AtomicU32>) -> Self {
        let value = gain(lane, frame);
        tap.store(value.to_bits(), Ordering::Relaxed);
        Self {
            row,
            original: lane.clone(),
            points: vec![Point { frame, value }],
            latch,
            held: false,
            tap,
        }
    }
    pub fn update(&mut self, frame: usize, x: i32) {
        let value = ((x - 208) as f32 / 396.).clamp(0., 2.);
        self.tap.store(value.to_bits(), Ordering::Relaxed);
        let p = Point { frame, value };
        if self.points.len() > 1 && frame.saturating_sub(self.points.last().unwrap().frame) < 480 {
            *self.points.last_mut().unwrap() = p;
        } else {
            put(&mut self.points, p);
        }
        if self.points.len() > 1900 {
            let last = *self.points.last().unwrap();
            self.points = self.points.iter().step_by(2).copied().collect();
            put(&mut self.points, last);
        }
    }
    pub fn commit(&self, frame: usize, len: usize) -> Result<Lane> {
        let start = self.points[0].frame;
        let end = frame.min(len - 1);
        ensure!(
            start <= end && self.points.last().unwrap().frame <= end,
            "transport moved backwards"
        );
        let left = start.saturating_sub(480);
        let right = end.saturating_add(480).min(len - 1);
        let mut lane = self.original.clone();
        lane.retain(|p| p.frame < left || p.frame > right);
        if left < start {
            put(
                &mut lane,
                Point {
                    frame: left,
                    value: gain(&self.original, left),
                },
            );
        }
        for p in &self.points {
            put(&mut lane, *p);
        }
        put(
            &mut lane,
            Point {
                frame: end,
                value: self.points.last().unwrap().value,
            },
        );
        if right > end {
            put(
                &mut lane,
                Point {
                    frame: right,
                    value: gain(&self.original, right),
                },
            );
        }
        validate(&lane, 0., 4.)?;
        Ok(lane)
    }
}
#[test]
fn latch_holds_and_rejoins_old_curve() {
    let old = vec![
        Point {
            frame: 0,
            value: 0.5,
        },
        Point {
            frame: 48000,
            value: 1.5,
        },
    ];
    let tap = Arc::new(AtomicU32::new(f32::NAN.to_bits()));
    let mut p = Pass::begin(0, 10000, &old, true, tap.clone());
    p.update(12000, 208);
    p.update(14900, 802);
    p.update(15000, 604);
    let lane = p.commit(33000, 48001).unwrap();
    assert_eq!(gain(&lane, 12000), 0.);
    assert_eq!(gain(&lane, 32000), 1.);
    for frame in [0, 7200, 33480, 42000, 48000] {
        assert!((gain(&lane, frame) - gain(&old, frame)).abs() < 1e-6);
    }
    drop(p);
    assert!(f32::from_bits(tap.load(Ordering::Relaxed)).is_nan());
}
