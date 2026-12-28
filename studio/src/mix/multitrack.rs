//! Disk sessions share the normal clip list, immutable media and edit commands.
//! Keep the plain-audio renderer bounded even when clips are hours apart.
use super::{Mix, Source, arrange::Clip};
use crate::{
    audio::{self, Frame},
    disk,
    host::RATE,
    project,
};
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, BufWriter, Seek},
    path::Path,
};
use tempfile::NamedTempFile;

pub const LIMIT: usize = 3 * 3600 * RATE as usize; // float stereo fits ordinary RIFF
const BLOCK: usize = 16384;
pub fn needs_disk(p: &Path) -> bool {
    p.is_dir()
        || p.is_file()
            && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav"))
            && hound::WavReader::open(p).is_ok_and(|r| r.duration() as usize > audio::MAX_FRAMES)
}
fn digest(file: &mut File) -> Result<String> {
    file.rewind()?;
    let mut h = Sha256::new();
    io::copy(file, &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}
fn verify(path: &Path, key: &str) -> Result<()> {
    ensure!(
        path.symlink_metadata()?.is_file() && digest(&mut File::open(path)?)? == key,
        "disk asset changed"
    );
    Ok(())
}
fn write(
    file: &mut File,
    frames: usize,
    mut read: impl FnMut(usize, usize) -> Result<Vec<Frame>>,
) -> Result<()> {
    let mut w = hound::WavWriter::new(
        BufWriter::new(file),
        hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )?;
    for at in (0..frames).step_by(BLOCK) {
        for pair in read(at, BLOCK.min(frames - at))? {
            w.write_sample(pair[0])?;
            w.write_sample(pair[1])?;
        }
    }
    w.finalize()?;
    Ok(())
}
impl Mix {
    pub fn on_disk(&self) -> bool {
        self.version == 2
    }
    pub fn disk_session(path: &Path, files: &[&str]) -> Result<Self> {
        ensure!(
            !path.try_exists()? && (1..=64).contains(&files.len()),
            "choose a new session and 1..64 inputs"
        );
        let mut m = Mix::empty();
        m.version = 2;
        for p in files {
            m.add_disk(path, Path::new(p))?;
        }
        m.publish_new(path)?;
        Ok(m)
    }
    pub fn add_disk(&mut self, path: &Path, input: &Path) -> Result<()> {
        ensure!(
            self.on_disk() && self.nodes.len() < 64,
            "need a disk session with a free track"
        );
        let mut src = disk::Source::media(input)?;
        let frames = src.len();
        ensure!(frames <= LIMIT, "disk session limit is three hours");
        let mut tmp = NamedTempFile::new_in(
            path.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new(".")),
        )?;
        write(tmp.as_file_mut(), frames, |at, n| src.read(at, n))?;
        let sha256 = digest(tmp.as_file_mut())?;
        let asset = path.with_file_name(format!("asset-{sha256}.wav"));
        if asset.try_exists()? {
            verify(&asset, &sha256)?
        } else {
            tmp.as_file().sync_all()?;
            tmp.persist_noclobber(asset)?;
        }
        let name = input
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Audio");
        self.append(name, Source::Audio { sha256, frames }, None)
    }
    pub fn disk_export(&self, path: &Path, out: &Path) -> Result<()> {
        ensure!(!out.try_exists()?, "choose a new WAV");
        let mut mixer = Mixer::open(path, self, true)?;
        project::publish(out, false, |file| {
            write(file, mixer.len, |at, n| mixer.read(at, n))
        })?;
        println!("{} tracks, {} frames", self.nodes.len(), mixer.len);
        Ok(())
    }
}
struct Track {
    input: disk::Source,
    clips: Vec<Clip>,
    gain: [f32; 2],
}
pub struct Mixer {
    tracks: Vec<Track>,
    pub len: usize,
}
impl Mixer {
    pub fn open(path: &Path, m: &Mix, check: bool) -> Result<Self> {
        ensure!(m.on_disk(), "expected a disk session");
        m.plan(path)?;
        let mut len = 0;
        let mut tracks = Vec::new();
        for n in &m.nodes {
            let Source::Audio { sha256, frames } = &n.source else {
                unreachable!()
            };
            ensure!(
                sha256.len() == 64 && sha256.bytes().all(|v| v.is_ascii_hexdigit()),
                "invalid disk digest"
            );
            let file = path.with_file_name(format!("asset-{sha256}.wav"));
            ensure!(file.symlink_metadata()?.is_file(), "expected local WAV");
            if check {
                verify(&file, sha256)?
            }
            let input = disk::Source::media(&file)?;
            ensure!(input.len() == *frames, "disk asset length changed");
            let clips = n.clips(path)?;
            if let Some(c) = clips.last() {
                len = len.max(c.end());
            }
            tracks.push(Track {
                input,
                clips,
                gain: n.arrangement.balance().map(|b| b * n.level),
            });
        }
        Ok(Self {
            tracks,
            len: len.max(1),
        })
    }
    #[cfg(feature = "desktop")]
    pub fn overview(&mut self, index: usize, bins: usize) -> Result<(usize, Vec<f32>)> {
        let input = &mut self.tracks[index].input;
        let step = input.len().div_ceil(bins);
        let mut peaks = vec![0f32; input.len().div_ceil(step)];
        for at in (0..input.len()).step_by(BLOCK) {
            for (i, pair) in input
                .read(at, BLOCK.min(input.len() - at))?
                .iter()
                .enumerate()
            {
                let v = &mut peaks[(at + i) / step];
                *v = v.max(pair[0].abs()).max(pair[1].abs());
            }
        }
        Ok((step, peaks))
    }
    pub fn read(&mut self, at: usize, n: usize) -> Result<Vec<Frame>> {
        ensure!(at < self.len && n <= self.len - at, "outside disk session");
        let mut out = vec![[0f32; 2]; n];
        let mut stem = vec![[0f32; 2]; n];
        for track in &mut self.tracks {
            if track.gain == [0., 0.] {
                continue;
            }
            stem.fill([0.; 2]);
            let clips = &track.clips;
            let first = clips.partition_point(|c| c.end() <= at);
            for (i, c) in clips.iter().enumerate().skip(first) {
                if c.start >= at + n {
                    break;
                }
                let start = c.start.max(at);
                let offset = start - c.start;
                let frames = c.end().min(at + n) - start;
                let pcm = track.input.read(c.offset + offset, frames)?;
                let up = c.fade_in.max(c.cross_in);
                let down = c
                    .fade_out
                    .max(clips.get(i + 1).map_or(0, |next| next.cross_in));
                for (j, frame) in pcm.into_iter().enumerate() {
                    let k = offset + j;
                    let amp = if k < up {
                        k as f32 / (up - 1) as f32
                    } else if k >= c.frames - down {
                        1. - (k - (c.frames - down)) as f32 / (down - 1) as f32
                    } else {
                        1.
                    };
                    let pair = &mut stem[start - at + j];
                    for ch in 0..2 {
                        pair[ch] += frame[ch] * amp;
                    }
                }
            }
            for (dst, src) in out.iter_mut().zip(&stem) {
                for ch in 0..2 {
                    dst[ch] += src[ch] * track.gain[ch];
                    ensure!(dst[ch].is_finite(), "disk mix overflow");
                }
            }
        }
        Ok(out)
    }
}
