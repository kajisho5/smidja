//! Explicit one-time loopback measurement for the SDL duplex path. Calibration
//! is never sent during a recording. Reject an inconsistent or silent return.
use super::*;
use crate::project;
use anyhow::{Context, ensure};
use sdl2::audio::{AudioCallback, AudioSpecDesired};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
const RATE_HZ: usize = RATE as usize;
const INTERVAL: usize = RATE_HZ / 2;
const FIRST: usize = INTERVAL / 2;
const SIZE: usize = INTERVAL * 4;
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct Devices {
    driver: String,
    input: Option<String>,
    output: Option<String>,
    rate: u32,
    block: u16,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    devices: Devices,
    delay: usize,
}
fn file() -> Result<PathBuf> {
    if let Some(p) = std::env::var_os("SMIDJA_LATENCY_PROFILE") {
        return Ok(p.into());
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|v| PathBuf::from(v).join(".config")))
        .context("set SMIDJA_LATENCY_PROFILE")?;
    Ok(config.join("smidja/sdl-latency.json"))
}
fn devices(a: &sdl2::AudioSubsystem, block: u16) -> Devices {
    Devices {
        driver: a.current_audio_driver().to_owned(),
        input: a.audio_capture_device_name(0).ok(),
        output: a.audio_playback_device_name(0).ok(),
        rate: RATE,
        block,
    }
}
pub fn offset(a: &sdl2::AudioSubsystem, block: u16) -> Result<usize> {
    let path = file()?;
    if !path.try_exists()? && std::env::var_os("SMIDJA_LATENCY_PROFILE").is_none() {
        return Ok(0);
    }
    let profile: Profile = serde_json::from_slice(&project::read_file(&path, 16384)?)?;
    ensure!(
        profile.devices == devices(a, block) && profile.delay < INTERVAL,
        "Recalibrate SDL devices"
    );
    Ok(profile.delay)
}
struct Send(usize);
impl AudioCallback for Send {
    type Channel = f32;
    fn callback(&mut self, out: &mut [f32]) {
        for frame in out.as_chunks_mut::<2>().0 {
            *frame = if self.0 >= FIRST
                && self.0 < FIRST + 3 * INTERVAL
                && (self.0 - FIRST).is_multiple_of(INTERVAL)
            {
                [0.125; 2]
            } else {
                [0.; 2]
            };
            self.0 += 1;
        }
    }
}
struct Receive(Vec<f32>);
impl AudioCallback for Receive {
    type Channel = f32;
    fn callback(&mut self, data: &mut [f32]) {
        self.0
            .extend_from_slice(&data[..data.len().min(SIZE - self.0.len())]);
    }
}
fn measure(samples: &[f32]) -> Result<usize> {
    ensure!(
        samples.len() == SIZE && samples.iter().all(|s| s.is_finite() && s.abs() < 1.),
        "invalid or clipped loopback"
    );
    let mut offsets = [0usize; 3];
    for (i, offset) in offsets.iter_mut().enumerate() {
        let at = FIRST + i * INTERVAL;
        let window = &samples[at..at + INTERVAL];
        let (k, peak) = window
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .unwrap();
        ensure!(
            peak.abs() >= 0.001
                && window
                    .iter()
                    .enumerate()
                    .all(|(j, s)| j.abs_diff(k) <= 16 || s.abs() < peak.abs() * 0.45),
            "missing or ambiguous loopback"
        );
        *offset = k;
    }
    offsets.sort();
    ensure!(offsets[2] - offsets[0] <= 8, "unstable loopback delay");
    Ok(offsets[1])
}
pub fn calibrate() -> Result<()> {
    let path = file()?;
    let sdl = sdl2::init().map_err(Error::msg)?;
    let audio = sdl.audio().map_err(Error::msg)?;
    let spec = |channels| AudioSpecDesired {
        channels: Some(channels),
        freq: Some(RATE as i32),
        samples: Some(512),
    };
    let mut input = audio
        .open_capture(None, &spec(1), |_| Receive(Vec::with_capacity(SIZE)))
        .map_err(Error::msg)?;
    let output = audio
        .open_playback(None, &spec(2), |_| Send(0))
        .map_err(Error::msg)?;
    let info = devices(&audio, input.spec().samples);
    ensure!(
        input.spec().samples == output.spec().samples,
        "mismatched block sizes"
    );
    let now = std::time::Instant::now();
    input.resume();
    output.resume();
    while input.lock().0.len() < SIZE {
        ensure!(now.elapsed() < Duration::from_secs(5), "capture timeout");
        std::thread::sleep(Duration::from_millis(8));
    }
    output.pause();
    let delay = measure(&input.close_and_get_callback().0)?;
    let profile = Profile {
        devices: info,
        delay,
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?
    }
    if path.try_exists()? {
        let _: Profile = serde_json::from_slice(&project::read_file(&path, 16384)?)?;
    }
    project::publish(&path, true, |f| {
        Ok(serde_json::to_writer_pretty(f, &profile)?)
    })?;
    println!(
        "{} frames / {:.2} ms / {}",
        delay,
        delay as f32 / 48.,
        path.display()
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_silence_echo_and_jitter() {
        let mut samples = vec![0.; SIZE];
        assert!(measure(&samples).is_err());
        for i in 0..3 {
            samples[FIRST + INTERVAL * i + 735] = 0.11
        }
        assert_eq!(measure(&samples).unwrap(), 735);
        samples[FIRST + 800] = 0.12;
        assert!(measure(&samples).is_err());
        samples[FIRST + 735] = 0.;
        assert!(measure(&samples).is_err());
    }
}
