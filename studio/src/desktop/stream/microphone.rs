//! Synchronous multichannel takes. No disk IO, resizes or waiting for space in the SDL callback.
//! A slow writer stops at the last contiguous packet instead of splicing time.
use super::*;
use crate::mix::{
    arrange::Clip,
    multitrack::{LIMIT, digest},
};
use crate::record::meter::Meter;
use anyhow::Context;
use partial::{PACKET, Packet};
use sdl2::audio::{AudioCallback, AudioDevice};
use std::time::Instant;
#[derive(Default)]
struct ChannelMeters {
    meters: [Meter; partial::MAX_INPUTS],
    peaks: [f32; partial::MAX_INPUTS],
}
struct Input {
    channels: usize,
    selected: Vec<usize>,
    inputs: ChannelMeters,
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
        let width = self.channels;
        if !data.len().is_multiple_of(width) {
            self.lost = true;
            return;
        }
        let outputs = self.selected.len();
        let packet = PACKET / outputs * width;
        if let Some(r) = &mut self.phones {
            // Monitor a mono fold-down, keeping the original channels for disk.
            for samples in data.chunks(packet) {
                let mut mono = [0.; PACKET];
                for (dst, frame) in mono.iter_mut().zip(samples.chunks_exact(width)) {
                    *dst = self.selected.iter().map(|&ch| frame[ch]).sum::<f32>() / outputs as f32;
                    if !dst.is_finite() {
                        *dst = 0.;
                    }
                }
                r.monitor(&mono[..samples.len() / width]);
            }
        }
        let frames = data.len() / width;
        let skip = self.skip.min(frames);
        self.skip -= skip;
        let count = (self.limit - self.frames).min(frames - skip);
        for samples in data[skip * width..(skip + count) * width].chunks(packet) {
            if self.lost {
                break;
            }
            let mut buf = [0.; PACKET];
            let n = samples.len() / width * outputs;
            for (frame, dest) in samples
                .chunks_exact(width)
                .zip(buf[..n].chunks_exact_mut(outputs))
            {
                for (&ch, v) in self.selected.iter().zip(dest) {
                    *v = frame[ch];
                }
            }
            if !buf[..n].iter().all(|v| v.is_finite()) || self.send.try_send((buf, n)).is_err() {
                self.lost = true;
                break;
            }
            for frame in buf[..n].chunks_exact(outputs) {
                let mut peak = 0f32;
                for (&ch, value) in self.selected.iter().zip(frame) {
                    let v = value.abs();
                    peak = peak.max(v);
                    self.inputs.meters[ch].observe(v);
                    self.inputs.peaks[ch] = self.inputs.peaks[ch].max(v);
                }
                self.meter.observe(peak);
                self.pending_peak = self.pending_peak.max(peak);
            }
            self.frames += samples.len() / width;
        }
    }
}
type Takes = Vec<(String, usize)>;
fn writer(
    path: &Path,
    rx: Receiver<Packet>,
    channels: usize,
) -> Result<thread::JoinHandle<Result<Takes>>> {
    partial::writers(path, rx, channels, |partials| {
        partials
            .into_iter()
            .map(|partial| {
                let temp = &partial.path;
                let n = partial.frames;
                let mut file = partial.file.try_clone()?;
                let sha256 = digest(&mut file)?;
                let asset = temp.with_file_name(format!("asset-{sha256}.wav"));
                drop(file);
                if let Err(e) = std::fs::hard_link(temp, &asset) {
                    ensure!(
                        e.kind() == std::io::ErrorKind::AlreadyExists
                            && asset.symlink_metadata()?.is_file()
                            && digest(&mut std::fs::File::open(asset)?)? == sha256,
                        "Mic asset not saved, check partial WAV"
                    );
                }
                partial.discard()?;
                Ok((sha256, n))
            })
            .collect()
    })
}
fn place(m: &mut Mix, start: usize, span: usize, sha256: String, frames: usize) -> Result<usize> {
    let count = frames.div_ceil(span);
    ensure!(
        count > 0 && count + m.nodes.len() <= crate::mix::MAX_NODES,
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
pub(super) type Levels = [Option<Level>; partial::MAX_INPUTS];

pub(super) fn draw_inputs(to: &mut Sheet, inputs: &Levels) {
    for (index, level) in inputs.iter().enumerate() {
        let Some(level) = level else { continue };
        let x = 141. + index as f32 * 51.;
        let color = if level.clipped || level.stalled {
            ALARM
        } else if level.quiet {
            SOFT
        } else {
            INK
        };
        let value = if level.stalled {
            "--".into()
        } else if level.clipped {
            "!".into()
        } else {
            level
                .db
                .filter(|v| *v >= -80)
                .map_or_else(|| "—".into(), |v| v.to_string())
        };
        to.text(
            &format!("R{}", index + 1),
            at(x, 29.),
            UNIT,
            color,
            Side::Left,
        );
        to.text(&value, at(x + 43., 29.), UNIT, color, Side::Right);
        to.line(at(x, 39.), at(x + 43., 39.), 4., HINT);
        let span = (level.db.unwrap_or(-60) + 60).clamp(0, 60) as f32 * 43. / 60.;
        if span > 0. {
            to.line(at(x, 39.), at(x + span, 39.), 4., color);
        }
    }
}

pub(super) struct Mic {
    device: AudioDevice<Input>,
    writer: thread::JoinHandle<Result<Takes>>,
    start: usize,
    span: usize,
    punch: bool,
    armed: Vec<usize>,
    active: bool,
    refills: usize,
    progress: (usize, Instant),
    pub level: Level,
    pub inputs: Levels,
    updated: Instant,
    lost: bool,
}
impl Mic {
    pub fn begin(
        sdl: &sdl2::Sdl,
        path: &Path,
        mix: &Mix,
        routes: &[(usize, usize)],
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
        let (armed, mut selected): (Vec<_>, Vec<_>) = routes.iter().copied().unzip();
        if selected.is_empty() {
            selected.push(0);
        }
        for (index, &ch) in selected.iter().enumerate() {
            ensure!(
                ch < partial::MAX_INPUTS && !selected[..index].contains(&ch),
                "Invalid input assignment"
            );
        }
        let channels = selected.iter().max().unwrap() + 1;
        let outputs = selected.len();
        let mut inputs = Levels::default();
        for &ch in &selected {
            inputs[ch] = Some(Level::default());
        }
        let mut capacity = if armed.is_empty() {
            crate::mix::MAX_NODES - mix.nodes.len()
        } else {
            usize::MAX
        };
        for (j, &i) in armed.iter().enumerate() {
            ensure!(!armed[..j].contains(&i), "Duplicate input target");
            capacity = capacity.min(
                mix.nodes
                    .get(i)
                    .context("Missing armed track")?
                    .take_capacity(path)?,
            );
        }
        ensure!(capacity > 0 && start < LIMIT, "No space for recording");
        let span = range.map_or(LIMIT - start, Cycle::length);
        let limit = if p.cycle.is_some() {
            LIMIT.min(span.saturating_mul(capacity))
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
                    channels: Some(channels as u8),
                    samples: Some(PACKET as u16),
                },
                move |_| Input {
                    channels,
                    selected,
                    inputs: Default::default(),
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
            device.spec().freq == RATE as i32 && device.spec().channels as usize == channels,
            "Need {channels} inputs at 48 kHz"
        );
        device.lock().skip = latency::offset(&audio, device.spec().samples)?;
        let writer = writer(path, rx, outputs)?;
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
            armed,
            inputs,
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
            for (ch, level) in self.inputs.iter_mut().enumerate() {
                if let Some(meter) = level {
                    let peak = std::mem::take(&mut input.inputs.peaks[ch]);
                    *meter = Level::new(peak, input.inputs.meters[ch], self.level.stalled);
                }
            }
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
        path: &Path,
    ) -> Result<(usize, bool, Meter, bool)> {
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
        let mut takes = self.writer.join().ok().context("Mic writer stopped")??;
        let frames = takes.first().context("Missing take")?.1;
        let mut applied = true;
        let row = if let Some(&row) = self.armed.first() {
            ensure!(
                takes.len() == self.armed.len() && takes.iter().all(|t| t.1 == frames),
                "Input lengths differ"
            );
            for (&i, (hash, _)) in self.armed.iter().zip(takes) {
                let asset = crate::mix::items::Asset::recorded(&hash, frames)?;
                applied &= m.nodes[i].record_lanes(path, self.start, self.span, asset)?;
            }
            m.check(path)?;
            row
        } else {
            let (hash, _) = takes.pop().unwrap();
            place(m, self.start, self.span, hash, frames)?
        };
        Ok((
            row,
            self.lost || (self.punch && frames != self.span),
            meter,
            applied,
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn split_device_channels_preserve_frame_alignment_and_punch_bounds() -> Result<()> {
        for channels in 1..=partial::MAX_INPUTS {
            let dir = tempfile::tempdir()?;
            let path = dir.path().join("mix.json");
            let (tx, rx) = mpsc::sync_channel(64);
            let handle = writer(&path, rx, channels)?;
            let mut input = Input {
                channels,
                selected: (0..channels).collect(),
                inputs: Default::default(),
                send: tx,
                phones: None,
                frames: 0,
                skip: 521,
                limit: 1157,
                lost: false,
                meter: Meter::default(),
                pending_peak: 0.,
            };
            let sample = |i: usize, c: usize| ((i * 8 + c) as f32) / 32768.;
            let mut signal: Vec<_> = (0..2048)
                .flat_map(|i| (0..channels).map(move |c| sample(i, c)))
                .collect();
            for packet in signal.chunks_mut(512 * channels) {
                input.callback(packet);
            }
            assert_eq!(input.frames, 1157);
            assert!(!input.lost);
            assert_eq!(input.meter.peak, sample(521 + 1156, channels - 1));
            drop(input);
            let assets = handle.join().unwrap()?;
            assert_eq!(assets.len(), channels);
            for (ch, (hash, n)) in assets.into_iter().enumerate() {
                assert_eq!(n, 1157);
                let file = path.with_file_name(format!("asset-{hash}.wav"));
                let pcm = Source::media(&file)?.read(0, n)?;
                for (i, pair) in pcm.iter().enumerate() {
                    assert_eq!(*pair, [sample(i + 521, ch); 2]);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn sparse_recording_uses_only_selected_channels_for_audio_and_meters() {
        let (send, rx) = mpsc::sync_channel(8);
        let mut input = Input {
            channels: 8,
            selected: vec![7, 1, 4],
            inputs: Default::default(),
            send,
            phones: None,
            frames: 0,
            skip: 1,
            limit: 399,
            lost: false,
            meter: Meter::default(),
            pending_peak: 0.,
        };
        let mut pcm = vec![1.; 8];
        for i in 0..512 {
            pcm.extend_from_slice(&[
                f32::NAN,
                -0.25,
                5.,
                2.,
                0.,
                0.,
                0.,
                if i == 382 { 1. } else { 0.125 },
            ]);
        }
        input.callback(&mut pcm);
        assert_eq!(input.frames, 399);
        assert!(!input.lost);
        assert_eq!(input.inputs.peaks, [0., 0.25, 0., 0., 0., 0., 0., 1.]);
        assert_eq!(input.inputs.meters[7].full_scale, 1);
        assert_eq!(input.inputs.meters[1].full_scale, 0);
        assert_eq!(input.inputs.meters[4].quiet, 399);
        assert_eq!(input.meter.full_scale, 1);
        let mut recorded = vec![];
        for (buf, n) in rx.try_iter() {
            recorded.extend_from_slice(&buf[..n]);
        }
        assert_eq!(recorded.len(), 399 * 3);
        for (i, frame) in recorded.as_chunks::<3>().0.iter().enumerate() {
            assert_eq!(*frame, [if i == 382 { 1. } else { 0.125 }, -0.25, 0.]);
        }
    }
    #[test]
    fn an_invalid_channel_stops_the_whole_packet() {
        let (send, rx) = mpsc::sync_channel(4);
        let mut input = Input {
            channels: 2,
            selected: (0..2).collect(),
            inputs: Default::default(),
            send,
            phones: None,
            frames: 0,
            skip: 0,
            limit: 900,
            lost: false,
            meter: Meter::default(),
            pending_peak: 0.,
        };
        let mut pcm = vec![0.125; 1024];
        pcm[777] = f32::NAN;
        input.callback(&mut pcm);
        assert!(input.lost);
        assert_eq!(input.frames, 256);
        assert_eq!(rx.try_recv().unwrap().1, 512);
        assert!(rx.try_recv().is_err());
    }
    #[test]
    fn failed_input_preserves_only_contiguous_data() {
        let (send, rx) = mpsc::sync_channel(1);
        let mut input = Input {
            channels: 1,
            selected: (0..1).collect(),
            inputs: Default::default(),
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
            channels: 1,
            selected: (0..1).collect(),
            inputs: Default::default(),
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
        let handle = writer(&path, rx, 1)?;
        for value in [0.125, 0.25, 0.5] {
            tx.send(([value; PACKET], PACKET)).unwrap();
        }
        drop(tx);
        let (hash, n) = handle.join().unwrap()?.pop().unwrap();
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
