//! Long mono takes. No disk IO, resizes or waiting for space in the SDL callback.
//! A slow writer stops at the last contiguous packet instead of splicing time.
use super::*;
use crate::mix::{
    arrange::Clip,
    multitrack::{LIMIT, digest},
};
use crate::record::meter::{Meter, mic_spec};
use anyhow::Context;
use sdl2::audio::{AudioCallback, AudioDevice};
use std::{io::BufWriter, time::Instant};
const PACKET: usize = 512;
type Packet = ([f32; PACKET], usize);
struct Input {
    send: SyncSender<Packet>,
    phones: Option<headphones::Return>,
    frames: usize,
    skip: usize,
    limit: usize,
    lost: bool,
    meter: Meter,
    pending_peak: f32,
}
impl AudioCallback for Input {
    type Channel = f32;
    fn callback(&mut self, data: &mut [f32]) {
        if let Some(r) = &mut self.phones {
            r.monitor(data);
        }
        let skip = self.skip.min(data.len());
        self.skip -= skip;
        let count = (self.limit - self.frames).min(data.len() - skip);
        for samples in data[skip..skip + count].chunks(PACKET) {
            if self.lost {
                break;
            }
            let mut buf = [0.; PACKET];
            buf[..samples.len()].copy_from_slice(samples);
            if !samples.iter().all(|v| v.is_finite())
                || self.send.try_send((buf, samples.len())).is_err()
            {
                self.lost = true;
                break;
            }
            for s in samples {
                self.meter.observe(s.abs());
                self.pending_peak = self.pending_peak.max(s.abs());
            }
            self.frames += samples.len();
        }
    }
}
fn writer(
    path: &Path,
    rx: Receiver<Packet>,
) -> Result<thread::JoinHandle<Result<(String, usize)>>> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (mut file, temp) = tempfile::Builder::new()
        .prefix("Mic-partial-")
        .suffix(".wav")
        .tempfile_in(dir)?
        .keep()?;
    file.try_lock().context("lock microphone file")?;
    let mut wav = hound::WavWriter::new(BufWriter::new(file.try_clone()?), mic_spec())?;
    wav.flush()?;
    Ok(thread::Builder::new()
        .name("smidja-take".into())
        .spawn(move || {
            let mut n = 0;
            for (packet, count) in rx {
                for &s in &packet[..count] {
                    wav.write_sample(s)?;
                    wav.write_sample(s)?;
                }
                n += count;
                if n % SECOND < count {
                    wav.flush()?;
                }
            }
            wav.finalize()?;
            if n == 0 {
                std::fs::remove_file(temp)?;
                bail!("No microphone samples")
            }
            file.sync_all()?;
            let sha256 = digest(&mut file)?;
            let asset = temp.with_file_name(format!("asset-{sha256}.wav"));
            drop(file);
            if let Err(e) = std::fs::hard_link(&temp, &asset) {
                ensure!(
                    e.kind() == std::io::ErrorKind::AlreadyExists
                        && asset.symlink_metadata()?.is_file()
                        && digest(&mut std::fs::File::open(asset)?)? == sha256,
                    "Mic asset not saved, check partial WAV"
                );
            }
            std::fs::remove_file(temp)?;
            Ok((sha256, n))
        })?)
}
fn place(m: &mut Mix, start: usize, span: usize, sha256: String, frames: usize) -> Result<usize> {
    let count = frames.div_ceil(span);
    ensure!(
        count > 0 && count + m.nodes.len() <= 64,
        "No free take tracks"
    );
    // Keep the most recent complete pass audible. A trailing partial
    // remains selectable, even when the stop button was hit late.
    let selected = m.nodes.len() + (frames / span).saturating_sub(1);
    let group = if count > 1 {
        Some(getrandom::u64()? >> 11)
    } else {
        None
    };
    for offset in (0..frames).step_by(span) {
        let clip = Clip {
            start,
            offset,
            frames: span.min(frames - offset),
            ..Default::default()
        };
        m.append(
            "Mic",
            crate::mix::Source::Audio {
                sha256: sha256.clone(),
                frames,
            },
            Some(vec![clip]),
        )?;
        let muted = m.nodes.len() - 1 != selected;
        let arrangement = &mut m.nodes.last_mut().unwrap().arrangement;
        arrangement.mute = muted;
        arrangement.take_group = group;
    }
    Ok(selected)
}
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Level {
    pub db: Option<i32>,
    pub clipped: bool,
    pub quiet: bool,
    pub stalled: bool,
}
impl Level {
    fn new(peak: f32, meter: Meter, stalled: bool) -> Self {
        Self {
            db: (peak > 0.).then(|| (20. * peak.log10()).round() as i32),
            clipped: meter.full_scale > 0,
            quiet: meter.quiet >= SECOND,
            stalled,
        }
    }
    pub fn draw(self, to: &mut Sheet) {
        let label = if self.stalled {
            "No input"
        } else if self.clipped {
            "CLIP"
        } else if self.quiet {
            "Quiet"
        } else {
            "Mic"
        };
        let db = self
            .db
            .filter(|v| *v >= -80)
            .map_or_else(|| "---".into(), |v| v.to_string());
        let color = if self.stalled || self.clipped || self.quiet {
            ALARM
        } else {
            INK
        };
        to.text(label, at(558., 38.), UNIT, color, Side::Left);
        to.line(at(614., 33.), at(722., 33.), 6., HINT);
        let width = (self.db.unwrap_or(-60) + 60).clamp(0, 60) as f32 * 1.8;
        if width > 0. {
            to.line(at(614., 33.), at(614. + width, 33.), 6., color);
        }
        to.line(at(711., 26.), at(711., 40.), 1., FAINT);
        to.text(&format!("{db} dBFS"), at(799., 38.), UNIT, INK, Side::Right);
    }
}
pub(super) struct Mic {
    device: AudioDevice<Input>,
    writer: thread::JoinHandle<Result<(String, usize)>>,
    start: usize,
    span: usize,
    punch: bool,
    active: bool,
    refills: usize,
    progress: (usize, Instant),
    pub level: Level,
    updated: Instant,
    lost: bool,
}
impl Mic {
    pub fn begin(
        sdl: &sdl2::Sdl,
        path: &Path,
        tracks: usize,
        p: &mut Stream,
        punch: Option<Cycle>,
    ) -> Result<Self> {
        if let Some(c) = punch {
            ensure!(p.cycle.is_none(), "Turn off Loop before punch recording");
            ensure!(
                c.first < c.last && c.last <= p.end && c.length() >= 480,
                "Set In and Out first"
            );
        }
        let range = punch.or(p.cycle);
        let start = range.map_or_else(|| p.pos(), |c| c.first);
        let playback = if punch.is_some() {
            start.saturating_sub(SECOND)
        } else {
            start
        };
        ensure!(tracks < 64 && start < LIMIT, "No space for recording");
        let span = range.map_or(LIMIT - start, Cycle::length);
        let limit = if p.cycle.is_some() {
            LIMIT.min(span * (64 - tracks))
        } else {
            span
        };
        let (feed, phones) = headphones::Feed::open()?.unzip();
        let (send, rx) = mpsc::sync_channel(256);
        let audio = sdl.audio().map_err(Error::msg)?;
        let mut device = audio
            .open_capture(
                None,
                &AudioSpecDesired {
                    freq: Some(RATE as i32),
                    channels: Some(1),
                    samples: Some(PACKET as u16),
                },
                move |_| Input {
                    send,
                    phones,
                    frames: 0,
                    limit,
                    skip: 0,
                    lost: false,
                    meter: Meter::default(),
                    pending_peak: 0.,
                },
            )
            .map_err(Error::msg)?;
        ensure!(
            device.spec().freq == RATE as i32 && device.spec().channels == 1,
            "Need mono 48 kHz input"
        );
        device.lock().skip = latency::offset(&audio, device.spec().samples)?;
        let writer = writer(path, rx)?;
        p.activate();
        p.end = punch.map_or(LIMIT, |c| c.last);
        p.seek(playback)?;
        device.lock().skip += p.cue.arm(playback) + start - playback;
        p.phones = feed;
        p.playing = true;
        Ok(Self {
            device,
            writer,
            start,
            span,
            punch: punch.is_some(),
            active: false,
            refills: p.refills,
            progress: (0, Instant::now()),
            level: Level::default(),
            updated: Instant::now(),
            lost: false,
        })
    }
    pub fn poll(&mut self, p: &Stream) -> bool {
        if !self.active && p.running {
            self.device.resume();
            self.active = true;
            self.progress.1 = Instant::now();
        }
        let mut input = self.device.lock();
        if input.frames != self.progress.0
            || input.skip > 0 && (p.lead_left() > 0 || p.elapsed() < self.start)
        {
            self.progress = (input.frames, Instant::now());
        }
        if self.updated.elapsed() >= Duration::from_millis(100) {
            self.level = Level::new(
                std::mem::take(&mut input.pending_peak),
                input.meter,
                self.active && self.progress.1.elapsed() > Duration::from_millis(300),
            );
            self.updated = Instant::now();
        }
        self.lost = input.lost
            || p.refills != self.refills
            || (self.active && self.progress.1.elapsed() > Duration::from_secs(2));
        self.lost || input.frames == input.limit || (self.active && !p.playing)
    }
    pub fn status(&self) -> String {
        let n = self.progress.0;
        if self.punch && self.active {
            format!(
                "PUNCH {} / {}  R stop",
                &clock(n)[..10],
                &clock(self.span)[..10]
            )
        } else if self.active {
            format!(
                "REC {}   Take {}    R stop",
                &clock(n)[..10],
                1 + n / self.span
            )
        } else {
            "Preparing input...".into()
        }
    }
    pub fn finish(
        mut self,
        p: &mut Stream,
        len: usize,
        m: &mut Mix,
    ) -> Result<(usize, bool, Meter)> {
        if let Some(feed) = p.phones.take()
            && feed.failed.load(std::sync::atomic::Ordering::Relaxed)
        {
            eprintln!("Cue output overrun or disconnected. Check monitor only.");
        }
        p.queue.pause();
        let elapsed = p.elapsed().saturating_sub(self.start);
        p.playing = false;
        p.end = len;
        p.seek(self.start)?;
        let now = Instant::now();
        loop {
            let mut input = self.device.lock();
            input.limit = input.limit.min(elapsed.max(input.frames));
            if !self.active
                || self.lost
                || input.lost
                || input.frames >= input.limit
                || now.elapsed() > Duration::from_millis(750)
            {
                self.lost |= input.lost || input.frames < input.limit;
                input.limit = input.frames;
                break;
            }
            drop(input);
            thread::sleep(Duration::from_millis(2));
        }
        let meter = self.device.close_and_get_callback().meter;
        let (hash, frames) = self.writer.join().ok().context("Mic writer stopped")??;
        Ok((
            place(m, self.start, self.span, hash, frames)?,
            self.lost || (self.punch && frames != self.span),
            meter,
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_input_preserves_only_contiguous_data() {
        let (send, rx) = mpsc::sync_channel(1);
        let mut input = Input {
            send,
            phones: None,
            skip: 3,
            frames: 0,
            limit: 5000,
            meter: Meter::default(),
            pending_peak: 0.,
            lost: false,
        };
        input.callback(&mut [1., 2.]);
        input.callback(&mut [3., 4., 5.]);
        input.callback(&mut [6.]);
        assert!(input.lost);
        assert_eq!(&rx.recv().unwrap().0[..2], &[4., 5.]);
        input.callback(&mut [7.]);
        assert_eq!(input.frames, 2);
        assert_eq!(input.meter.full_scale, 2);
        assert_eq!(input.pending_peak, 5.);
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn meter_excludes_count_in_and_keeps_peak_warning() {
        let (send, _rx) = mpsc::sync_channel(2);
        let mut input = Input {
            send,
            phones: None,
            frames: 0,
            skip: 1,
            limit: 5,
            lost: false,
            meter: Meter::default(),
            pending_peak: 0.,
        };
        input.callback(&mut [1., -0.5]);
        let first = Level::new(input.pending_peak, input.meter, false);
        assert_eq!(first.db, Some(-6));
        assert!(!first.clipped);
        input.callback(&mut [-1., 0.]);
        let mut meter = input.meter;
        for _ in 0..SECOND {
            meter.observe(0.);
        }
        let late = Level::new(0., meter, false);
        assert!(late.clipped && late.quiet && late.db.is_none());
    }
    #[test]
    fn loop_recording_is_one_asset_with_unmuted_last_complete_pass() -> Result<()> {
        let d = tempfile::tempdir()?;
        let path = d.path().join("test.json");
        let (tx, rx) = mpsc::sync_channel(8);
        let handle = writer(&path, rx)?;
        for value in [0.125, 0.25, 0.5] {
            tx.send(([value; PACKET], PACKET)).unwrap();
        }
        drop(tx);
        let (hash, n) = handle.join().unwrap()?;
        let mut m = Mix::empty();
        m.enable_disk();
        let start = SECOND * 1000;
        assert_eq!(place(&mut m, start, 700, hash, n)?, 1);
        assert_eq!(m.nodes.len(), 3);
        assert_eq!(m.nodes[2].clips(&path)?[0].frames, 136);
        m.publish_new(&path)?;
        let mut src = Source::open(&path)?;
        let data = src.read(start - 1, 701)?;
        assert_eq!(data[0], [0.; 2]);
        assert_eq!(data[1], [0.25; 2]);
        assert_eq!(data[700], [0.5; 2]);
        assert_eq!(d.path().read_dir()?.count(), 2);
        Ok(())
    }
}
