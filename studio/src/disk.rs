//! Random access to ordinary WAV files and SMIDJA's segmented recordings.
//! The reader has no timeline-size allocation or in-memory playback limit.
use crate::{
    audio::{self, Frame, MAX_FRAMES},
    host::RATE,
    project,
    record::long,
};
use anyhow::{Result, ensure};
use hound::{SampleFormat, WavReader};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Read, Seek, SeekFrom},
    path::Path,
};

pub enum Source {
    // Imported assets use interleaved little-endian stereo f32. Read them
    // by the block instead of dispatching a decoder for each sample.
    Stereo {
        reader: BufReader<File>,
        start: u64,
        frames: usize,
        next: usize,
    },
    Wav {
        reader: WavReader<BufReader<File>>,
        next: usize,
    },
    Recording(long::Reader),
    Tracks(crate::mix::multitrack::Mixer),
}
impl Source {
    #[cfg(any(feature = "desktop", test))]
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with(path, &[])
    }
    pub fn open_with(path: &Path, plugins: &[&str]) -> Result<Self> {
        if path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("json"))
        {
            return Ok(Self::Tracks(crate::mix::multitrack::Mixer::open(
                path,
                &crate::mix::Mix::read(path)?,
                true,
                plugins,
            )?));
        }
        Self::media(path)
    }
    pub fn media(path: &Path) -> Result<Self> {
        if path.is_dir() {
            return Ok(Self::Recording(long::Reader::open(path)?));
        }
        ensure!(
            path.metadata()?.is_file(),
            "need WAV or recording directory"
        );
        let mut reader = WavReader::open(path)?;
        let s = reader.spec();
        ensure!(
            reader.duration() > 0
                && s.sample_rate == RATE
                && matches!(s.channels, 1 | 2)
                && matches!(
                    (s.sample_format, s.bits_per_sample),
                    (SampleFormat::Int, 16 | 24) | (SampleFormat::Float, 32)
                ),
            "Disk playback requires a 48 kHz mono/stereo WAV (16/24-bit PCM or float32)"
        );
        if s.channels == 2 && s.sample_format == SampleFormat::Float {
            // Let hound validate the storage width (including padded WAVs).
            // Use the position after that sample, never assume a header size.
            let frames = reader.duration() as usize;
            reader
                .samples::<f32>()
                .next()
                .ok_or_else(|| anyhow::anyhow!("empty WAV"))??;
            let mut reader = reader.into_inner();
            let start = reader.stream_position()? - 4;
            reader.seek_relative(-4)?;
            return Ok(Self::Stereo {
                reader,
                start,
                frames,
                next: 0,
            });
        }
        Ok(Self::Wav { reader, next: 0 })
    }
    pub fn len(&self) -> usize {
        match self {
            Self::Stereo { frames, .. } => *frames,
            Self::Wav { reader, .. } => reader.duration() as usize,
            Self::Recording(r) => r.len(),
            Self::Tracks(m) => m.len,
        }
    }
    pub fn read_into(&mut self, at: usize, out: &mut [Frame]) -> Result<()> {
        let n = out.len();
        ensure!(
            at < self.len() && (1..=MAX_FRAMES).contains(&n) && n <= self.len() - at,
            "invalid disk range"
        );
        let Self::Stereo {
            reader,
            start,
            next,
            ..
        } = self
        else {
            out.copy_from_slice(&self.read(at, n)?);
            return Ok(());
        };
        let sequential = at == *next;
        *next = usize::MAX; // Short reads and invalid samples must force a new seek.
        if !sequential {
            reader.seek(SeekFrom::Start(*start + at as u64 * 8))?;
        }
        let mut bytes = [0u8; 4096];
        for chunk in out.chunks_mut(512) {
            let data = &mut bytes[..chunk.len() * 8];
            reader.read_exact(data)?;
            for (pair, raw) in chunk.iter_mut().zip(data.as_chunks::<8>().0) {
                let [a, b] = raw.as_chunks::<4>().0 else {
                    unreachable!()
                };
                let l = f32::from_le_bytes(*a);
                let r = f32::from_le_bytes(*b);
                ensure!(l.is_finite() && r.is_finite(), "nonfinite WAV sample");
                *pair = [l, r];
            }
        }
        *next = at + n;
        Ok(())
    }
    pub fn read(&mut self, at: usize, n: usize) -> Result<Vec<Frame>> {
        ensure!(
            at < self.len() && (1..=MAX_FRAMES).contains(&n) && n <= self.len() - at,
            "invalid disk range"
        );
        match self {
            Self::Stereo { .. } => {
                let mut data = vec![[0.; 2]; n];
                self.read_into(at, &mut data)?;
                Ok(data)
            }
            Self::Wav { reader, next } => {
                if at != *next {
                    reader.seek(at.try_into()?)?;
                }
                *next = usize::MAX;
                let pcm = audio::read_frames(reader, n)?;
                *next = at + n;
                Ok(pcm)
            }
            Self::Recording(r) => r.read(at, n),
            Self::Tracks(m) => m.read(at, n),
        }
    }
}
pub fn extract(path: &Path, out: &Path, start: usize, end: usize, plugins: &[&str]) -> Result<()> {
    ensure!(
        end > start && end - start <= MAX_FRAMES,
        "select up to fifteen minutes"
    );
    let pcm = Source::open_with(path, plugins)?.read(start, end - start)?;
    project::publish(out, false, |f| audio::encode(BufWriter::new(f), &pcm))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hound::{WavSpec, WavWriter};
    use std::io::{Seek, SeekFrom, Write};
    #[test]
    fn read_after_five_minutes_without_a_full_buffer() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("long.wav");
        let rate = RATE;
        let len = rate * 3600;
        let mut f = File::create(&path)?;
        f.write_all(b"RIFF")?;
        f.write_all(&(36 + len * 4).to_le_bytes())?;
        f.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x02\0")?;
        f.write_all(&rate.to_le_bytes())?;
        f.write_all(&(rate * 4).to_le_bytes())?;
        f.write_all(b"\x04\0\x10\0data")?;
        f.write_all(&(len * 4).to_le_bytes())?;
        f.seek(SeekFrom::Start(44 + 4 * (len as u64 - 1)))?;
        f.write_all(&[0, 64, 0, 128])?;
        drop(f);
        let mut src = Source::open(&path)?;
        assert_eq!(src.len(), len as usize);
        assert_eq!(src.read(src.len() - 1, 1)?, [[0.5, -1.]]);
        assert_eq!(src.read(MAX_FRAMES - 2, 4)?, [[0.; 2]; 4]);
        assert!(src.read(src.len() - 1, 2).is_err());
        assert!(src.read(usize::MAX, 1).is_err());
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)?
            .set_len(48)?;
        assert!(src.read(src.len() - 1, 1).is_err());
        Ok(())
    }
    #[test]
    fn mono_24_bit_seeks_match_offline_and_reject_invalid_float() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p = dir.path().join("mono.wav");
        let mut writer = WavWriter::create(
            &p,
            WavSpec {
                channels: 1,
                sample_rate: RATE,
                bits_per_sample: 24,
                sample_format: SampleFormat::Int,
            },
        )?;
        for n in -8000..8000 {
            writer.write_sample(n * 1000i32)?
        }
        writer.finalize()?;
        let expected = audio::decode(&std::fs::read(&p)?)?;
        let mut src = Source::open(&p)?;
        for at in [45, 3800, 4300, 0, 15500] {
            assert_eq!(src.read(at, 500)?, expected[at..at + 500]);
        }
        let p = dir.path().join("bad.wav");
        audio::encode(File::create(&p)?, &[[0., f32::NAN]])?;
        assert!(Source::open(&p)?.read(0, 1).is_err());
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn stereo_blocks_seek_and_recover_from_nonfinite_samples() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let wav = dir.path().join("stereo.wav");
    let mut pcm: Vec<Frame> = (0..8193).map(|i| [i as f32 / 8192., -(i as f32)]).collect();
    pcm[4096][0] = f32::INFINITY;
    audio::encode(File::create(&wav)?, &pcm)?;
    let mut input = Source::media(&wav)?;
    assert_eq!(input.read(0, 513)?, pcm[..513]);
    assert_eq!(input.read(513, 1024)?, pcm[513..1537]);
    assert!(input.read(4095, 3).is_err());
    assert_eq!(input.read(4097, 4096)?, pcm[4097..]);
    assert!(input.read(4096, 1).is_err());
    assert_eq!(input.read(1, 4)?, pcm[1..5]);
    assert!(input.read_into(8193, &mut [[0.; 2]; 1]).is_err());
    assert!(input.read_into(0, &mut []).is_err());
    std::fs::OpenOptions::new()
        .write(true)
        .open(&wav)?
        .set_len(512)?;
    assert!(input.read(8000, 32).is_err());
    Ok(())
}
