//! Sample peaks only. A sample at full scale is a warning, not proof
//! that an analog input clipped. No allocation or log in the callback.
use super::*;
use crate::{audio, project};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Cursor},
};
#[derive(Default, Clone, Copy)]
pub struct Meter {
    pub peak: f32,
    pub full_scale: usize,
    pub quiet: usize,
    frames: usize,
    longest: usize,
    first: Option<usize>,
}
impl Meter {
    pub fn observe(&mut self, abs: f32) {
        self.peak = self.peak.max(abs);
        if abs >= 1.0 {
            self.first.get_or_insert(self.frames);
            self.full_scale += 1;
        }
        self.quiet = if abs < 0.0001 { self.quiet + 1 } else { 0 };
        self.longest = self.longest.max(self.quiet);
        self.frames += 1;
    }
    pub fn stats(&self) -> serde_json::Value {
        serde_json::json!({
            "frames": self.frames, "rate":RATE,
            "peak_dbfs": (self.peak>0.).then(||20.*self.peak.log10()),
            "full_scale_frames":self.full_scale, "first_full_scale":self.first,
            "longest_below_minus80_frames":self.longest,
        })
    }
}
pub fn inspect(path: &Path) -> Result<Meter> {
    ensure!(
        path.symlink_metadata()?.is_file(),
        "need a regular WAV file"
    );
    let mut reader = hound::WavReader::open(path)?;
    ensure!(
        reader.spec().sample_rate == RATE && matches!(reader.spec().channels, 1 | 2),
        "expected a 48 kHz mono/stereo WAV"
    );
    let mut left = reader.duration() as usize;
    let mut m = Meter::default();
    ensure!(left > 0, "empty recording");
    while left > 0 {
        let n = left.min(8192);
        for [a, b] in audio::read_frames(&mut reader, n)? {
            m.observe(a.abs().max(b.abs()))
        }
        left -= n;
    }
    Ok(m)
}

pub fn mic_spec() -> hound::WavSpec {
    hound::WavSpec {
        channels: 2,
        sample_rate: RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    }
}

/// The disk writer checkpoints the header once a second. A crash can
/// leave complete packets beyond that checkpoint, or a torn final frame.
/// Accept only the exact header layout and the writer's dual mono PCM.
pub fn recover(src: &Path, dest: &Path) -> Result<()> {
    ensure!(
        src.symlink_metadata()?.is_file(),
        "expected a regular microphone WAV"
    );
    let file = File::open(src)?;
    file.try_lock_shared().context("recording is still open")?;
    let size = file.metadata()?.len();
    let mut header = Cursor::new(Vec::new());
    hound::WavWriter::new(&mut header, mic_spec())?.finalize()?;
    let template = header.into_inner();
    let len = template.len();
    let mut reader = BufReader::new(file);
    let mut bytes = vec![0u8; len];
    reader.read_exact(&mut bytes)?;
    ensure!(
        bytes[..4] == template[..4] && bytes[8..len - 4] == template[8..len - 4],
        "not a SMIDJA disk microphone file"
    );
    let payload = size - len as u64;
    let frames = payload / 8;
    ensure!(
        (1..=crate::mix::multitrack::LIMIT as u64).contains(&frames),
        "expected 1 frame to 3 hours"
    );
    let mut meter = Meter::default();
    project::publish(dest, false, |out| {
        let mut writer = hound::WavWriter::new(BufWriter::new(out), mic_spec())?;
        for _ in 0..frames {
            let mut pair = [0; 8];
            reader.read_exact(&mut pair)?;
            let value = f32::from_le_bytes(pair[..4].try_into()?);
            ensure!(
                value.is_finite() && pair[..4] == pair[4..],
                "corrupt or non-mono input at frame {}",
                meter.frames
            );
            meter.observe(value.abs());
            writer.write_sample(value)?;
            writer.write_sample(value)?;
        }
        ensure!(
            reader.get_ref().metadata()?.len() == size,
            "source size changed"
        );
        writer.finalize()?;
        Ok(())
    })?;
    let mut report = meter.stats();
    report["discarded_tail_bytes"] = (payload % 8).into();
    println!("{report}");
    Ok(())
}
#[test]
fn peaks_count_both_polarities_and_consecutive_quiet_frames() {
    let mut m = Meter::default();
    for v in [0., 0., 0.5, 1., 0., 1.1] {
        m.observe(v);
    }
    assert_eq!(m.first, Some(3));
    assert_eq!(m.full_scale, 2);
    assert_eq!(m.longest, 2);
    assert_eq!(m.quiet, 0);
    assert!(Meter::default().stats()["peak_dbfs"].is_null());
}
