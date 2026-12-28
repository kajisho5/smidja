//! Short offline WAV fixtures. One frame always means both output channels.
use crate::host::RATE;
use anyhow::{Result, bail, ensure};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use std::io::{Cursor, Seek, Write};

pub type Frame = [f32; 2];
pub const MAX_TAIL: usize = RATE as usize * 20;
pub const MAX_FRAMES: usize = RATE as usize * 60 * 15;

pub fn decode(bytes: &[u8]) -> Result<Vec<Frame>> {
    let mut r = WavReader::new(Cursor::new(bytes))?;
    let spec = r.spec();
    ensure!(
        spec.sample_rate == RATE && matches!(spec.channels, 1 | 2),
        "expected 48 kHz mono/stereo WAV"
    );
    let length = r.duration() as usize;
    ensure!(
        (1..=MAX_FRAMES + MAX_TAIL).contains(&length),
        "invalid audio length"
    );
    read_frames(&mut r, length)
}

/// Decode exactly one bounded block. Positioning is the caller's responsibility.
pub fn read_frames(r: &mut WavReader<impl std::io::Read>, length: usize) -> Result<Vec<Frame>> {
    let spec = r.spec();
    let samples = length * spec.channels as usize;
    let mut frames = Vec::with_capacity(length);
    let mut push = |i: usize, x: f32| -> Result<()> {
        ensure!(x.is_finite(), "nonfinite WAV sample");
        if spec.channels == 1 || i % 2 == 0 {
            frames.push([x, x]);
        } else {
            frames.last_mut().unwrap()[1] = x;
        }
        Ok(())
    };
    match (spec.sample_format, spec.bits_per_sample) {
        (SampleFormat::Int, bits @ (16 | 24)) => {
            let scale = (1u32 << (bits - 1)) as f32;
            for (i, x) in r.samples::<i32>().take(samples).enumerate() {
                push(i, x? as f32 / scale)?;
            }
        }
        (SampleFormat::Float, 32) => {
            for (i, x) in r.samples::<f32>().take(samples).enumerate() {
                push(i, x?)?;
            }
        }
        _ => bail!("expected signed 16/24-bit or float32 WAV"),
    };
    ensure!(frames.len() == length, "truncated WAV");
    Ok(frames)
}

pub fn encode(out: impl Write + Seek, audio: &[Frame]) -> Result<()> {
    let mut writer = WavWriter::new(
        out,
        WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: 32,
            sample_format: SampleFormat::Float,
        },
    )?;
    for frame in audio {
        writer.write_sample(frame[0])?;
        writer.write_sample(frame[1])?;
    }
    writer.finalize()?;
    Ok(())
}

#[derive(serde::Serialize)]
pub struct Difference {
    pub frames: usize,
    pub different_frames: usize,
    pub first_difference: Option<usize>,
    pub first_outside: Option<usize>,
    pub peak_absolute_difference: f64,
    pub passed: bool,
}
pub fn differences(
    a: &[Frame],
    b: &[Frame],
    allowed: std::ops::Range<usize>,
) -> Result<Difference> {
    ensure!(
        a.len() == b.len(),
        "length mismatch: {} vs {}",
        a.len(),
        b.len()
    );
    ensure!(
        allowed.start <= allowed.end && allowed.end <= a.len(),
        "invalid range"
    );
    let mut first = None;
    let mut outside = None;
    let mut count = 0;
    let mut peak = 0.0f64;
    for (i, (a, b)) in a.iter().zip(b).enumerate() {
        if a.map(f32::to_bits) != b.map(f32::to_bits) {
            first.get_or_insert(i);
            count += 1;
            if !allowed.contains(&i) {
                outside.get_or_insert(i);
            }
            for ch in 0..2 {
                peak = peak.max((f64::from(a[ch]) - f64::from(b[ch])).abs());
            }
        }
    }
    Ok(Difference {
        frames: a.len(),
        different_frames: count,
        first_difference: first,
        first_outside: outside,
        peak_absolute_difference: peak,
        passed: outside.is_none(),
    })
}
