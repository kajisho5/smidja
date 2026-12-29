//! Automation is anchored to absolute stereo frames at the project rate.
//! Gain trim is linear. Insert changes are timed CLAP events and keep the
//! product's smoothing, including its detector and parameter response.
use crate::{
    audio,
    insert::{Chain, controls},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub frame: usize,
    pub value: f32,
}
pub type Lane = Vec<Point>;

pub fn validate(points: &[Point], min: f32, max: f32) -> Result<()> {
    ensure!(points.len() <= 2048, "too many points");
    ensure!(
        points.windows(2).all(|p| p[0].frame < p[1].frame),
        "automation times must increase"
    );
    for p in points {
        ensure!(
            p.frame < crate::mix::multitrack::LIMIT + audio::MAX_TAIL,
            "automation time outside project range"
        );
        ensure!(
            (min..=max).contains(&p.value),
            "automation value out of range"
        );
    }
    Ok(())
}
pub fn gain(points: &[Point], frame: usize) -> f32 {
    if points.is_empty() {
        return 1.;
    }
    let pos = points.partition_point(|p| p.frame <= frame);
    if pos == 0 {
        return points[0].value;
    }
    let a = points[pos - 1];
    let Some(b) = points.get(pos) else {
        return a.value;
    };
    let t = (frame - a.frame) as f32 / (b.frame - a.frame) as f32;
    a.value + (b.value - a.value) * t
}
pub fn put(lane: &mut Lane, point: Point) {
    match lane.binary_search_by_key(&point.frame, |p| p.frame) {
        Ok(i) => lane[i] = point,
        Err(i) => lane.insert(i, point),
    }
}

impl Chain {
    pub fn edit_lane(&mut self, target: &str, args: &[&str]) -> Result<()> {
        let (mut lane, slot) = if target == "trim" {
            (self.trim.clone(), None)
        } else {
            let (index, key) = target
                .split_once('.')
                .context("expected trim or SLOT.control")?;
            let index = index
                .parse::<usize>()?
                .checked_sub(1)
                .context("invalid slot")?;
            let insert = self
                .cells
                .get(index)
                .and_then(Option::as_ref)
                .context("choose an explicit insert")?;
            ensure!(
                controls(&insert.product)?.iter().any(|k| k.key == key),
                "unknown control"
            );
            (
                insert.automation.get(key).cloned().unwrap_or_default(),
                Some((index, key)),
            )
        };
        match args {
            ["set", frame, value] => put(
                &mut lane,
                Point {
                    frame: frame.parse()?,
                    value: value.parse()?,
                },
            ),
            ["remove", frame] => {
                let frame = frame.parse::<usize>()?;
                let index = lane
                    .binary_search_by_key(&frame, |p| p.frame)
                    .ok()
                    .context("missing point")?;
                lane.remove(index);
            }
            ["clear"] => lane.clear(),
            _ => bail!("expected set FRAME VALUE, remove FRAME or clear"),
        }
        if let Some((index, key)) = slot {
            let map = &mut self.cells[index].as_mut().unwrap().automation;
            if lane.is_empty() {
                map.remove(key);
            } else {
                map.insert(key.into(), lane);
            }
        } else {
            self.trim = lane;
        }
        Ok(())
    }
}

#[test]
fn gain_interpolates_and_holds_across_the_timeline() {
    let mut lane = vec![];
    assert_eq!(gain(&lane, 1200), 1.);
    for (frame, value) in [(1025, 2.), (1, 0.), (1025, 1.)] {
        put(&mut lane, Point { frame, value });
    }
    assert_eq!(lane.len(), 2);
    assert_eq!(gain(&lane, 0), 0.);
    assert_eq!(gain(&lane, 513), 0.5);
    assert_eq!(gain(&lane, 1025), 1.);
    assert_eq!(gain(&lane, 12345), 1.);
    lane.reverse();
    assert!(validate(&lane, 0., 4.).is_err());
}

/// Stamp an absolute trim point. Anchor the old curve just before the change
/// so a first write in the middle of a song cannot turn down the intro.
#[cfg(feature = "desktop")]
pub fn write_trim(lane: &mut Lane, frame: usize, delta: f32) -> Result<f32> {
    let mut next = lane.clone();
    let value = (gain(lane, frame) + delta).clamp(0., 4.);
    if frame > 0 {
        let start = frame.saturating_sub(480);
        if lane.iter().all(|p| p.frame < start || p.frame >= frame) {
            put(
                &mut next,
                Point {
                    frame: start,
                    value: gain(lane, start),
                },
            );
        }
    }
    put(&mut next, Point { frame, value });
    validate(&next, 0., 4.)?;
    *lane = next;
    Ok(value)
}

#[cfg(all(test, feature = "desktop"))]
#[test]
fn trim_write_preserves_neighbors_and_never_overfills_lane() {
    let mut lane = vec![];
    write_trim(&mut lane, 24000, -0.5).unwrap();
    assert_eq!(gain(&lane, 23520), 1.);
    assert_eq!(gain(&lane, 23760), 0.75);
    assert_eq!(gain(&lane, 24001), 0.5);
    write_trim(&mut lane, 24000, 0.25).unwrap();
    assert_eq!(lane.len(), 2);
    write_trim(&mut lane, 24050, 0.25).unwrap();
    assert_eq!(lane.len(), 3);
    assert_eq!(gain(&lane, 24000), 0.75);
    let mut full: Lane = (0..2048).map(|frame| Point { frame, value: 1. }).collect();
    let old = full.clone();
    assert!(write_trim(&mut full, 24000, -0.1).is_err());
    assert_eq!(full, old);
}
