//! Disk sessions share the normal clip list, immutable media and edit commands.
//! Keep the audio and MIDI renderer bounded even when clips are hours apart.
use super::{Mix, Source, arrange::Clip, items::Asset};
use crate::{
    audio::{self, Frame},
    disk,
    host::RATE,
    project,
};
use anyhow::{Result, ensure};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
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
pub(crate) fn digest(file: &mut File) -> Result<String> {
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
pub(crate) fn write(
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
    pub fn enable_disk(&mut self) {
        self.version = 2;
    }
    pub fn on_disk(&self) -> bool {
        self.version == 2
    }
    pub fn disk_session(path: &Path, files: &[&str]) -> Result<Self> {
        ensure!(
            !path.try_exists()? && (1..=super::MAX_NODES).contains(&files.len()),
            "choose a new session and 1..{} inputs",
            super::MAX_NODES
        );
        let mut m = Mix::empty();
        m.version = 2;
        for p in files {
            m.import(path, Path::new(p), 0)?;
        }
        m.publish_new(path)?;
        Ok(m)
    }
    pub fn add_disk(&mut self, path: &Path, input: &Path) -> Result<()> {
        ensure!(
            self.on_disk() && self.nodes.len() < super::MAX_NODES,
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
    pub fn disk_export(&self, path: &Path, out: &Path, plugins: &[&str]) -> Result<()> {
        ensure!(!out.try_exists()?, "choose a new WAV");
        let mut mixer = Mixer::open(path, self, true, plugins)?;
        project::publish(out, false, |file| {
            write(file, mixer.len, |at, n| mixer.read(at, n))
        })?;
        println!("{} tracks, {} frames", self.nodes.len(), mixer.len);
        Ok(())
    }
}

use super::{Node, graph::Graph, grid::Grid};
use crate::{host, midi};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
    mpsc,
};

pub(super) enum Media {
    Audio {
        inputs: BTreeMap<Option<Asset>, disk::Source>,
        clips: Vec<Clip>,
    },
    Midi(midi::Sequence),
    SoundFont(Box<midi::soundfont::Player>),
}
pub(crate) fn file_source(
    path: &Path,
    sha256: &str,
    frames: usize,
    check: bool,
) -> Result<disk::Source> {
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
    ensure!(input.len() == frames, "disk asset length changed");

    Ok(input)
}
impl Media {
    pub(super) fn open(
        path: &Path,
        n: &Node,
        g: Grid,
        check: bool,
    ) -> Result<(Self, usize, usize)> {
        match &n.source {
            Source::Audio { sha256, frames } => {
                let mut inputs = BTreeMap::new();
                inputs.insert(None, file_source(path, sha256, *frames, check)?);
                let clips = n.clips(path)?;
                for c in &clips {
                    if let Some(asset) = c.asset
                        && let std::collections::btree_map::Entry::Vacant(entry) =
                            inputs.entry(c.asset)
                    {
                        entry.insert(file_source(path, &asset.key(), asset.frames, check)?);
                    }
                }
                let start = clips.first().map_or(0, |c| c.start);
                let end = clips.last().map_or(1, |c| c.end());
                Ok((Self::Audio { inputs, clips }, start, end))
            }
            Source::Midi(p) => {
                let end = p.validate(g)?;
                let source = match &p.sf2 {
                    Some(key) => {
                        Self::SoundFont(Box::new(midi::soundfont::Player::open(p, g, key)?))
                    }
                    None => Self::Midi(p.sequence(g)?),
                };
                Ok((source, 0, end))
            }
            _ => anyhow::bail!("no disk source"),
        }
    }
    pub(super) fn fill(&mut self, at: usize, stem: &mut [Frame]) -> Result<()> {
        stem.fill([0.; 2]);
        let n = stem.len();
        match self {
            Self::Midi(seq) => seq.fill(at, stem),
            Self::SoundFont(seq) => seq.fill(at, stem)?,
            Self::Audio { inputs, clips } => {
                let first = clips.partition_point(|c| c.end() <= at);
                for (i, c) in clips.iter().enumerate().skip(first) {
                    if c.start >= at + n {
                        break;
                    }
                    let start = c.start.max(at);
                    let offset = start - c.start;
                    let frames = c.end().min(at + n) - start;
                    if c.mute {
                        continue;
                    }
                    let input = inputs.get_mut(&c.asset).expect("open clip source");
                    // A unity clip with no overlap can fill its output slice
                    // directly. Keep fades, clip gain and crossfades on the
                    // summing path, including either side of an overlap.
                    if c.gain.is_none()
                        && c.fade_in == 0
                        && c.fade_out == 0
                        && c.cross_in == 0
                        && clips.get(i + 1).is_none_or(|next| next.cross_in == 0)
                    {
                        let dest = &mut stem[start - at..start - at + frames];
                        input.read_into(c.offset_for(start, start + frames), dest)?;
                        if c.reverse {
                            dest.reverse();
                        }
                        continue;
                    }
                    let mut pcm = input.read(c.offset_for(start, start + frames), frames)?;
                    if c.reverse {
                        pcm.reverse();
                    }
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
                            let value = frame[ch] * c.amplitude();
                            ensure!(value.is_finite(), "clip gain overflow");
                            pair[ch] += value * amp;
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
#[cfg(feature = "desktop")]
pub fn overview(
    path: &Path,
    asset: Asset,
    bins: usize,
    cancelled: impl Fn() -> bool,
) -> Result<(usize, Vec<f32>)> {
    let mut input = file_source(path, &asset.key(), asset.frames, false)?;
    let step = input.len().div_ceil(bins);
    let mut peaks = vec![0f32; input.len().div_ceil(step)];
    let mut buf = vec![[0.; 2]; BLOCK.min(input.len())];
    for at in (0..input.len()).step_by(BLOCK) {
        ensure!(!cancelled(), "waveform cancelled");
        let chunk = &mut buf[..BLOCK.min(input.len() - at)];
        input.read_into(at, chunk)?;
        // Reduce whole bin fragments. A bin can straddle a disk block boundary.
        let mut offset = 0;
        while offset < chunk.len() {
            let index = (at + offset) / step;
            let end = ((index + 1) * step - at).min(chunk.len());
            peaks[index] = chunk[offset..end]
                .iter()
                .fold(peaks[index], |peak, [l, r]| peak.max(l.abs()).max(r.abs()));
            offset = end;
        }
    }
    Ok((step, peaks))
}

struct Request {
    at: usize,
    n: usize,
    generation: usize,
    send: mpsc::Sender<Result<Vec<Frame>>>,
}
/// Keep CLAP ownership, activation, and teardown on one thread. The SDL
/// queue gets only rendered PCM. A newer seek cancels stale DSP warm-up.
pub struct Mixer {
    #[cfg(feature = "desktop")]
    pub taps: Vec<Arc<std::sync::atomic::AtomicU32>>,
    #[cfg(feature = "desktop")]
    pub faders: Vec<Arc<std::sync::atomic::AtomicU32>>,
    tx: Option<mpsc::SyncSender<Request>>,
    worker: Option<std::thread::JoinHandle<()>>,
    pub generation: Arc<AtomicUsize>,
    pub len: usize,
}
impl Drop for Mixer {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
        drop(self.tx.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
impl Mixer {
    pub fn open(path: &Path, m: &Mix, check: bool, plugins: &[&str]) -> Result<Self> {
        Self::monitored(path, m, check, plugins, &[])
    }
    pub(crate) fn monitored(
        path: &Path,
        m: &Mix,
        check: bool,
        plugins: &[&str],
        solo: &[usize],
    ) -> Result<Self> {
        ensure!(
            solo.iter().all(|&i| i < m.nodes.len()),
            "Invalid solo track"
        );
        ensure!(m.on_disk(), "expected a disk session");
        let (tx, rx) = mpsc::sync_channel::<Request>(1);
        let (init, ready) = mpsc::channel();
        let generation = Arc::new(AtomicUsize::new(0));
        let epoch = generation.clone();
        let path = path.to_owned();
        let mix = m.clone();
        let solo = solo.to_vec();
        let paths: Vec<_> = plugins.iter().map(|v| v.to_string()).collect();
        let worker = std::thread::Builder::new()
            .name("smidja-disk-dsp".into())
            .spawn(move || {
                let plugins: Vec<_> = paths.iter().map(String::as_str).collect();
                let (mut graph, owners) = match Graph::compile(&mix, &path, &plugins, check) {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = init.send(Err(e));
                        return;
                    }
                };
                graph.monitor(&mix, &solo);
                #[cfg(feature = "desktop")]
                let info = (graph.frames, graph.taps(), graph.faders());
                #[cfg(not(feature = "desktop"))]
                let info = graph.frames;
                let _ = init.send(Ok(info));
                let mut cursor = Some(0);
                while let Ok(Request {
                    at,
                    n,
                    generation,
                    send,
                }) = rx.recv()
                {
                    let cancelled = || epoch.load(Ordering::Relaxed) != generation;
                    let result = (|| {
                        if cursor != Some(at) {
                            graph
                                .seek_until(at, cancelled)
                                .map_err(anyhow::Error::msg)?;
                        }
                        let mut data = vec![[0.; 2]; n];
                        for (j, chunk) in data.chunks_mut(host::BLOCK).enumerate() {
                            ensure!(!cancelled(), "seek cancelled");
                            graph
                                .run(at + j * host::BLOCK, chunk)
                                .map_err(anyhow::Error::msg)?;
                        }
                        Ok(data)
                    })();
                    cursor = result.is_ok().then_some(at + n);
                    let _ = send.send(result);
                }
                graph.finish(owners);
            })?;
        #[cfg(feature = "desktop")]
        let (len, taps, faders) = ready.recv()??;
        #[cfg(not(feature = "desktop"))]
        let len = ready.recv()??;
        Ok(Self {
            #[cfg(feature = "desktop")]
            taps,
            #[cfg(feature = "desktop")]
            faders,
            tx: Some(tx),
            worker: Some(worker),
            generation,
            len,
        })
    }
    pub fn read(&mut self, at: usize, n: usize) -> Result<Vec<Frame>> {
        ensure!(at < self.len && n <= self.len - at, "outside disk session");
        let (send, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .unwrap()
            .send(Request {
                at,
                n,
                generation: self.generation.load(Ordering::Relaxed),
                send,
            })
            .map_err(|_| anyhow::anyhow!("disk DSP stopped"))?;
        rx.recv()?
    }
}
