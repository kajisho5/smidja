//! An arrangement references immutable local audio, or the unprocessed
//! timeline of a pinned VOLUND project. Times are absolute 48 kHz frames.
use super::{Mix, Node, Source, folder, track};
use crate::{
    audio::{self, Frame, MAX_FRAMES},
    host, media, project,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{Cursor, Write},
    path::Path,
};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<super::items::Asset>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain: Option<f32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mute: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
    pub start: usize,
    pub offset: usize,
    pub frames: usize,
    #[serde(default, skip_serializing_if = "zero")]
    pub fade_in: usize,
    #[serde(default, skip_serializing_if = "zero")]
    pub fade_out: usize,
    /// Number of shared frames with the previous clip, explicitly joined.
    #[serde(default, skip_serializing_if = "zero")]
    pub cross_in: usize,
}
fn zero(n: &usize) -> bool {
    *n == 0
}
fn outgoing(clips: &[Clip], i: usize) -> usize {
    clips.get(i + 1).map_or(0, |c| c.cross_in)
}
impl Clip {
    pub fn amplitude(self) -> f32 {
        if self.mute {
            0.
        } else {
            self.gain.unwrap_or(1.)
        }
    }
    pub fn offset_for(self, a: usize, b: usize) -> usize {
        self.offset
            + if self.reverse {
                self.end() - b
            } else {
                a - self.start
            }
    }
    pub fn end(self) -> usize {
        self.start + self.frames
    }
}
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Arrangement {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<super::lanes::Lane>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow: Option<super::lanes::Follow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frozen: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub take_group: Option<u64>,
    pub clips: Option<Vec<Clip>>,
    pub pan: f32,
    pub mute: bool,
}
impl Arrangement {
    pub fn unchanged(&self) -> bool {
        self == &Self::default()
    }
    pub fn balance(&self) -> [f32; 2] {
        if self.mute {
            [0.; 2]
        } else {
            [1. - self.pan.max(0.), 1. + self.pan.min(0.)]
        }
    }
    pub fn check(&self, bus: bool) -> Result<()> {
        ensure!((-1.0..=1.0).contains(&self.pan), "pan outside -1..1");
        if let Some(clips) = &self.clips {
            ensure!(!bus && clips.len() <= 1024, "bad clip list");
            let mut end = 0;
            for (i, c) in clips.iter().enumerate() {
                ensure!(
                    c.gain.is_none_or(|v| (0.0..=4.0).contains(&v)),
                    "invalid clip gain"
                );
                let cross_out = outgoing(clips, i);
                ensure!(
                    c.cross_in != 1
                        && c.fade_in != 1
                        && c.fade_out != 1
                        && c.cross_in < c.frames
                        && cross_out < c.frames
                        && (c.cross_in == 0 || c.fade_in == 0)
                        && (cross_out == 0 || c.fade_out == 0)
                        && c.fade_in
                            .max(c.cross_in)
                            .saturating_add(c.fade_out.max(cross_out))
                            <= c.frames,
                    "Reduce fade or undo join"
                );
                ensure!(
                    c.frames > 0
                        && (if c.cross_in == 0 {
                            c.start >= end
                        } else {
                            c.start.checked_add(c.cross_in) == Some(end)
                        })
                        && c.start.saturating_add(c.frames) <= super::multitrack::LIMIT
                        && c.offset.saturating_add(c.frames) <= super::multitrack::LIMIT,
                    "clip overlap or invalid bounds"
                );
                end = c.end();
            }
        }
        Ok(())
    }
    fn assemble(&self, data: Vec<Frame>, origin: usize) -> Result<(Vec<Frame>, usize)> {
        let Some(clips) = &self.clips else {
            return Ok((data, origin));
        };
        self.check(false)?;
        let Some(first) = clips.first() else {
            return Ok((vec![[0.; 2]], 0));
        };
        let mut result = vec![[0.; 2]; clips.last().unwrap().end() - first.start];
        for (i, c) in clips.iter().enumerate() {
            let src = data
                .get(c.offset..c.offset + c.frames)
                .context("clip extends beyond audio")?;
            let dst = &mut result[c.start - first.start..c.end() - first.start];
            let up = c.cross_in.max(c.fade_in);
            let down = outgoing(clips, i).max(c.fade_out);
            dst[up..].copy_from_slice(&src[up..]);
            for k in 0..up {
                let gain = k as f32 / (up - 1) as f32;
                for channel in 0..2 {
                    dst[k][channel] += src[k][channel] * gain;
                }
            }
            for k in 0..down {
                let gain = 1. - k as f32 / (down - 1) as f32;
                for sample in &mut dst[c.frames - down + k] {
                    *sample *= gain;
                }
            }
        }
        Ok((result, first.start))
    }
}

