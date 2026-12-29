//! A locked, recoverable PCM prefix for both microphone capture paths.
//! The writer, never the audio callback, owns the file and refreshes its header.
use super::*;
use crate::record::meter::mic_spec;
use anyhow::{Context, bail, ensure};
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
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let (file, temp) = tempfile::Builder::new()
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
                if n % (RATE as usize) < count {
                    wav.flush()?;
                    file.sync_data()?;
                }
            }
            wav.finalize()?;
            if n == 0 {
                std::fs::remove_file(temp)?;
                bail!("No microphone samples")
            }
            file.sync_all()?;
            finish(Partial {
                file,
                path: temp,
                frames: n,
            })
        })?)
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
