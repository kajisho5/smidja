//! Clip-local references keep source audio immutable. None means the parent
//! track's original WAV, so pre-existing single-source projects stay identical.
use super::{Mix, Node, Source, arrange::Clip};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    #[serde(with = "hex")]
    sha256: [u8; 32],
    pub frames: usize,
}
mod hex {
    use serde::{Deserialize, Deserializer, Serializer};
    use std::fmt::Write;
    pub fn decode(s: &str) -> Result<[u8; 32], &'static str> {
        if s.len() != 64 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("invalid asset digest");
        }
        let mut bytes = [0; 32];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b =
                u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).map_err(|_| "invalid asset digest")?;
        }
        Ok(bytes)
    }
    pub fn encode(b: &[u8; 32]) -> String {
        let mut s = String::with_capacity(64);
        for n in b {
            write!(s, "{n:02x}").unwrap();
        }
        s
    }
    pub fn serialize<S: Serializer>(b: &[u8; 32], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&encode(b))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 32], D::Error> {
        decode(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}
impl Asset {
    #[cfg(feature = "desktop")]
    pub(crate) fn recorded(sha256: &str, frames: usize) -> Result<Self> {
        Ok(Self {
            sha256: hex::decode(sha256).map_err(anyhow::Error::msg)?,
            frames,
        })
    }
    pub fn key(self) -> String {
        hex::encode(&self.sha256)
    }
}
impl Node {
    pub fn asset(&self) -> Result<Asset> {
        let Source::Audio { sha256, frames } = &self.source else {
            bail!("select an audio track")
        };
        Ok(Asset {
            sha256: hex::decode(sha256).map_err(anyhow::Error::msg)?,
            frames: *frames,
        })
    }
}
impl Mix {
    pub fn load_asset(&self, path: &Path, file: &Path) -> Result<Asset> {
        ensure!(!crate::midi::is_midi(file), "expected audio");
        let mut staging = Self::empty();
        if self.on_disk() {
            staging.enable_disk();
        }
        staging.import(path, file, 0)?;
        staging.nodes[0].asset()
    }
}

impl Clip {
    // Keep points on the original timeline. A cut inside a fade would
    // change the retained part's envelope; never silently redraw it.
    pub fn excerpt(self, first: usize, last: usize) -> Result<Self> {
        ensure!(
            self.start <= first && first < last && last <= self.end(),
            "outside clip"
        );
        let mut part = self;
        if first != self.start {
            ensure!(
                first - self.start >= self.fade_in.max(self.cross_in),
                "cut inside fade"
            );
            part.fade_in = 0;
            part.cross_in = 0;
        }
        if last != self.end() {
            ensure!(self.end() - last >= self.fade_out, "cut inside fade");
            part.fade_out = 0;
        }
        part.offset = self.offset_for(first, last);
        part.frames = last - first;
        part.start = first;
        Ok(part)
    }
}
impl Node {
    pub fn splice(&mut self, path: &Path, incoming: Clip, mode: &str) -> Result<()> {
        self.splice_run(path, vec![incoming], mode)
    }
    pub(super) fn splice_run(
        &mut self,
        path: &Path,
        mut incoming: Vec<Clip>,
        mode: &str,
    ) -> Result<()> {
        let base = self.asset()?;
        let at = incoming.first().context("empty range")?.start;
        let mut end = at;
        for c in &mut incoming {
            ensure!(
                c.start == end
                    && c.frames > 0
                    && c.start.saturating_add(c.frames) <= super::multitrack::LIMIT,
                "choose consecutive items without gaps or overlaps"
            );
            end = c.end();
            if c.asset == Some(base) {
                c.asset = None
            }
        }
        let mut next = vec![];
        for c in self.clips(path)? {
            if c.end() <= at || mode == "place" || (mode == "replace" && c.start >= end) {
                next.push(c);
                continue;
            }
            if c.start < at {
                next.push(c.excerpt(c.start, at)?)
            }
            match mode {
                "insert" => {
                    let mut tail = c.excerpt(c.start.max(at), c.end())?;
                    tail.start = tail.start.saturating_add(end - at);
                    next.push(tail);
                }
                "replace" => {
                    if c.end() > end {
                        next.push(c.excerpt(end, c.end())?);
                    }
                }
                _ => bail!("expected place, insert or replace"),
            }
        }
        next.extend(incoming);
        next.sort_by_key(|c| c.start);
        self.arrangement.clips = Some(next);
        self.arrangement.check(false)
    }
}
impl Mix {
    pub fn place_audio(
        &mut self,
        path: &Path,
        row: usize,
        input: &Path,
        at: usize,
        mode: &str,
    ) -> Result<()> {
        ensure!(
            matches!(mode, "place" | "insert" | "replace"),
            "expected place, insert or replace"
        );
        self.nodes[row].asset()?;
        let asset = self.load_asset(path, input)?;
        let clip = Clip {
            start: at,
            frames: asset.frames,
            asset: Some(asset),
            ..Default::default()
        };
        self.nodes[row].splice(path, clip, mode)
    }
    pub fn comp(
        &mut self,
        path: &Path,
        target: usize,
        take: usize,
        start: usize,
        end: usize,
    ) -> Result<()> {
        ensure!(
            target != take && start < end,
            "choose two audio tracks and a range"
        );
        let base = self.nodes[take].asset()?;
        let mut parts = self.nodes[take]
            .clips(path)?
            .into_iter()
            .filter(|c| c.start < end && start < c.end());
        let c = parts.next().context("No clip in range")?;
        ensure!(
            parts.next().is_none(),
            "range must fit a single take clip outside crossfades"
        );
        let mut part = c.excerpt(start, end)?;
        part.asset = Some(c.asset.unwrap_or(base));
        part.cross_in = 0;
        self.nodes[target].splice(path, part, "replace")
    }
    pub fn items(
        &mut self,
        path: &Path,
        selection: &[(usize, usize)],
        op: &str,
        value: &str,
    ) -> Result<()> {
        use std::collections::{BTreeMap, BTreeSet};
        ensure!(!selection.is_empty(), "select audio items");
        let mut rows = BTreeMap::<usize, BTreeSet<usize>>::new();
        for &(i, j) in selection {
            ensure!(
                rows.entry(i).or_default().insert(j),
                "duplicate selected item"
            );
        }
        for (i, selected) in rows {
            let n = self.nodes.get_mut(i).context("unknown row")?;
            n.asset()?;
            let clips = n.clips(path)?;
            ensure!(
                selected.last().is_some_and(|j| *j < clips.len()),
                "invalid item number"
            );
            let mut result = vec![];
            for (j, &original) in clips.iter().enumerate() {
                if !selected.contains(&j) {
                    result.push(original);
                    continue;
                }
                let mut c = original;
                if matches!(op, "move" | "copy" | "delete") {
                    ensure!(
                        (c.cross_in == 0 || selected.contains(&j.saturating_sub(1)))
                            && (clips.get(j + 1).is_none_or(|k| k.cross_in == 0)
                                || selected.contains(&(j + 1))),
                        "select both sides of crossfade"
                    );
                }
                match op {
                    "move" | "copy" => {
                        if op == "copy" {
                            result.push(original);
                        }
                        c.start = c
                            .start
                            .checked_add_signed(value.parse()?)
                            .context("invalid new start")?;
                    }
                    "delete" if value.is_empty() => continue,
                    "reverse" if value.is_empty() => c.reverse = !c.reverse,
                    "mute" if matches!(value, "on" | "off" | "toggle") => {
                        c.mute = if value == "toggle" {
                            !c.mute
                        } else {
                            value == "on"
                        }
                    }
                    "gain" => {
                        let amp = value.parse::<f32>()?;
                        c.gain = (amp != 1.).then_some(amp);
                    }
                    _ => bail!("invalid item edit"),
                }
                result.push(c);
            }
            result.sort_by_key(|c| c.start);
            n.arrangement.clips = Some(result);
            n.arrangement.check(false)?;
        }
        Ok(())
    }

    pub fn choose_take(&mut self, row: usize) -> Result<()> {
        let group = self.nodes[row]
            .arrangement
            .take_group
            .context("Not a loop take")?;
        for (i, n) in self.nodes.iter_mut().enumerate() {
            if n.arrangement.take_group == Some(group) {
                n.arrangement.mute = i != row;
            }
        }
        Ok(())
    }
    pub fn edit_items(&self, path: &Path, out: &Path, args: &[&str]) -> Result<()> {
        let mut next = self.clone();
        match args {
            ["glue", id, first, last] => next.glue(
                path,
                self.row(id)?,
                first
                    .parse::<usize>()?
                    .checked_sub(1)
                    .context("items start at 1")?,
                last.parse::<usize>()?
                    .checked_sub(1)
                    .context("items start at 1")?,
            )?,
            ["stretch", id, number, frames, pitch] => next.stretch(
                path,
                self.row(id)?,
                number
                    .parse::<usize>()?
                    .checked_sub(1)
                    .context("items start at 1")?,
                frames.parse()?,
                pitch.parse()?,
            )?,
            ["choose", id] => next.choose_take(self.row(id)?)?,
            [mode @ ("place" | "insert" | "replace"), id, input, at] => {
                next.place_audio(path, self.row(id)?, Path::new(input), at.parse()?, mode)?
            }
            ["comp", target, take, a, b] => next.comp(
                path,
                self.row(target)?,
                self.row(take)?,
                a.parse()?,
                b.parse()?,
            )?,
            [op, pairs, values @ ..] if values.len() <= 1 => {
                let selection = pairs
                    .split(',')
                    .map(|pair| -> Result<_> {
                        let (id, no) = pair.split_once(':').context("use TRACK:ITEM,TRACK:ITEM")?;
                        Ok((
                            self.row(id)?,
                            no.parse::<usize>()?
                                .checked_sub(1)
                                .context("items start at 1")?,
                        ))
                    })
                    .collect::<Result<Vec<_>>>()?;
                next.items(path, &selection, op, values.first().copied().unwrap_or(""))?;
            }
            _ => bail!("invalid mix-items command"),
        }
        self.save_copy(path, out, &next)
    }
}

impl Mix {
    /// Replace only the selected source span. Gain, fades and reversal stay
    /// editable. No later clips move and no time DSP runs inside playback.
    pub fn stretch(
        &mut self,
        path: &Path,
        row: usize,
        index: usize,
        frames: usize,
        pitch: f64,
    ) -> Result<()> {
        use super::multitrack;
        use std::{
            fs::File,
            io::{BufReader, Read},
        };
        self.check(path)?;
        let n = &self.nodes[row];
        ensure!(n.arrangement.frozen.is_none(), "Thaw before stretching");
        let mut clips = n.clips(path)?;
        let old = *clips.get(index).context("missing clip")?;
        let asset = old.asset.unwrap_or(n.asset()?);
        ensure!(
            old.cross_in == 0 && clips.get(index + 1).is_none_or(|c| c.cross_in == 0),
            "unjoin before stretching"
        );
        let limit = if self.on_disk() {
            multitrack::LIMIT
        } else {
            crate::audio::MAX_FRAMES
        };
        ensure!(
            old.frames >= 4800
                && frames >= 4800
                && frames <= limit - old.start
                && frames <= old.frames * 2
                && frames * 2 >= old.frames
                && (-12.0..=12.0).contains(&pitch),
            "use at least 0.1 s, half to double duration and +/-12 semitones"
        );
        if frames == old.frames && pitch == 0. {
            return Ok(());
        }
        clips[index].frames = frames;
        clips[index].offset = 0;
        let mut layout = n.arrangement.clone();
        layout.clips = Some(clips);
        layout.check(false)?;
        let mut input = multitrack::file_source(path, &asset.key(), asset.frames, true)?;
        let mut source = tempfile::tempfile()?;
        multitrack::write(&mut source, old.frames, |at, len| {
            input.read(old.offset + at, len)
        })?;
        let mut pcm = BufReader::new(crate::media::stretch(source, old.frames, frames, pitch)?);
        let temp = tempfile::tempdir()?;
        let out = temp.path().join("stretch.wav");
        multitrack::write(&mut File::create(&out)?, frames, |_, len| {
            let mut block = vec![[0.; 2]; len];
            for sample in block.iter_mut().flatten() {
                let mut b = [0u8; 4];
                pcm.read_exact(&mut b)?;
                *sample = f32::from_le_bytes(b);
                ensure!(sample.is_finite(), "invalid stretch output");
            }
            Ok(block)
        })?;
        layout.clips.as_mut().unwrap()[index].asset = Some(self.load_asset(path, &out)?);
        self.nodes[row].arrangement = layout;
        self.check(path)
    }
}

impl Mix {
    /// Commit only the source edits, including internal gaps and fades.
    /// All track processing remains live after gluing.
    pub fn glue(&mut self, path: &Path, row: usize, first: usize, last: usize) -> Result<()> {
        use super::multitrack::{Media, write};
        self.check(path)?;
        let n = &self.nodes[row];
        n.asset()?;
        ensure!(n.arrangement.frozen.is_none(), "Thaw before gluing");
        let mut clips = n.clips(path)?;
        ensure!(
            first <= last && last < clips.len(),
            "select a continuous range of clips"
        );
        ensure!(
            clips[first].cross_in == 0 && clips.get(last + 1).is_none_or(|c| c.cross_in == 0),
            "Include both sides of crossfade"
        );
        let start = clips[first].start;
        let frames = clips[last].end() - start;
        let (mut media, _, _) = Media::open(path, n, self.grid, true)?;
        let temp = tempfile::tempdir()?;
        let wav = temp.path().join("glue.wav");
        write(&mut std::fs::File::create(&wav)?, frames, |at, n| {
            let mut block = vec![[0.; 2]; n];
            media.fill(at + start, &mut block)?;
            Ok(block)
        })?;
        let asset = self.load_asset(path, &wav)?;
        clips.splice(
            first..=last,
            [Clip {
                start,
                frames,
                asset: Some(asset),
                ..Default::default()
            }],
        );
        self.nodes[row].arrangement.clips = Some(clips);
        self.check(path)
    }
}
