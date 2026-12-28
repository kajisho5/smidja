//! One PipeWire connection, bounded in-memory queue, durable 10-second parts.
//! Each complete part can be opened even without a final summary.
use super::*;
use crate::{audio, project};
use sha2::{Digest, Sha256};
use std::{fs, io::BufWriter, sync::mpsc::sync_channel, thread};

const SEGMENT: usize = RATE as usize * 10;
const SECONDS: usize = 24 * 60 * 60;
#[derive(Serialize, serde::Deserialize)]
struct Segment {
    start: usize,
    pcm_sha256: String,
    take: Capture,
}
fn checksum(pcm: &[Frame]) -> String {
    let mut hash = Sha256::new();
    for v in pcm.iter().flatten() {
        hash.update(v.to_le_bytes());
    }
    format!("{:x}", hash.finalize())
}
fn name(start: usize) -> String {
    format!("part-{:06}", start / SEGMENT + 1)
}
pub fn record(target: &str, out: &Path, seconds: usize) -> Result<()> {
    validate_target(target)?;
    ensure!(
        (1..=SECONDS).contains(&seconds),
        "expected 1..86400 seconds"
    );
    fs::create_dir(out).context("choose a new recording folder")?;
    let frames = seconds * RATE as usize;
    // Long captures do not monitor input. Request extra headroom from PipeWire.
    let mut child = input_device(target, frames, 4096)?;
    let result = stream(
        target,
        out,
        frames,
        child.stdout.take().expect("piped stdout"),
    );
    let _ = child.kill();
    let _ = child.wait();
    result
}
fn stream(target: &str, out: &Path, frames: usize, mut input: impl Read + AsFd) -> Result<()> {
    let (tx, rx) = sync_channel::<(usize, Capture)>(2);
    thread::scope(|scope| -> Result<()> {
        let writer = scope.spawn(move || -> Result<()> {
            for (start, take) in rx {
                let part = out.join(name(start));
                let seg = Segment {
                    start,
                    pcm_sha256: checksum(&take.audio),
                    take,
                };
                take::publish(&part, &seg.take.audio, &seg)?;
            }
            Ok(())
        });
        let mut start = 0;
        let mut reason = String::from("complete");
        while start < frames {
            let mut take = Capture::new(target, (frames - start).min(SEGMENT));
            reason = take
                .receive(&mut input)
                .map(str::to_owned)
                .unwrap_or_else(|e| format!("input error: {e}"));
            let len = take.audio.len();
            if len == 0 {
                break;
            }
            take.recorded_frames = len;
            take.end_reason.clone_from(&reason);
            // Never silently drop a buffer if storage falls behind.
            match tx.try_send((start, take)) {
                Ok(()) => {}
                Err(std::sync::mpsc::TrySendError::Full((at, mut last))) => {
                    reason = "disk queue full".into();
                    last.end_reason.clone_from(&reason);
                    if tx.send((at, last)).is_ok() {
                        start += len;
                    }
                    break;
                }
                Err(_) => break,
            }
            start += len;
            if reason != "complete" {
                break;
            }
        }
        drop(tx);
        writer
            .join()
            .map_err(|_| anyhow::anyhow!("recording writer panicked"))??;
        let summary = serde_json::json!({"source":target,"rate":RATE,"segment_frames":SEGMENT,"recorded_frames":start,"requested_frames":frames,"end_reason":reason});
        project::publish(&out.join("recording.json"), false, |f| {
            Ok(serde_json::to_writer_pretty(f, &summary)?)
        })?;
        println!("{summary}");
        ensure!(
            start == frames && reason == "complete",
            "Recording ended early: {reason}; {start} frames saved"
        );
        Ok(())
    })
}
fn read_part(dir: &Path, at: usize) -> Result<(Capture, Vec<Frame>)> {
    let folder = dir.join(name(at));
    let receipt = folder.join("receipt.json");
    let file = folder.join("take.wav");
    ensure!(
        folder.symlink_metadata()?.is_dir()
            && receipt.symlink_metadata()?.is_file()
            && file.symlink_metadata()?.is_file(),
        "invalid take path"
    );
    let segment: Segment = serde_json::from_slice(&project::read_file(&receipt, 256 * 1024)?)?;
    let frames = audio::decode(&project::read_file(&file, (SEGMENT * 8 + 1024) as u64)?)?;
    ensure!(
        segment.start == at
            && segment.take.rate == RATE
            && frames.len() == segment.take.recorded_frames
            && checksum(&frames) == segment.pcm_sha256,
        "damaged recording part"
    );

    ensure!(frames.len() <= SEGMENT, "Oversize part");
    Ok((segment.take, frames))
}

#[derive(serde::Deserialize)]
struct Summary {
    source: String,
    rate: u32,
    recorded_frames: usize,
    requested_frames: usize,
    segment_frames: usize,
    end_reason: String,
}

