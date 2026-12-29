//! Render before fader and sends. The local receipt never follows a shared bounce.
use super::{Mix, Node, Source, items::Asset};
use crate::project;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{io::Write, path::Path};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    original: Node,
    rendered: Asset,
}

impl Node {
    pub(super) fn check_frozen(&self) -> Result<()> {
        if let Some(key) = &self.arrangement.frozen {
            ensure!(
                key.len() == 64 && key.bytes().all(|c| c.is_ascii_hexdigit()),
                "invalid freeze receipt"
            );
            self.asset()?;
            ensure!(
                self.insert.is_none()
                    && self.after.is_empty()
                    && !self.bypass_original
                    && self.sidechain.is_none()
                    && self.arrangement.clips.is_none(),
                "Thaw before editing source or FX"
            );
        }
        Ok(())
    }
}

impl Mix {
    pub fn freeze(&mut self, path: &Path, row: usize, plugins: &[&str]) -> Result<()> {
        self.check(path)?;
        let original = self.nodes[row].clone();
        ensure!(
            original.arrangement.frozen.is_none()
                && original.sidechain.is_none()
                && matches!(original.source, Source::Audio { .. } | Source::Midi(_)),
            "Freeze requires an audio or MIDI track without sidechain input"
        );
        let mut dry = original.clone();
        dry.level = 1.;
        dry.trim.clear();
        dry.arrangement.pan = 0.;
        dry.arrangement.mute = false;
        dry.output = Some("master".into());
        dry.sends.clear();
        let isolated = Self {
            version: self.version,
            grid: self.grid,
            cues: vec![],
            nodes: vec![dry],
        };
        let tmp = tempfile::tempdir_in(
            path.parent()
                .filter(|d| !d.as_os_str().is_empty())
                .unwrap_or(Path::new(".")),
        )?;
        let wav = tmp.path().join("freeze.wav");
        isolated.export(path, &wav, plugins)?;
        let rendered = self.load_asset(path, &wav)?;
        let data = serde_json::to_vec(&Receipt { original, rendered })?;
        ensure!(data.len() <= 5 * 1024 * 1024, "freeze receipt too large");
        let key = project::hash(&data);
        let file = path.with_file_name(format!("freeze-{key}.json"));
        if file.try_exists()? {
            ensure!(
                file.symlink_metadata()?.is_file()
                    && project::read_file(&file, 5 * 1024 * 1024)? == data,
                "freeze receipt conflict"
            );
        } else {
            project::publish(&file, false, |f| Ok(f.write_all(&data)?))?;
        }
        let n = &mut self.nodes[row];
        n.source = Source::Audio {
            sha256: rendered.key(),
            frames: rendered.frames,
        };
        n.insert = None;
        n.after.clear();
        n.bypass_original = false;
        n.arrangement.clips = None;
        n.arrangement.frozen = Some(key);
        self.check(path)
    }
    pub fn thaw(&mut self, path: &Path, row: usize) -> Result<()> {
        self.check(path)?;
        let n = &mut self.nodes[row];
        let key = n
            .arrangement
            .frozen
            .as_ref()
            .context("Track is not frozen")?;
        let file = path.with_file_name(format!("freeze-{key}.json"));
        ensure!(file.symlink_metadata()?.is_file(), "expected local receipt");
        let data = project::read_file(&file, 5 * 1024 * 1024)?;
        ensure!(project::hash(&data) == *key, "modified freeze receipt");
        let Receipt { original, rendered } = serde_json::from_slice(&data)?;
        ensure!(
            original.id == n.id
                && rendered == n.asset()?
                && original.sidechain.is_none()
                && original.arrangement.frozen.is_none()
                && matches!(original.source, Source::Audio { .. } | Source::Midi(_)),
            "freeze receipt does not match"
        );
        n.source = original.source;
        n.insert = original.insert;
        n.after = original.after;
        n.bypass_original = original.bypass_original;
        n.arrangement.clips = original.arrangement.clips;
        n.arrangement.frozen = None;
        self.check(path)?;
        if matches!(self.nodes[row].source, Source::Audio { .. }) {
            super::multitrack::Media::open(path, &self.nodes[row], self.grid, true)?;
        }
        Ok(())
    }
    pub fn change_freeze(
        &self,
        path: &Path,
        out: &Path,
        id: &str,
        freeze: bool,
        plugins: &[&str],
    ) -> Result<()> {
        let mut next = self.clone();
        let row = self.row(id)?;
        if freeze {
            next.freeze(path, row, plugins)?;
        } else {
            next.thaw(path, row)?;
        }
        self.save_copy(path, out, &next)
    }
}