impl Node {
    pub fn clips(&self, path: &Path) -> Result<Vec<Clip>> {
        self.arrangement.check(matches!(self.source, Source::Bus))?;
        if let Some(c) = &self.arrangement.clips {
            return Ok(c.clone());
        }
        Ok(match self.source {
            Source::Audio { frames, .. } => vec![Clip {
                start: 0,
                offset: 0,
                frames,
                ..Default::default()
            }],
            Source::Track {
                revision, start, ..
            } => {
                let p = track(&folder(path, &self.id)?)?;
                p.state(revision)?
                    .clips
                    .iter()
                    .map(|c| Clip {
                        start: start + c.start as usize,
                        offset: c.start as usize,
                        frames: c.frames as usize,
                        ..Default::default()
                    })
                    .collect()
            }
            Source::Bus | Source::Midi(_) => vec![],
        })
    }
    pub(super) fn first_effect(
        &self,
        binaries: &BTreeMap<String, &Path>,
    ) -> Result<Option<host::Effect>> {
        let effect = if let Some(insert) = &self.insert {
            if insert.bypassed {
                None
            } else {
                let bin = binaries
                    .get(&insert.sha256)
                    .context("supply matching insert")?;
                Some(insert.open(bin, self.sidechain.is_some())?)
            }
        } else {
            ensure!(self.sidechain.is_none(), "no sidechain input");
            None
        };
        Ok(effect)
    }
    pub(super) fn material(
        &self,
        path: &Path,
        binaries: &BTreeMap<String, &Path>,
        grid: super::grid::Grid,
    ) -> Result<(Vec<Frame>, Option<host::Effect>, usize)> {
        if matches!(self.source, Source::Audio { .. }) && self.arrangement.clips.is_some() {
            let (mut media, start, end) = super::multitrack::Media::open(path, self, grid, true)?;
            ensure!(end <= MAX_FRAMES, "use a disk session for long audio");
            let mut pcm = vec![[0.; 2]; end - start];
            for (i, buf) in pcm.chunks_mut(16384).enumerate() {
                media.fill(start + i * 16384, buf)?;
            }
            let mut effect = self.first_effect(binaries)?;
            if let (Some(e), Some(i)) = (&mut effect, &self.insert) {
                e.automate(i, start)?;
            }
            return Ok((pcm, effect, start));
        }
        let (pcm, mut effect, origin) = match &self.source {
            Source::Track {
                project,
                revision,
                start,
            } => {
                let dir = folder(path, &self.id)?;
                let p = track(&dir)?;
                ensure!(p.id() == *project, "project changed: {}", self.id);
                let (data, effect) = self.source_audio(&dir, &p, *revision, binaries)?;
                (data, effect, *start)
            }
            Source::Audio { sha256, frames } => {
                ensure!(
                    sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit()),
                    "invalid asset digest"
                );
                let file = path.with_file_name(format!("asset-{sha256}.wav"));
                ensure!(file.symlink_metadata()?.is_file(), "expected local audio");
                let data = project::read_file(&file, project::MAX_WAV)?;
                ensure!(
                    project::hash(&data) == *sha256,
                    "audio changed: {}",
                    self.id
                );
                let pcm = audio::decode(&data)?;
                ensure!(pcm.len() == *frames, "asset length mismatch");
                let effect = self.first_effect(binaries)?;
                (pcm, effect, 0)
            }
            Source::Midi(part) => (part.render(grid)?, self.first_effect(binaries)?, 0),
            Source::Bus => bail!("bus has no source"),
        };
        let (pcm, start) = self.arrangement.assemble(pcm, origin)?;
        if let (Some(e), Some(i)) = (&mut effect, &self.insert) {
            e.automate(i, start)?;
        }
        Ok((pcm, effect, start))
    }
    pub fn edit(&mut self, path: &Path, args: &[&str]) -> Result<()> {
        match args {
            ["pan", v] => self.arrangement.pan = v.parse()?,
            ["mute", mode @ ("on" | "off")] => self.arrangement.mute = *mode == "on",
            ["reset"] => self.arrangement.clips = None,
            [op, index, rest @ ..] => {
                let mut clips = self.clips(path)?;
                let i = index
                    .parse::<usize>()?
                    .checked_sub(1)
                    .context("clips start at 1")?;
                let c = *clips.get(i).context("missing clip")?;
                match (*op, rest) {
                    ("gain", [g]) => {
                        self.asset()?;
                        let amp = g.parse::<f32>()?;
                        clips[i].gain = (amp != 1.).then_some(amp);
                    }
                    ("item-mute", [v @ ("on" | "off")]) => {
                        self.asset()?;
                        clips[i].mute = *v == "on";
                    }
                    ("reverse", []) => {
                        self.asset()?;
                        clips[i].reverse = !c.reverse;
                    }
                    ("fade", [up, down]) => {
                        clips[i].fade_in = up.parse()?;
                        clips[i].fade_out = down.parse()?;
                    }
                    ("crossfade", [value]) => {
                        let n = value.parse::<usize>()?;
                        let next = clips.get(i + 1).context("Select left clip of pair")?;
                        let old = next.cross_in;
                        ensure!(c.end() == next.start + old, "Clips must touch");
                        ensure!(
                            n < c.frames && n < next.frames && n != 1,
                            "Invalid crossfade length"
                        );
                        clips[i + 1].cross_in = n;
                        for tail in &mut clips[i + 1..] {
                            tail.start = tail.start + old - n;
                        }
                    }
                    ("move", [v]) => {
                        ensure!(
                            c.cross_in == 0 && outgoing(&clips, i) == 0,
                            "Undo join before moving"
                        );
                        clips[i].start = v.parse()?;
                        clips.sort_by_key(|c| c.start);
                    }
                    ("split", [v]) => {
                        let frame = v.parse::<usize>()?;
                        ensure!(c.start < frame && frame < c.end(), "split inside clip");
                        clips[i].offset = c.offset_for(c.start, frame);
                        clips[i].frames = frame - c.start;
                        clips[i].fade_out = 0;
                        clips.insert(
                            i + 1,
                            Clip {
                                start: frame,
                                offset: c.offset_for(frame, c.end()),
                                frames: c.end() - frame,
                                fade_in: 0,
                                cross_in: 0,
                                ..c
                            },
                        );
                    }
                    ("trim", [from, to]) => {
                        let (a, b) = (from.parse::<usize>()?, to.parse::<usize>()?);
                        ensure!(a >= c.start && b <= c.end() && a < b, "trim inside clip");
                        clips[i] = Clip {
                            start: a,
                            offset: c.offset_for(a, b),
                            frames: b - a,
                            ..c
                        };
                    }
                    ("duplicate", []) => {
                        for other in &mut clips[i + 1..] {
                            other.start = other.start.saturating_add(c.frames);
                        }
                        clips.insert(
                            i + 1,
                            Clip {
                                start: c.end(),
                                cross_in: 0,
                                ..c
                            },
                        );
                    }
                    ("slip", [delta]) => {
                        let Source::Audio { frames, .. } = self.source else {
                            bail!("slip requires imported audio")
                        };
                        let frames = c.asset.map_or(frames, |m| m.frames);
                        let offset = c
                            .offset
                            .checked_add_signed(delta.parse()?)
                            .context("before start of media")?;
                        ensure!(
                            offset <= frames.saturating_sub(c.frames),
                            "past end of media"
                        );
                        clips[i].offset = offset;
                    }
                    ("insert-gap", [length]) => {
                        let gap = length.parse::<usize>()?;
                        ensure!(
                            gap > 0 && c.cross_in == 0,
                            "select a boundary without a crossfade"
                        );
                        for tail in &mut clips[i..] {
                            tail.start = tail.start.checked_add(gap).context("gap too large")?;
                        }
                    }
                    ("ripple-delete", []) => {
                        ensure!(
                            c.cross_in == 0 && outgoing(&clips, i) == 0,
                            "undo join before ripple delete"
                        );
                        clips.remove(i);
                        for tail in &mut clips[i..] {
                            tail.start -= c.frames;
                        }
                    }
                    ("delete", []) => {
                        clips.remove(i);
                        if let Some(next) = clips.get_mut(i) {
                            next.cross_in = 0;
                        }
                    }
                    _ => bail!("unknown clip edit"),
                }
                self.arrangement.clips = Some(clips);
            }
            _ => bail!("unknown edit"),
        }
        self.arrangement.check(matches!(self.source, Source::Bus))
    }
}

