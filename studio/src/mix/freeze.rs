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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    external: Option<crate::external::Profile>,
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
        self.freeze_with(path, row, plugins, None)
    }
    pub fn freeze_with(
        &mut self,
        path: &Path,
        row: usize,
        plugins: &[&str],
        fx: Option<(&Path, &[&str])>,
    ) -> Result<()> {
        self.check(path)?;
        let original = self.nodes[row].clone();
        ensure!(
            original.arrangement.frozen.is_none()
                && original.arrangement.follow.is_none()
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
        let wav = tmp.path().join("input.wav");
        isolated.export(path, &wav, plugins)?;
        let (wav, external) = match fx {
            Some((bundle, args)) => {
                let p = crate::external::launch(bundle, tmp.path(), args)?;
                let output = tmp.path().join("output.wav");
                ensure!(
                    output.symlink_metadata()?.is_file()
                        && hound::WavReader::open(&output)?.duration() as usize
                            == hound::WavReader::open(&wav)?.duration() as usize + p.tail,
                    "unexpected plugin output"
                );
                (output, Some(p))
            }
            None => (wav, None),
        };
        let rendered = self.load_asset(path, &wav)?;
        let data = serde_json::to_vec(&Receipt {
            original,
            rendered,
            external,
        })?;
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
        n.arrangement.lanes.clear();
        n.arrangement.frozen = Some(key);
        self.check(path)
    }
    fn receipt(&self, path: &Path, row: usize) -> Result<Receipt> {
        self.check(path)?;
        let n = &self.nodes[row];
        let key = n
            .arrangement
            .frozen
            .as_ref()
            .context("Track is not frozen")?;
        let file = path.with_file_name(format!("freeze-{key}.json"));
        ensure!(file.symlink_metadata()?.is_file(), "expected local receipt");
        let data = project::read_file(&file, 5 * 1024 * 1024)?;
        ensure!(project::hash(&data) == *key, "modified freeze receipt");
        let receipt: Receipt = serde_json::from_slice(&data)?;
        let original = &receipt.original;
        let rendered = receipt.rendered;
        ensure!(
            original.id == n.id
                && rendered == n.asset()?
                && original.sidechain.is_none()
                && original.arrangement.frozen.is_none()
                && matches!(original.source, Source::Audio { .. } | Source::Midi(_)),
            "freeze receipt does not match"
        );
        Ok(receipt)
    }
    pub fn replay_fx(
        &self,
        path: &Path,
        out: &Path,
        id: &str,
        bundle: &Path,
        plugins: &[&str],
    ) -> Result<()> {
        let row = self.row(id)?;
        let receipt = self.receipt(path, row)?;
        let fx = receipt.external.context("no external effect")?;
        let tmp = tempfile::tempdir()?;
        let found = crate::external::launch(bundle, tmp.path(), &[])?;
        ensure!(
            found.binary_sha256 == fx.binary_sha256
                && found.format == fx.format
                && found.id == fx.id,
            "wrong plugin binary or class"
        );
        let args: Vec<_> = fx
            .settings
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        let params: Vec<_> = args.iter().map(String::as_str).collect();
        let mut copy = self.clone();
        copy.thaw(path, row)?;
        copy.freeze_with(path, row, plugins, Some((bundle, &params)))?;
        ensure!(
            copy.nodes[row].asset()? == receipt.rendered,
            "render differs from frozen WAV"
        );
        self.save_copy(path, out, &copy)
    }
    pub fn thaw(&mut self, path: &Path, row: usize) -> Result<()> {
        let original = self.receipt(path, row)?.original;
        let n = &mut self.nodes[row];
        n.source = original.source;
        n.insert = original.insert;
        n.after = original.after;
        n.bypass_original = original.bypass_original;
        n.arrangement.clips = original.arrangement.clips;
        n.arrangement.lanes = original.arrangement.lanes;
        n.arrangement.frozen = None;
        self.check(path)?;
        if matches!(self.nodes[row].source, Source::Audio { .. }) {
            super::multitrack::Media::open(path, &self.nodes[row], self.grid, true)?;
        }
        Ok(())
    }
    pub fn print_fx(
        &self,
        path: &Path,
        dest: &Path,
        id: &str,
        bundle: &Path,
        args: &[&str],
    ) -> Result<()> {
        let mut copy = self.clone();
        let row = self.row(id)?;
        let (settings, plugins) =
            args.split_at(args.iter().position(|s| *s == "--").unwrap_or(args.len()));
        let plugins = plugins.strip_prefix(&["--"]).unwrap_or(plugins);
        copy.freeze_with(path, row, plugins, Some((bundle, settings)))?;
        self.save_copy(path, dest, &copy)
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
