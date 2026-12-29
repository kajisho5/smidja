//! Absolute project markers and half-open master regions. Marker and
//! region numbers occupy independent namespaces, as in a REAPER project.
use super::{Mix, multitrack};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cue {
    pub id: u32,
    pub at: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<usize>,
    pub name: String,
}

pub fn validate(cues: &[Cue]) -> Result<()> {
    ensure!(cues.len() <= 4096, "too many markers and regions");
    let mut ids = BTreeSet::new();
    for c in cues {
        ensure!(
            c.id <= i32::MAX as u32 && ids.insert((c.end.is_some(), c.id)),
            "invalid or duplicate cue number"
        );
        ensure!(
            c.at <= multitrack::LIMIT && c.end.is_none_or(|e| e > c.at && e <= multitrack::LIMIT),
            "invalid cue range"
        );
        ensure!(
            c.name.len() <= 256 && !c.name.chars().any(char::is_control),
            "invalid cue name"
        );
    }
    Ok(())
}
impl Mix {
    pub fn add_cue(&mut self, at: usize, end: Option<usize>, name: &str) -> Result<u32> {
        let occupied: BTreeSet<_> = self
            .cues
            .iter()
            .filter(|c| c.end.is_some() == end.is_some())
            .map(|c| c.id)
            .collect();
        let id = (1..=4097)
            .find(|n| !occupied.contains(n))
            .context("no free cue number")?;
        self.cues.push(Cue {
            id,
            at,
            end,
            name: name.into(),
        });
        if let Err(e) = validate(&self.cues) {
            self.cues.pop();
            return Err(e);
        }
        self.cues.sort_by_key(|c| (c.at, c.end, c.id));
        Ok(id)
    }
    pub fn cue_edit(&self, path: &Path, out: &Path, args: &[&str]) -> Result<()> {
        let mut next = self.clone();
        match args {
            ["marker", at, name] => {
                next.add_cue(at.parse()?, None, name)?;
            }
            ["region", at, end, name] => {
                next.add_cue(at.parse()?, Some(end.parse()?), name)?;
            }
            [op, kind @ ("marker" | "region"), id, rest @ ..] => {
                let id = id.parse::<u32>()?;
                let i = next
                    .cues
                    .iter()
                    .position(|c| c.id == id && c.end.is_some() == (*kind == "region"))
                    .context("unknown cue")?;
                match (*op, rest) {
                    ("delete", []) => {
                        next.cues.remove(i);
                    }
                    ("rename", [name]) => next.cues[i].name = (*name).into(),
                    ("move", [at]) if *kind == "marker" => next.cues[i].at = at.parse()?,
                    ("move", [at, end]) if *kind == "region" => {
                        next.cues[i].at = at.parse()?;
                        next.cues[i].end = Some(end.parse()?);
                    }
                    _ => bail!("expected cue delete, rename or move"),
                }
                next.cues.sort_by_key(|c| (c.at, c.end, c.id));
            }
            _ => bail!("expected marker, region, rename, move or delete"),
        }
        self.save_copy(path, out, &next)
    }
}