impl Mix {
    pub fn empty() -> Self {
        Self {
            version: 1,
            cues: vec![],
            grid: Default::default(),
            nodes: vec![],
        }
    }
    pub fn import(&mut self, path: &Path, file: &Path, at: usize) -> Result<()> {
        if crate::midi::is_midi(file) {
            return self.import_midi(file);
        }
        if self.on_disk() {
            return self.add_disk(path, file);
        }
        let pcm = media::import(file)?;
        self.add_audio(
            path,
            file.file_stem().and_then(|v| v.to_str()).unwrap_or("Audio"),
            &pcm,
            at,
        )
    }
    pub fn add_audio(&mut self, path: &Path, name: &str, pcm: &[Frame], at: usize) -> Result<()> {
        ensure!(
            self.nodes.len() < super::MAX_NODES
                && !pcm.is_empty()
                && at.saturating_add(pcm.len()) <= MAX_FRAMES,
            "session limit exceeded"
        );
        let mut bytes = Cursor::new(Vec::new());
        audio::encode(&mut bytes, pcm)?;
        let bytes = bytes.into_inner();
        let sha256 = project::hash(&bytes);
        let dest = path.with_file_name(format!("asset-{sha256}.wav"));
        if dest.try_exists()? {
            ensure!(
                dest.symlink_metadata()?.is_file()
                    && project::read_file(&dest, project::MAX_WAV)? == bytes,
                "asset conflict"
            );
        } else {
            project::publish(&dest, false, |f| Ok(f.write_all(&bytes)?))?;
        }
        let frames = pcm.len();
        let clips = if at == 0 {
            None
        } else {
            Some(vec![Clip {
                start: at,
                offset: 0,
                frames,
                ..Default::default()
            }])
        };
        self.append(name, Source::Audio { sha256, frames }, clips)
    }
    pub(crate) fn append(
        &mut self,
        name: &str,
        source: Source,
        clips: Option<Vec<Clip>>,
    ) -> Result<()> {
        ensure!(self.nodes.len() < super::MAX_NODES, "Track limit");
        let mut stem: String = name
            .chars()
            .take(18)
            .map(|c| {
                if c.is_alphanumeric() || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        if stem.is_empty() || stem == "master" {
            stem = "Audio".into();
        }
        let mut id = stem.clone();
        let mut i = 1;
        while self.nodes.iter().any(|n| n.id == id) {
            i += 1;
            id = format!("{stem}-{i}");
        }
        self.nodes.push(Node {
            id,
            source,
            level: 1.,
            output: Some("master".into()),
            trim: vec![],
            sends: vec![],
            sidechain: None,
            insert: None,
            after: vec![],
            bypass_original: false,
            arrangement: Arrangement {
                clips,
                ..Default::default()
            },
        });
        Ok(())
    }
    pub fn from_files(path: &Path, files: &[&str]) -> Result<Self> {
        ensure!(
            !path.try_exists()? && (1..=super::MAX_NODES).contains(&files.len()),
            "need a new session path and 1..{} inputs",
            super::MAX_NODES
        );
        let mut mix = Self::empty();
        if files
            .iter()
            .any(|p| super::multitrack::needs_disk(Path::new(p)))
        {
            mix.version = 2;
        }
        for file in files {
            mix.import(path, Path::new(file), 0)?;
        }
        mix.publish_new(path)?;
        Ok(mix)
    }
    pub fn publish_new(&self, path: &Path) -> Result<()> {
        self.plan(path)?;
        let mut total = 0;
        for n in &self.nodes {
            match &n.source {
                Source::Audio { frames, .. } => total += *frames,
                Source::Midi(p) => total += p.validate(self.grid)?,
                _ => {}
            }
        }
        ensure!(
            self.on_disk() || total <= 4 * (MAX_FRAMES + audio::MAX_TAIL),
            "session exceeds buffer budget"
        );
        let data = self.document()?;
        project::publish(path, false, |f| Ok(f.write_all(&data)?))
    }
}
