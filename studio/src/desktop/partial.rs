//! A locked, recoverable PCM prefix for both microphone capture paths.
//! The writer, never the audio callback, owns the file and refreshes its header.
use super::*;
use crate::record::meter::mic_spec;
use anyhow::{Context, ensure};
use std::{fs::File, io::BufWriter, path::PathBuf, sync::mpsc::Receiver, thread};
pub const PACKET: usize = 512;
pub type Packet = ([f32; PACKET], usize);

pub struct Partial {
    pub file: File,
    pub path: PathBuf,
    pub frames: usize,
}
impl Partial {
    pub fn discard(self) -> Result<()> {
        use std::os::unix::fs::MetadataExt;
        let a = self.file.metadata()?;
        let b = self.path.symlink_metadata()?;
        ensure!(
            a.ino() == b.ino() && a.dev() == b.dev(),
            "Mic checkpoint was replaced"
        );
        std::fs::remove_file(self.path)?;
        Ok(())
    }
}
pub fn writer<T: Send + 'static>(
    path: &Path,
    rx: Receiver<Packet>,
    finish: impl FnOnce(Partial) -> Result<T> + Send + 'static,
) -> Result<thread::JoinHandle<Result<T>>> {
    writers(path, rx, vec![false], move |mut files| {
        finish(files.pop().unwrap())
    })
}

pub const MAX_INPUTS: usize = 8;

// One producer and one queue for the whole device. No separate channel
// can advance when another channel loses a packet.
pub fn writers<T: Send + 'static>(
    path: &Path,
    rx: Receiver<Packet>,
    stereo: Vec<bool>,
    finish: impl FnOnce(Vec<Partial>) -> Result<T> + Send + 'static,
) -> Result<thread::JoinHandle<Result<T>>> {
    let channels = stereo.len() + stereo.iter().filter(|&&pair| pair).count();
    ensure!(
        (1..=MAX_INPUTS).contains(&channels),
        "invalid capture width"
    );
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut tracks = Vec::with_capacity(stereo.len());
    for _ in &stereo {
        let tmp = tempfile::Builder::new()
            .prefix("Mic-partial-")
            .suffix(".wav")
            .tempfile_in(dir)?;
        tmp.as_file().try_lock().context("lock microphone file")?;
        let mut wav =
            hound::WavWriter::new(BufWriter::new(tmp.as_file().try_clone()?), mic_spec())?;
        wav.flush()?;
        tracks.push((tmp, wav));
    }
    thread::Builder::new()
        .name("smidja-take".into())
        .spawn(move || {
            let mut outputs = Vec::with_capacity(stereo.len());
            for (tmp, wav) in tracks {
                let (file, path) = tmp.keep()?;
                outputs.push((
                    Partial {
                        file,
                        path,
                        frames: 0,
                    },
                    wav,
                ));
            }
            let mut n = 0;
            for (packet, count) in rx {
                ensure!(
                    count <= PACKET && count.is_multiple_of(channels),
                    "incomplete capture frame"
                );
                let frames = count / channels;
                n += frames;
                let mut ch = 0;
                for (&pair, (part, wav)) in stereo.iter().zip(&mut outputs) {
                    for frame in packet[..count].chunks_exact(channels) {
                        wav.write_sample(frame[ch])?;
                        wav.write_sample(frame[ch + usize::from(pair)])?;
                    }
                    ch += 1 + usize::from(pair);
                    if n % (RATE as usize) < frames {
                        wav.flush()?;
                        part.file.sync_data()?;
                    }
                }
            }
            let mut files = Vec::with_capacity(stereo.len());
            for (mut part, wav) in outputs {
                wav.finalize()?;
                if n == 0 {
                    part.discard()?;
                    continue;
                }
                part.file.sync_all()?;
                part.frames = n;
                files.push(part);
            }
            ensure!(n > 0, "No microphone samples");
            finish(files)
        })
        .map_err(Into::into)
}

#[cfg(test)]
#[test]
fn live_checkpoint_is_locked_and_abandoned_audio_is_playable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (tx, rx) = std::sync::mpsc::sync_channel(2);
    let worker = writer(&dir.path().join("x.json"), rx, Ok)?;
    tx.send(([0.125; PACKET], PACKET))?;
    drop(tx);
    let part = worker.join().unwrap()?;
    assert!(crate::library::rescue(&part.path).is_err());
    let p = part.path.clone();
    drop(part);
    let recovered = crate::library::rescue(&p)?;
    let mix = Mix::read(&recovered)?;
    let wav = dir.path().join("audio.wav");
    mix.disk_export(&recovered, &wav, &[])?;
    let mut f = hound::WavReader::open(wav)?;
    assert_eq!(f.duration(), PACKET as u32);
    assert_eq!(f.samples::<f32>().next().unwrap()?, 0.125);
    Ok(())
}
