//! Small, offline model for the design in docs/architecture.md.
//! One track, one insert, fixed output. No plugin or file execution.
#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq, Clone)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    pub id: u64,
    pub asset: u64,
    pub start: u64,
    pub offset: u64,
    pub frames: u64,
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq, Clone)]
#[serde(deny_unknown_fields)]
pub struct State {
    pub clips: Vec<Clip>,
    pub gain_mdb: i32,
    /// Fixed CLAP parameter ID to canonical input text, including its unit.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parameters: BTreeMap<u32, String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub id: u64,
    pub frames: u64,
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq, Clone)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Edit {
    SetGain { mdb: i32 },
    SetParameter { id: u32, value: String },
    Replace { clip: u64, asset: u64 },
    Restore { revision: usize },
}

#[derive(Debug, Deserialize, Serialize, PartialEq, Eq, Clone)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub project: u64,
    pub id: u64,
    pub parent: usize,
    pub edit: Edit,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub version: u32,
    pub project: u64,
    pub rate: u32,
    pub assets: Vec<Asset>,
    pub initial: State,
    pub edits: Vec<Request>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    UnsupportedVersion,
    WrongProject,
    WrongRate,
    InvalidAsset,
    InvalidClip,
    OverlapOrUnsorted,
    InvalidGain,
    InvalidParameter,
    UnknownClip,
    UnknownRevision,
    StaleParent,
    ReusedRequest,
    InvalidRequest,
}

impl State {
    fn validate(&self, lengths: &BTreeMap<u64, u64>) -> Result<(), Error> {
        if !(-60000..=12000).contains(&self.gain_mdb) {
            return Err(Error::InvalidGain);
        }
        if self.parameters.len() > 64
            || self.parameters.iter().any(|(id, v)| {
                *id == u32::MAX || v.is_empty() || v.len() > 64 || v.contains(char::is_control)
            })
        {
            return Err(Error::InvalidParameter);
        }
        let mut seen = BTreeSet::new();
        let mut end = 0;
        for c in &self.clips {
            let len = lengths.get(&c.asset).ok_or(Error::InvalidAsset)?;
            if c.id == 0
                || !seen.insert(c.id)
                || c.frames == 0
                || c.offset.checked_add(c.frames).is_none_or(|v| v > *len)
            {
                return Err(Error::InvalidClip);
            }
            if c.start < end {
                return Err(Error::OverlapOrUnsorted);
            }
            end = c.start.checked_add(c.frames).ok_or(Error::InvalidClip)?;
        }
        Ok(())
    }
}

impl Document {
    /// Snapshot zero is the original. Intended for small design fixtures only.
    pub fn replay(&self) -> Result<Vec<State>, Error> {
        if self.version != 1 {
            return Err(Error::UnsupportedVersion);
        }
        if self.project == 0 {
            return Err(Error::WrongProject);
        }
        if self.rate != 48000 {
            return Err(Error::WrongRate);
        }
        let mut lengths = BTreeMap::new();
        for a in &self.assets {
            if a.id == 0 || a.frames == 0 || lengths.insert(a.id, a.frames).is_some() {
                return Err(Error::InvalidAsset);
            }
        }
        self.initial.validate(&lengths)?;
        let mut versions = vec![self.initial.clone()];
        let mut seen = BTreeMap::new();
        for request in &self.edits {
            if request.project != self.project {
                return Err(Error::WrongProject);
            }
            if request.id == 0 {
                return Err(Error::InvalidRequest);
            }
            if let Some(previous) = seen.insert(request.id, request) {
                if previous != request {
                    return Err(Error::ReusedRequest);
                }
                continue;
            }
            if request.parent != versions.len() - 1 {
                return Err(Error::StaleParent);
            }
            let mut next = versions[request.parent].clone();
            match request.edit {
                Edit::SetParameter { id, ref value } => {
                    next.parameters.insert(id, value.clone());
                }
                Edit::SetGain { mdb } => next.gain_mdb = mdb,
                Edit::Replace { clip, asset } => {
                    let target = next
                        .clips
                        .iter_mut()
                        .find(|c| c.id == clip)
                        .ok_or(Error::UnknownClip)?;
                    target.asset = asset;
                }
                Edit::Restore { revision } => {
                    next = versions
                        .get(revision)
                        .ok_or(Error::UnknownRevision)?
                        .clone()
                }
            }
            next.validate(&lengths)?;
            versions.push(next);
        }
        Ok(versions)
    }
}

/// Absolute video timestamp with time base num/den seconds per tick.
/// Halfway cases round forward. Reject malformed or unrepresentable times.
pub fn audio_frame(ticks: u64, num: u32, den: u32, rate: u32) -> Option<u64> {
    if num == 0 || den == 0 || rate == 0 {
        return None;
    }
    let n = u128::from(ticks) * u128::from(num) * u128::from(rate);
    let d = u128::from(den);
    u64::try_from((n + d / 2) / d).ok()
}

#[derive(Debug, PartialEq, Eq)]
pub enum GuardFailure {
    Length,
    InvalidRange,
    Changed(usize),
}

/// The caller supplies equally formatted PCM frame bytes, before monitoring.
pub fn guard<const N: usize>(
    before: &[[u8; N]],
    after: &[[u8; N]],
    allowed: Range<usize>,
) -> Result<(), GuardFailure> {
    if before.len() != after.len() {
        return Err(GuardFailure::Length);
    }
    if N == 0 || allowed.start > allowed.end || allowed.end > before.len() {
        return Err(GuardFailure::InvalidRange);
    }
    for (i, (a, b)) in before.iter().zip(after).enumerate() {
        if !allowed.contains(&i) && a != b {
            return Err(GuardFailure::Changed(i));
        }
    }
    Ok(())
}
