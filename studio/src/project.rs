//! The document contains IDs, never native binary paths or arbitrary media paths.
use crate::{
    audio,
    host::{BLADE, Effect, PRODUCT, RATE},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use smidja_core::{Asset, Clip, Document, Edit, Request, State};
use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};
use tempfile::NamedTempFile;
const MANIFEST: &str = "song.json";
pub const MAX_WAV: u64 = 384 * 1024 * 1024;
const MAX_HISTORY: usize = 512;

pub fn hash(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub fn read_file(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let f = File::open(path).with_context(|| format!("open {}", path.display()))?;
    ensure!(f.metadata()?.is_file(), "expected file");
    let mut data = Vec::new();
    f.take(limit + 1).read_to_end(&mut data)?;
    ensure!(data.len() as u64 <= limit, "file too large");
    Ok(data)
}
pub fn compare(a: &Path, b: &Path, allowed: std::ops::Range<usize>) -> Result<audio::Difference> {
    let mut a = hound::WavReader::open(a)?;
    let mut b = hound::WavReader::open(b)?;
    ensure!(a.spec() == b.spec(), "different WAV formats");
    ensure!(
        a.spec().sample_rate == RATE && matches!(a.spec().channels, 1 | 2),
        "expected 48 kHz mono/stereo WAV"
    );
    let len = a.duration() as usize;
    ensure!(
        len > 0 && a.duration() == b.duration(),
        "length mismatch or empty WAV"
    );
    ensure!(
        allowed.start <= allowed.end && allowed.end <= len,
        "invalid range"
    );
    let mut report = audio::Difference {
        frames: len,
        different_frames: 0,
        first_difference: None,
        first_outside: None,
        peak_absolute_difference: 0.,
        passed: true,
    };
    const BLOCK: usize = 16384;
    for start in (0..len).step_by(BLOCK) {
        let n = BLOCK.min(len - start);
        let local = |v: usize| v.saturating_sub(start).min(n);
        let part = audio::differences(
            &audio::read_frames(&mut a, n)?,
            &audio::read_frames(&mut b, n)?,
            local(allowed.start)..local(allowed.end),
        )?;
        report.different_frames += part.different_frames;
        report.first_difference = report
            .first_difference
            .or(part.first_difference.map(|i| start + i));
        report.first_outside = report
            .first_outside
            .or(part.first_outside.map(|i| start + i));
        report.peak_absolute_difference = report
            .peak_absolute_difference
            .max(part.peak_absolute_difference);
        report.passed &= part.passed;
    }
    Ok(report)
}
pub fn publish(
    path: &Path,
    replace: bool,
    write: impl FnOnce(&mut File) -> Result<()>,
) -> Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut tmp = NamedTempFile::new_in(dir)?;
    write(tmp.as_file_mut())?;
    tmp.as_file().sync_all()?;
    if replace {
        tmp.persist(path)?;
    } else {
        tmp.persist_noclobber(path)?;
    }
    File::open(dir)?.sync_all()?;
    Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    bytes: Vec<u8>,
    sha256: String,
}
impl Snapshot {
    fn capture(gain: &mut Effect) -> Result<Self> {
        let bytes = gain.save()?;
        Ok(Self {
            sha256: hash(&bytes),
            bytes,
        })
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    product: String,
    plugin_sha256: String,
    media_sha256: Vec<String>,
    document: Document,
    // One serialized CLAP state per committed revision (including the initial state).
    snapshots: Vec<Snapshot>,
    #[serde(default)]
    replacements: Vec<ReplacementCheck>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReplacementCheck {
    revision: usize,
    clip: u64,
    start: usize,
    end: usize,
    different_frames: usize,
    first_difference: Option<usize>,
}

fn media_path(dir: &Path, id: &str) -> std::path::PathBuf {
    dir.join(format!("asset-{id}.wav"))
}
pub fn plugin_hash(path: &Path) -> Result<String> {
    Ok(hash(&read_file(path, 64 * 1024 * 1024)?))
}

impl Project {
    pub fn create(dir: &Path, plugin: &Path, files: &[&Path]) -> Result<()> {
        ensure!(
            !files.is_empty() && files.len() <= 128,
            "expected 1..128 clips"
        );
        let plugin_sha256 = plugin_hash(plugin)?;
        let mut g = Effect::open(plugin)?;

        let mut p = Project {
            product: g.1.into(),
            plugin_sha256,
            media_sha256: vec![],
            document: Document {
                version: 1,
                project: (getrandom::u64()? >> 11).max(1),
                rate: RATE,
                assets: vec![],
                initial: State {
                    clips: vec![],
                    gain_mdb: 0,
                    parameters: Default::default(),
                },
                edits: vec![],
            },
            replacements: vec![],
            snapshots: vec![Snapshot::capture(&mut g)?],
        };
        let parent = dir
            .parent()
            .filter(|d| !d.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let staging = tempfile::tempdir_in(parent)?;
        let mut start = 0;
        for (i, file) in files.iter().enumerate() {
            let bytes = read_file(file, MAX_WAV)?;
            let length = audio::decode(&bytes)?.len() as u64;
            let id = p.import(staging.path(), &bytes, length)?;
            let frames = p.document.assets[id as usize - 1].frames;
            p.document.initial.clips.push(Clip {
                id: i as u64 + 1,
                asset: id,
                start,
                offset: 0,
                frames,
            });
            start += frames;
            ensure!(start <= audio::MAX_FRAMES as u64, "timeline too long");
        }
        p.save(staging.path(), false)?;
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        renameat_with(CWD, staging.path(), CWD, dir, RenameFlags::NOREPLACE)
            .context("choose a new project folder")?;
        File::open(parent)?.sync_all()?;
        Ok(())
    }

    fn import(&mut self, dir: &Path, bytes: &[u8], frames: u64) -> Result<u64> {
        let digest = hash(bytes);
        let file = media_path(dir, &digest);
        if file.exists() {
            ensure!(
                !file.is_symlink() && read_file(&file, MAX_WAV)? == bytes,
                "damaged asset"
            );
        } else {
            publish(&file, false, |out| Ok(out.write_all(bytes)?))?;
        }
        if let Some(i) = self.media_sha256.iter().position(|v| *v == digest) {
            return Ok(i as u64 + 1);
        }
        let id = self.media_sha256.len() as u64 + 1;
        self.media_sha256.push(digest);
        self.document.assets.push(Asset { id, frames });
        Ok(id)
    }
    pub fn read(dir: &Path) -> Result<Self> {
        let p: Self = serde_json::from_slice(&read_file(&dir.join(MANIFEST), 8 * 1024 * 1024)?)?;
        p.validate()?;
        Ok(p)
    }
    fn validate(&self) -> Result<()> {
        let d = &self.document;
        ensure!(
            self.media_sha256
                .iter()
                .chain([&self.plugin_sha256])
                .all(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())),
            "invalid checksum"
        );
        ensure!(
            matches!(
                self.product.as_str(),
                PRODUCT
                    | BLADE
                    | crate::host::LATE
                    | crate::host::DUCK
                    | crate::host::COMP
                    | crate::host::EQ
            ),
            "wrong product"
        );
        ensure!(
            d.edits.len() <= MAX_HISTORY
                && d.assets.len() <= MAX_HISTORY + 128
                && (1..=128).contains(&d.initial.clips.len()),
            "size limit exceeded"
        );
        ensure!(
            d.assets.len() == self.media_sha256.len()
                && d.assets
                    .iter()
                    .enumerate()
                    .all(|(i, a)| a.id == i as u64 + 1),
            "bad asset table"
        );
        ensure!(
            d.edits
                .iter()
                .enumerate()
                .all(|(i, e)| e.id == i as u64 + 1),
            "invalid request sequence"
        );
        let versions = self.versions()?;
        for state in &versions {
            if self.product == PRODUCT {
                ensure!(state.parameters.is_empty(), "unexpected parameters");
            } else {
                ensure!(
                    state.gain_mdb == 0
                        && (state.parameters.is_empty()
                            || self.product == BLADE
                                && state.parameters.keys().all(|id| (2..=6).contains(id))),
                    "unexpected parameters"
                );
            }
        }
        ensure!(
            self.snapshots.len() == versions.len()
                && self.snapshots.iter().all(|s| !s.bytes.is_empty()
                    && s.bytes.len() <= 1024
                    && hash(&s.bytes) == s.sha256),
            "bad CLAP state or checksum"
        );
        ensure!(
            versions[0]
                .clips
                .last()
                .is_some_and(|c| c.start + c.frames <= audio::MAX_FRAMES as u64),
            "timeline too long"
        );
        Ok(())
    }
    fn versions(&self) -> Result<Vec<State>> {
        self.document
            .replay()
            .map_err(|e| anyhow::anyhow!("history: {e:?}"))
    }
    fn save(&self, dir: &Path, replace: bool) -> Result<()> {
        self.validate()?;
        let data = serde_json::to_vec_pretty(self)?;
        ensure!(data.len() <= 8 * 1024 * 1024, "history too large");
        publish(
            &dir.join(MANIFEST),
            replace,
            |out| Ok(out.write_all(&data)?),
        )
    }
    pub fn head(&self) -> usize {
        self.document.edits.len()
    }
    pub(crate) fn state(&self, rev: usize) -> Result<State> {
        self.versions()?
            .get(rev)
            .cloned()
            .context("unknown revision")
    }
    fn open_effect(&self, path: &Path, rev: usize) -> Result<Effect> {
        let state = self.state(rev)?;
        ensure!(
            plugin_hash(path)? == self.plugin_sha256,
            "different CLAP binary"
        );
        let mut gain = Effect::open(path)?;
        ensure!(gain.1 == self.product, "product mismatch");
        gain.load(&self.snapshots[rev].bytes, &state)?;
        Ok(gain)
    }
    fn apply(&mut self, dir: &Path, edit: Edit, reuse: usize, new: Option<Snapshot>) -> Result<()> {
        ensure!(self.head() < MAX_HISTORY, "history limit reached");
        let req = Request {
            project: self.document.project,
            id: self.head() as u64 + 1,
            parent: self.head(),
            edit,
        };
        self.document.edits.push(req);
        self.snapshots.push(match new {
            Some(s) => s,
            None => self
                .snapshots
                .get(reuse)
                .context("unknown revision")?
                .clone(),
        });
        self.save(dir, true)
    }
    pub fn set_gain(&mut self, dir: &Path, plugin: &Path, mdb: i32) -> Result<()> {
        let mut g = self.open_effect(plugin, self.head())?;
        ensure!(self.product == PRODUCT, "gain requires Plain Gain");
        g.set(2, &format!("{} dB", f64::from(mdb) / 1000.))?;
        self.apply(
            dir,
            Edit::SetGain { mdb },
            self.head(),
            Some(Snapshot::capture(&mut g)?),
        )
    }
    pub fn set_blade(&mut self, dir: &Path, plugin: &Path, key: &str, text: &str) -> Result<()> {
        ensure!(self.product == BLADE, "parameter requires First Blade");
        let (id, value) = match key {
            "shape" if matches!(text, "Soft" | "Hard") => (6, text.to_owned()),
            "mix" | "output" | "drive" | "tone" => {
                let (id, lo, hi, unit) = match key {
                    "mix" => (2, 0., 100., "%"),
                    "output" => (3, -24., 24., "dB"),
                    "drive" => (4, 0., 24., "dB"),
                    _ => (5, 500., 20000., "Hz"),
                };
                let n = text.parse::<f64>()?;
                ensure!((lo..=hi).contains(&n), "parameter out of range");
                (id, format!("{n} {unit}"))
            }
            _ => anyhow::bail!("expected mix, output, drive, tone or shape (Soft/Hard)"),
        };
        let mut g = self.open_effect(plugin, self.head())?;
        g.set(id, &value)?;
        self.apply(
            dir,
            Edit::SetParameter { id, value },
            self.head(),
            Some(Snapshot::capture(&mut g)?),
        )
    }
    pub fn restore(&mut self, dir: &Path, revision: usize) -> Result<()> {
        self.apply(dir, Edit::Restore { revision }, revision, None)
    }
    pub fn replace(
        &mut self,
        dir: &Path,
        plugin: &Path,
        clip: u64,
        path: &Path,
        extra: usize,
    ) -> Result<()> {
        let current = self.state(self.head())?;
        let c = current
            .clips
            .iter()
            .find(|c| c.id == clip)
            .context("unknown clip")?;
        ensure!(c.offset == 0, "trimmed clips not supported");
        ensure!(self.head() < MAX_HISTORY, "history limit reached");
        let bytes = read_file(path, MAX_WAV)?;
        let new_frames = audio::decode(&bytes)?;
        ensure!(
            new_frames.len() as u64 == c.frames,
            "expected same clip length"
        );
        let start = c.start as usize;
        let boundary = start + new_frames.len();
        let end = boundary.checked_add(extra).context("range overflow")?;
        let mut before = self.timeline(dir, &current)?;

        let mut after = before.clone();
        after[start..boundary].copy_from_slice(&new_frames);
        drop(new_frames);
        // Use distinct instances with identical serialized state; never trim the tail.
        self.open_effect(plugin, self.head())?
            .process(&mut before, crate::host::BLOCK)?;
        self.open_effect(plugin, self.head())?
            .process(&mut after, crate::host::BLOCK)?;
        ensure!(end <= before.len(), "allowed tail exceeds render length");
        let diff = audio::differences(&before, &after, start..end)?;
        ensure!(
            diff.passed,
            "replacement rejected. First protected frame changed at {} (exclusive end {end})",
            diff.first_outside.unwrap_or_default()
        );
        self.replacements.push(ReplacementCheck {
            revision: self.head() + 1,
            clip,
            start,
            end,
            different_frames: diff.different_frames,
            first_difference: diff.first_difference,
        });
        let asset = self.import(dir, &bytes, c.frames)?;
        self.apply(dir, Edit::Replace { clip, asset }, self.head(), None)
    }
    fn timeline(&self, dir: &Path, state: &State) -> Result<Vec<audio::Frame>> {
        let last = state.clips.last().context("empty track")?;
        let mut audio = vec![[0.; 2]; (last.start + last.frames) as usize];
        for c in &state.clips {
            let file = media_path(dir, &self.media_sha256[c.asset as usize - 1]);
            ensure!(!file.is_symlink(), "asset symlinks not supported");
            let data = read_file(&file, MAX_WAV)?;
            let i = c.asset as usize - 1;
            ensure!(
                hash(&data) == self.media_sha256[i],
                "different asset {}",
                c.asset
            );
            let frames = audio::decode(&data)?;
            ensure!(
                frames.len() as u64 == self.document.assets[i].frames,
                "asset length mismatch"
            );
            let n = c.frames as usize;
            audio[c.start as usize..][..n].copy_from_slice(&frames[c.offset as usize..][..n]);
        }
        Ok(audio)
    }
    pub fn id(&self) -> u64 {
        self.document.project
    }
    pub fn binary_digest(&self) -> &str {
        &self.plugin_sha256
    }
    pub fn dry_input(&self, dir: &Path, rev: usize) -> Result<Vec<audio::Frame>> {
        self.timeline(dir, &self.state(rev)?)
    }
    pub fn live_input(
        &self,
        dir: &Path,
        plugin: &Path,
        rev: usize,
        insert: Option<&crate::insert::Insert>,
        keyed: bool,
    ) -> Result<(Vec<audio::Frame>, Effect)> {
        let input = self.timeline(dir, &self.state(rev)?)?;
        let effect = match insert {
            Some(i) => i.open(plugin, keyed)?,
            None => self.open_effect(plugin, rev)?,
        };
        ensure!(
            !keyed || crate::host::accepts_key(effect.1),
            "no sidechain input"
        );
        Ok((input, effect))
    }
    pub fn bounce(
        &self,
        dir: &Path,
        plugin: &Path,
        rev: usize,
        block: usize,
    ) -> Result<(Vec<audio::Frame>, crate::host::Timing)> {
        self.bounce_keyed(dir, plugin, rev, block, None)
    }
    pub fn bounce_keyed(
        &self,
        dir: &Path,
        plugin: &Path,
        rev: usize,
        block: usize,
        side: Option<&[audio::Frame]>,
    ) -> Result<(Vec<audio::Frame>, crate::host::Timing)> {
        let mut audio = self.timeline(dir, &self.state(rev)?)?;
        let timing = self
            .open_effect(plugin, rev)?
            .process_keyed(&mut audio, block, side)?;
        Ok((audio, timing))
    }
    pub fn render(
        &self,
        dir: &Path,
        plugin: &Path,
        rev: usize,
        out: &Path,
        block: usize,
        range: Option<std::ops::Range<usize>>,
    ) -> Result<()> {
        // Crop only after compensating the entire signal, including its tail.
        let (audio, timing) = self.bounce(dir, plugin, rev, block)?;
        let range = range.unwrap_or(0..audio.len());
        ensure!(
            range.start < range.end && range.end <= audio.len(),
            "invalid render range"
        );
        publish(out, false, |f| audio::encode(f, &audio[range]))?;
        println!("{}", serde_json::to_string(&timing)?);
        Ok(())
    }
}