fn summary(dir: &Path) -> Result<Summary> {
    let file = dir.join("recording.json");
    ensure!(file.symlink_metadata()?.is_file(), "invalid summary");
    let summary: Summary = serde_json::from_slice(&project::read_file(&file, 65536)?)?;
    ensure!(
        summary.rate == RATE
            && summary.segment_frames == SEGMENT
            && summary.recorded_frames <= summary.requested_frames
            && (1..=SECONDS * RATE as usize).contains(&summary.requested_frames),
        "invalid summary"
    );
    Ok(summary)
}

// Keep only the last verified segment. A random seek verifies the destination
// without scanning or decoding all preceding parts.
pub struct Reader {
    dir: std::path::PathBuf,
    info: Summary,
    cached: Option<(usize, Vec<Frame>)>,
}
impl Reader {
    pub fn open(dir: &Path) -> Result<Self> {
        let info = summary(dir)?;
        ensure!(info.recorded_frames > 0, "empty recording");
        Ok(Self {
            dir: dir.to_owned(),
            info,
            cached: None,
        })
    }
    pub fn len(&self) -> usize {
        self.info.recorded_frames
    }
    pub fn read(&mut self, start: usize, frames: usize) -> Result<Vec<Frame>> {
        ensure!(
            start < self.len() && frames <= self.len() - start,
            "invalid recording range"
        );
        let mut out = Vec::with_capacity(frames);
        while out.len() < frames {
            let at = start + out.len();
            let base = at / SEGMENT * SEGMENT;
            if self.cached.as_ref().is_none_or(|(b, _)| *b != base) {
                self.cached = None;
                let (take, pcm) =
                    read_part(&self.dir, base).with_context(|| format!("verify {}", name(base)))?;
                ensure!(
                    take.source == self.info.source
                        && pcm.len() == (self.len() - base).min(SEGMENT),
                    "inconsistent recording part"
                );
                self.cached = Some((base, pcm));
            }
            let samples = &self.cached.as_ref().unwrap().1[at - base..];
            out.extend_from_slice(&samples[..samples.len().min(frames - out.len())]);
        }
        Ok(out)
    }
}

