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

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    pub start: usize,
    pub offset: usize,
    pub frames: usize,
}
impl Clip {
    pub fn end(self) -> usize {
        self.start + self.frames
    }
}
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Arrangement {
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
            for c in clips {
                ensure!(
                    c.frames > 0
                        && c.start >= end
                        && c.start.saturating_add(c.frames) <= MAX_FRAMES
                        && c.offset.saturating_add(c.frames) <= MAX_FRAMES,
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
        for c in clips {
            let src = data
                .get(c.offset..c.offset + c.frames)
                .context("clip extends beyond audio")?;
            result[c.start - first.start..c.end() - first.start].copy_from_slice(src);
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
                    })
                    .collect()
            }
            Source::Bus => vec![],
        })
    }
    pub(super) fn material(
        &self,
        path: &Path,
        binaries: &BTreeMap<String, &Path>,
    ) -> Result<(Vec<Frame>, Option<host::Effect>, usize)> {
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
                (pcm, effect, 0)
            }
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
                    ("move", [v]) => {
                        clips[i].start = v.parse()?;
                        clips.sort_by_key(|c| c.start);
                    }
                    ("split", [v]) => {
                        let frame = v.parse::<usize>()?;
                        ensure!(c.start < frame && frame < c.end(), "split inside clip");
                        clips[i].frames = frame - c.start;
                        clips.insert(
                            i + 1,
                            Clip {
                                start: frame,
                                offset: c.offset + frame - c.start,
                                frames: c.end() - frame,
                            },
                        );
                    }
                    ("trim", [from, to]) => {
                        let (a, b) = (from.parse::<usize>()?, to.parse::<usize>()?);
                        ensure!(a >= c.start && b <= c.end() && a < b, "trim inside clip");
                        clips[i] = Clip {
                            start: a,
                            offset: c.offset + a - c.start,
                            frames: b - a,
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
                                ..c
                            },
                        );
                    }
                    ("delete", []) => {
                        clips.remove(i);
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
            nodes: vec![],
        }
    }
    pub fn import(&mut self, path: &Path, file: &Path, at: usize) -> Result<()> {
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
            self.nodes.len() < 64 && !pcm.is_empty() && at.saturating_add(pcm.len()) <= MAX_FRAMES,
            "session limit exceeded"
        );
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
            }])
        };
        self.nodes.push(Node {
            id,
            source: Source::Audio { sha256, frames },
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
            !path.try_exists()? && (1..=64).contains(&files.len()),
            "need a new session path and 1..64 files"
        );
        let mut mix = Self::empty();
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
            if let Source::Audio { frames, .. } = n.source {
                total += frames;
            }
        }
        ensure!(
            total <= 4 * (MAX_FRAMES + audio::MAX_TAIL),
            "session exceeds buffer budget"
        );
        project::publish(path, false, |f| Ok(serde_json::to_writer_pretty(f, self)?))
    }
}
