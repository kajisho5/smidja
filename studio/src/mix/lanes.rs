//! Fixed lanes keep private snapshots of source edits. Only the comp row
//! participates in DSP, so edits never multiply the signal or duplicate FX.
use super::{
    Mix, Node,
    arrange::{Arrangement, Clip},
    grid::Grid,
};
use crate::project;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lane {
    pub name: String,
    pub clips: Vec<Clip>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Follow {
    origin: Grid,
    source: Vec<Clip>,
    rendered: String,
}
const MAX_LANES: usize = 64;
impl Arrangement {
    pub fn all_clips(&self) -> impl Iterator<Item = &Clip> {
        self.clips
            .iter()
            .flatten()
            .chain(self.lanes.iter().flat_map(|l| l.clips.iter()))
            .chain(self.follow.iter().flat_map(|f| f.source.iter()))
    }
    fn stamp(&self, g: Grid) -> Result<String> {
        Ok(project::hash(&serde_json::to_vec(&(
            g.bpm,
            g.changes,
            &self.clips,
        ))?))
    }
}
impl Node {
    pub(super) fn check_layers(&self, g: Grid, limit: usize) -> Result<()> {
        let a = &self.arrangement;
        if a.lanes.is_empty() && a.follow.is_none() {
            return Ok(());
        }
        let base = self.asset()?;
        ensure!(
            a.frozen.is_none()
                && a.lanes.len() <= MAX_LANES
                && (a.lanes.is_empty() || a.follow.is_none()),
            "invalid lanes or frozen source"
        );
        let check = |clips: &[Clip]| -> Result<()> {
            ensure!(!clips.is_empty(), "empty source");
            Arrangement {
                clips: Some(clips.to_vec()),
                ..Default::default()
            }
            .check(false)?;
            for c in clips {
                let size = c.asset.unwrap_or(base).frames;
                ensure!(
                    size <= limit && c.offset + c.frames <= size && c.end() <= limit,
                    "invalid lane span"
                );
            }
            Ok(())
        };
        for lane in &a.lanes {
            ensure!(
                lane.name.len() <= 320 && !lane.name.is_empty(),
                "invalid lane name"
            );
            check(&lane.clips)?;
        }
        if let Some(f) = &a.follow {
            f.origin.validate()?;
            check(&f.source)?;
            ensure!(
                a.stamp(g)? == f.rendered,
                "Turn off tempo follow before editing source clips"
            );
        }
        Ok(())
    }
}
impl Mix {
    pub fn add_lane(&mut self, path: &Path, row: usize, take: usize) -> Result<()> {
        let target = &self.nodes[row];
        let base = target.asset()?;
        let n = &self.nodes[take];
        let source = n.asset()?;
        ensure!(
            row != take
                && target.arrangement.frozen.is_none()
                && target.arrangement.follow.is_none(),
            "select two editable audio tracks"
        );
        let first = target.arrangement.lanes.is_empty();
        let mut clips = n.clips(path)?;
        for c in &mut clips {
            let a = c.asset.unwrap_or(source);
            c.asset = (a != base).then_some(a);
        }
        let lane = Lane {
            name: n.id.clone(),
            clips,
        };
        ensure!(
            !target.arrangement.lanes.contains(&lane),
            "already in lanes"
        );
        if first {
            let original = Lane {
                name: target.id.clone(),
                clips: target.clips(path)?,
            };
            self.nodes[row].arrangement.lanes.push(original);
        }
        self.nodes[row].arrangement.lanes.push(lane);
        self.nodes[take].arrangement.mute = true;
        self.check(path)
    }
    pub fn use_lane(
        &mut self,
        path: &Path,
        row: usize,
        index: usize,
        range: Option<(usize, usize)>,
    ) -> Result<()> {
        let n = &mut self.nodes[row];
        let lane = n.arrangement.lanes.get(index).context("no such lane")?;
        if let Some((a, b)) = range {
            let parts = lane
                .clips
                .iter()
                .filter(|c| c.end() > a && c.start < b)
                .map(|c| c.excerpt(a.max(c.start), b.min(c.end())))
                .collect::<Result<Vec<_>>>()?;
            ensure!(
                parts.first().is_some_and(|c| c.start == a)
                    && parts.last().is_some_and(|c| c.end() == b),
                "range extends outside lane"
            );
            n.splice_run(path, parts, "replace")?;
        } else {
            n.arrangement.clips = Some(lane.clips.clone());
        }
        self.check(path)
    }
    pub fn lane_edit(&self, path: &Path, out: &Path, id: &str, args: &[&str]) -> Result<()> {
        let mut next = self.clone();
        let row = self.row(id)?;
        let index = |n: &str| -> Result<usize> {
            n.parse::<usize>()?
                .checked_sub(1)
                .context("lane numbers start at one")
        };
        match args {
            ["add", first, rest @ ..] => {
                for name in std::iter::once(first).chain(rest) {
                    next.add_lane(path, row, self.row(name)?)?;
                }
            }
            ["use", n] => next.use_lane(path, row, index(n)?, None)?,
            ["comp", n, a, b] => {
                next.use_lane(path, row, index(n)?, Some((a.parse()?, b.parse()?)))?
            }
            ["remove", n] => {
                let i = index(n)?;
                let lanes = &mut next.nodes[row].arrangement.lanes;
                ensure!(i < lanes.len(), "no such lane");
                lanes.remove(i);
            }
            _ => bail!("use add, use, comp or remove"),
        }
        self.save_copy(path, out, &next)
    }
    pub fn follow(&mut self, path: &Path, row: usize, on: bool) -> Result<()> {
        let node = &mut self.nodes[row];
        node.asset()?;
        let a = &node.arrangement;
        ensure!(
            a.frozen.is_none() && a.lanes.is_empty(),
            "thaw or finish lanes before following"
        );
        if on && a.follow.is_none() {
            let source = node.clips(path)?;
            ensure!(
                source
                    .iter()
                    .all(|c| c.cross_in == 0 && !c.reverse && c.fade_in == 0 && c.fade_out == 0),
                "glue reversed or faded clips first"
            );
            node.arrangement.follow = Some(Follow {
                origin: self.grid,
                source,
                rendered: a.stamp(self.grid)?,
            });
        } else if !on {
            node.arrangement.follow = None;
        }
        self.check(path)
    }
    pub fn change_follow(&self, path: &Path, out: &Path, id: &str, mode: &str) -> Result<()> {
        ensure!(matches!(mode, "on" | "off"), "use on or off");
        let mut next = self.clone();
        next.follow(path, self.row(id)?, mode == "on")?;
        self.save_copy(path, out, &next)
    }
    // Reconstruct from the initial WAV on every tempo edit. Include breakpoints
    // from both maps and retain the sub-tick offset instead of snapping transients.
    pub fn conform(&mut self, path: &Path) -> Result<()> {
        let g = self.grid;
        g.validate()?;
        let followers: Vec<_> = self
            .nodes
            .iter_mut()
            .enumerate()
            .filter_map(|(i, n)| n.arrangement.follow.take().map(|f| (i, f)))
            .collect();
        for (row, mut f) in followers {
            if f.origin.bpm == g.bpm && f.origin.changes == g.changes {
                let a = &mut self.nodes[row].arrangement;
                a.clips = Some(f.source.clone());
                f.rendered = a.stamp(g)?;
                a.follow = Some(f);
                continue;
            }
            let mut result = vec![];
            for &c in &f.source {
                let mut cuts = vec![c.start, c.end()];
                for p in f.origin.changes.points().iter().chain(g.changes.points()) {
                    let t = f.origin.frame(p.tick as usize);
                    if t > c.start && t < c.end() {
                        cuts.push(t);
                    }
                }
                cuts.sort_unstable();
                cuts.dedup();
                let map = |frame: usize| {
                    let t = f.origin.tick(frame);
                    let residual = frame as isize - f.origin.frame(t) as isize;
                    // The nearest tick can be the next tempo change. Negative
                    // residuals still belong to the preceding segment.
                    let segment = if residual < 0 { t.saturating_sub(1) } else { t };
                    g.frame(t).saturating_add_signed(
                        (residual as f64 * f.origin.tempo(segment) as f64 / g.tempo(segment) as f64)
                            .round() as isize,
                    )
                };
                for w in cuts.windows(2) {
                    let start = map(w[0]);
                    let end = map(w[1]);
                    ensure!(
                        end > start && end <= super::multitrack::LIMIT && result.len() < 1024,
                        "tempo map exceeds clip or session limits"
                    );
                    let mut part = c.excerpt(w[0], w[1])?;
                    part.start = 0;
                    if end - start != part.frames {
                        self.nodes[row].arrangement.clips = Some(vec![part]);
                        self.stretch(path, row, 0, end - start, 0.)?;
                        part = self.nodes[row].arrangement.clips.as_ref().unwrap()[0];
                    }
                    part.start = start;
                    result.push(part);
                }
            }
            let a = &mut self.nodes[row].arrangement;
            a.clips = Some(result);
            f.rendered = a.stamp(g)?;
            a.follow = Some(f);
        }
        self.check(path)
    }
}

#[cfg(feature = "desktop")]
impl Node {
    // Reserve a lane for the current comp unless it is already backed up.
    // Repeated punches can change the comp without changing the source lanes.
    fn backup_comp(&self, path: &Path) -> Result<Option<Lane>> {
        self.asset()?;
        let a = &self.arrangement;
        ensure!(
            a.follow.is_none() && a.frozen.is_none(),
            "Turn off follow or thaw before arming"
        );
        let clips = self.clips(path)?;
        if clips.is_empty() || a.lanes.iter().any(|l| l.clips == clips) {
            return Ok(None);
        }
        Ok(Some(Lane {
            name: format!("Before {}", a.lanes.len() + 1),
            clips,
        }))
    }

    pub(crate) fn take_capacity(&self, path: &Path) -> Result<usize> {
        let reserve = usize::from(self.backup_comp(path)?.is_some());
        let left = MAX_LANES.saturating_sub(self.arrangement.lanes.len() + reserve);
        ensure!(left > 0, "No free take lanes");
        Ok(left)
    }

    // All passes share one immutable asset. If a punch would cut a fade,
    // preserve the old comp and expose the new take for manual selection.
    pub(crate) fn record_lanes(
        &mut self,
        path: &Path,
        start: usize,
        span: usize,
        asset: super::items::Asset,
    ) -> Result<bool> {
        ensure!(
            asset.frames > 0
                && span > 0
                && asset.frames.div_ceil(span) <= self.take_capacity(path)?,
            "Invalid take length"
        );
        if let Some(backup) = self.backup_comp(path)? {
            self.arrangement.lanes.push(backup);
        }
        let chosen = (asset.frames / span).saturating_sub(1);
        let first = self.arrangement.lanes.len();
        for offset in (0..asset.frames).step_by(span) {
            let clip = Clip {
                start,
                offset,
                frames: (asset.frames - offset).min(span),
                asset: Some(asset),
                ..Default::default()
            };
            self.arrangement.lanes.push(Lane {
                name: format!("Mic {}", self.arrangement.lanes.len() + 1),
                clips: vec![clip],
            });
        }
        let part = self.arrangement.lanes[first + chosen].clips.clone();
        let before = self.arrangement.clips.clone();
        if self.splice_run(path, part, "replace").is_err() {
            self.arrangement.clips = before;
            return Ok(false);
        }
        Ok(true)
    }
}