#[derive(Default, Serialize)]
struct Pulses {
    count: usize,
    first_frame: Option<usize>,
    last_frame: Option<usize>,
    irregular_intervals: usize,
    min_interval: Option<usize>,
    max_interval: Option<usize>,
    #[serde(skip)]
    high: bool,
}
impl Pulses {
    fn push(&mut self, index: usize, high: bool, period: usize) -> bool {
        let rising = high && !self.high;
        if rising {
            self.count += 1;
            self.first_frame.get_or_insert(index);
            if let Some(prev) = self.last_frame {
                let gap = index - prev;
                self.irregular_intervals += usize::from(gap != period);
                self.min_interval = Some(self.min_interval.map_or(gap, |g| g.min(gap)));
                self.max_interval = Some(self.max_interval.map_or(gap, |g| g.max(gap)));
            }
            self.last_frame = Some(index);
        }
        self.high = high;
        rising
    }
}
#[derive(Clone, Copy)]
pub struct Probe {
    pub period: usize,
    pub threshold: f32,
    pub stereo: bool,
}
pub fn check(dir: &Path, probe: Option<Probe>) -> Result<()> {
    if let Some(Probe {
        period, threshold, ..
    }) = probe
    {
        ensure!(
            period > 0 && threshold.is_finite() && threshold > 0.,
            "invalid reference pulse settings"
        );
    }
    let summary = summary(dir)?;
    let mut pulses = Pulses::default();
    let mut left = Pulses::default();
    let mut right = Pulses::default();
    let mut unmatched = 0usize;
    let mut stalls = 0;
    for start in (0..summary.recorded_frames).step_by(SEGMENT) {
        let (take, frames) =
            read_part(dir, start).with_context(|| format!("verify {}", name(start)))?;
        ensure!(
            take.source == summary.source
                && frames.len() == (summary.recorded_frames - start).min(SEGMENT),
            "inconsistent recording part"
        );
        stalls += take.input_stalls.len();
        if let Some(Probe {
            period, threshold, ..
        }) = probe
        {
            for (i, frame) in frames.into_iter().enumerate() {
                let [l, r] = frame.map(|sample| sample.abs() >= threshold);
                pulses.push(start + i, l || r, period);
                let l_rise = left.push(start + i, l, period);
                let r_rise = right.push(start + i, r, period);
                unmatched += usize::from(l_rise != r_rise);
            }
        }
    }
    println!(
        "{}",
        serde_json::json!({
            "frames":summary.recorded_frames,"parts":summary.recorded_frames.div_ceil(SEGMENT),
            "end_reason":summary.end_reason,"input_stalls":stalls,
            "pulses":probe.map(|_|&pulses),
            "channels":probe.map(|_|serde_json::json!({"left":left,"right":right,"unmatched_rises":unmatched}))
        })
    );
    ensure!(
        summary.end_reason == "complete" && summary.recorded_frames == summary.requested_frames,
        "incomplete recording"
    );
    if let Some(probe) = probe {
        ensure!(
            !probe.stereo || unmatched == 0,
            "unsynchronized stereo pulses"
        );
        ensure!(
            pulses.count >= 2 && pulses.irregular_intervals == 0,
            "insufficient or irregular pulses"
        );
    }
    Ok(())
}
pub fn extract(dir: &Path, out: &Path, start: usize, end: usize) -> Result<()> {
    ensure!(
        end > start && end - start <= MAX_FRAMES && end <= SECONDS * RATE as usize,
        "select up to fifteen minutes"
    );
    ensure!(!out.try_exists()?, "choose a new WAV");
    let mut pcm = Vec::with_capacity(end - start);
    for idx in start / SEGMENT..=(end - 1) / SEGMENT {
        let at = idx * SEGMENT;
        let (_, frames) = read_part(dir, at)?;
        pcm.extend_from_slice(
            frames
                .get(start.saturating_sub(at)..(end - at).min(SEGMENT))
                .context("range extends past the last recorded frame")?,
        );
    }
    project::publish(out, false, |f| audio::encode(BufWriter::new(f), &pcm))
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, os::unix::net::UnixStream};
    #[test]
    fn cut_across_boundary_after_disconnect() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (mut tx, rx) = UnixStream::pair()?;
        let sender = thread::spawn(move || {
            tx.write_all(&vec![0; 8 * (SEGMENT - 1)]).unwrap();
            for v in [0.75f32, -0.75, 0.5, -0.5, 0.25, -0.25, 1.] {
                tx.write_all(&v.to_ne_bytes()).unwrap();
            }
        });
        assert!(stream("test", dir.path(), SEGMENT * 2, rx).is_err());
        sender.join().unwrap();
        let file = dir.path().join("cut.wav");
        extract(dir.path(), &file, SEGMENT - 1, SEGMENT + 2)?;
        assert_eq!(
            audio::decode(&fs::read(file)?)?,
            [[0.75, -0.75], [0.5, -0.5], [0.25, -0.25]]
        );
        assert!(check(dir.path(), None).is_err());
        let mut reader = Reader::open(dir.path())?;
        assert_eq!(
            reader.read(SEGMENT - 1, 3)?,
            [[0.75, -0.75], [0.5, -0.5], [0.25, -0.25]]
        );
        assert_eq!(reader.read(SEGMENT - 1, 1)?, [[0.75, -0.75]]);
        let bad = dir.path().join("bad.wav");
        assert!(extract(dir.path(), &bad, SEGMENT, SEGMENT + 3).is_err());
        let part = dir.path().join(name(SEGMENT)).join("take.wav");
        audio::encode(fs::File::create(part)?, &[[0.; 2]; 2])?;
        assert!(extract(dir.path(), &bad, SEGMENT, SEGMENT + 2).is_err());
        assert!(reader.read(SEGMENT, 1).is_err());
        assert!(!bad.exists());
        Ok(())
    }
    #[test]
    fn check_separates_transport_jitter_from_file_damage() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let (mut tx, rx) = UnixStream::pair()?;
        for i in 0..40 {
            let value = if matches!(i, 3 | 4 | 13 | 14 | 23 | 24 | 34 | 35) {
                0.25f32
            } else {
                0.
            };
            tx.write_all(&value.to_ne_bytes())?;
            tx.write_all(&0f32.to_ne_bytes())?;
        }
        drop(tx);
        stream("reference", dir.path(), 40, rx)?;
        check(dir.path(), None)?;
        assert!(
            check(
                dir.path(),
                Some(Probe {
                    period: 10,
                    threshold: 0.1,
                    stereo: false
                })
            )
            .is_err()
        );
        fs::remove_file(dir.path().join(name(0)).join("take.wav"))?;
        assert!(check(dir.path(), None).is_err());
        Ok(())
    }
    #[test]
    fn stereo_probe_detects_one_channel_joining_late() -> Result<()> {
        for delayed in [false, true] {
            let dir = tempfile::tempdir()?;
            let (mut tx, rx) = UnixStream::pair()?;
            for i in 0..30 {
                let l = if i % 10 == 2 { 0.25f32 } else { 0. };
                let r = if delayed && i < 10 { 0. } else { -l };
                tx.write_all(&l.to_ne_bytes())?;
                tx.write_all(&r.to_ne_bytes())?;
            }
            drop(tx);
            stream("reference", dir.path(), 30, rx)?;
            let probe = Probe {
                period: 10,
                threshold: 0.1,
                stereo: false,
            };
            check(dir.path(), Some(probe))?;
            assert_eq!(
                check(
                    dir.path(),
                    Some(Probe {
                        stereo: true,
                        ..probe
                    })
                )
                .is_err(),
                delayed
            );
        }
        Ok(())
    }
}
