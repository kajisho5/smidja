//! Long mono takes. No disk IO, resizes or waiting for space in the SDL callback.
//! A slow writer stops at the last contiguous packet instead of splicing time.
use super::*;
use crate::mix::{
    arrange::Clip,
    multitrack::{LIMIT, digest},
};
use anyhow::Context;
use sdl2::audio::{AudioCallback, AudioDevice};
use std::{io::BufWriter, time::Instant};
const PACKET: usize = 512;
type Packet = ([f32; PACKET], usize);
struct Input {
    send: SyncSender<Packet>,
    frames: usize,
    skip: usize,
    limit: usize,
    lost: bool,
}
impl AudioCallback for Input {
    type Channel = f32;
    fn callback(&mut self, data: &mut [f32]) {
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
    let mut wav = hound::WavWriter::new(
        BufWriter::new(file.try_clone()?),
        hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )?;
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
        m.nodes.last_mut().unwrap().arrangement.mute = muted;
    }
    Ok(selected)
}
pub(super) struct Mic {
    device: AudioDevice<Input>,
    writer: thread::JoinHandle<Result<(String, usize)>>,
    start: usize,
    span: usize,
    active: bool,
    refills: usize,
    progress: (usize, Instant),
    lost: bool,
}
impl Mic {
    pub fn begin(sdl: &sdl2::Sdl, path: &Path, tracks: usize, p: &mut Stream) -> Result<Self> {
        let start = p.cycle.map_or_else(|| p.pos(), |c| c.first);
        ensure!(tracks < 64 && start < LIMIT, "No space for recording");
        let span = p.cycle.map_or(LIMIT - start, Cycle::length);
        let limit = LIMIT.min(span * (64 - tracks));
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
                    frames: 0,
                    limit,
                    skip: 0,
                    lost: false,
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
        p.end = LIMIT;
        p.seek(start)?;
        device.lock().skip += p.cue.arm(start);
        p.playing = true;
        Ok(Self {
            device,
            writer,
            start,
            span,
            active: false,
            refills: p.refills,
            progress: (0, Instant::now()),
            lost: false,
        })
    }
    pub fn poll(&mut self, p: &Stream) -> bool {
        if !self.active && p.running {
            self.device.resume();
            self.active = true;
            self.progress.1 = Instant::now();
        }
        let input = self.device.lock();
        if input.frames != self.progress.0 || input.skip > 0 && p.lead_left() > 0 {
            self.progress = (input.frames, Instant::now());
        }
        self.lost = input.lost
            || p.refills != self.refills
            || (self.active && self.progress.1.elapsed() > Duration::from_secs(2));
        self.lost || input.frames == input.limit || (self.active && !p.playing)
    }
    pub fn status(&self) -> String {
        let n = self.progress.0;
        if self.active {
            format!(
                "REC   {}    Take {}    R / Space stop",
                clock(n),
                1 + n / self.span
            )
        } else {
            "Preparing input...".into()
        }
    }
    pub fn finish(mut self, p: &mut Stream, len: usize, m: &mut Mix) -> Result<(usize, bool)> {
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
        drop(self.device.close_and_get_callback());
        let (hash, frames) = self.writer.join().ok().context("Mic writer stopped")??;
        Ok((place(m, self.start, self.span, hash, frames)?, self.lost))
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
            skip: 3,
            frames: 0,
            limit: 5000,
            lost: false,
        };
        input.callback(&mut [1., 2.]);
        input.callback(&mut [3., 4., 5.]);
        input.callback(&mut [6.]);
        assert!(input.lost);
        assert_eq!(&rx.recv().unwrap().0[..2], &[4., 5.]);
        input.callback(&mut [7.]);
        assert_eq!(input.frames, 2);
        assert!(rx.try_recv().is_err());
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
