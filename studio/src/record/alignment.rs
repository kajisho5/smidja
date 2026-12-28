//! Correct a measured capture delay. Both calibration signals need a common start.
use super::Capture;
use crate::{
    audio::{self, Frame},
    host::RATE,
    project, take,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    version: u32,
    rate: u32,
    source: String,
    reference_sha256: String,
    return_sha256: String,
    sent_frame: usize,
    received_frame: usize,
    delay_frames: usize,
}
impl Profile {
    fn validate(&self) -> Result<()> {
        ensure!(
            self.version == 1
                && self.rate == RATE
                && self.delay_frames <= RATE as usize
                && self.sent_frame < audio::MAX_FRAMES
                && self.received_frame < audio::MAX_FRAMES
                && self.received_frame.checked_sub(self.sent_frame) == Some(self.delay_frames),
            "unsupported or inconsistent calibration"
        );
        Ok(())
    }
}
pub fn pulse(path: &Path) -> Result<()> {
    let mut samples = vec![[0.; 2]; RATE as usize];
    samples[RATE as usize / 4] = [0.125; 2];
    project::publish(path, false, |f| audio::encode(f, &samples))
}

// Isolated impulses only. Ambiguous peaks and channels with different offsets
// are unsafe for a single project-wide adjustment.
fn impulse(signal: &[Frame]) -> Result<usize> {
    let mut peaks = [0; 2];
    for channel in 0..2 {
        let (index, peak) = signal
            .iter()
            .enumerate()
            .map(|(i, f)| (i, f[channel].abs()))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .context("empty input")?;
        ensure!((0.001..1.).contains(&peak), "missing or clipped impulse");
        ensure!(
            signal
                .iter()
                .enumerate()
                .all(|(i, f)| i == index || f[channel].abs() < peak * 0.75),
            "ambiguous calibration peak"
        );
        peaks[channel] = index;
    }
    ensure!(peaks[0] == peaks[1], "different channel delays");
    Ok(peaks[0])
}

fn recording(dir: &Path) -> Result<(Capture, String)> {
    let mut c: Capture =
        serde_json::from_slice(&project::read_file(&dir.join("receipt.json"), 256 * 1024)?)?;
    ensure!(
        c.rate == RATE
            && !c.source.is_empty()
            && c.input_stalls.is_empty()
            && c.end_reason == "complete"
            && c.requested_frames == c.recorded_frames,
        "need uninterrupted original recording"
    );
    let bytes = project::read_file(&dir.join("take.wav"), project::MAX_WAV)?;
    c.audio = audio::decode(&bytes)?;
    ensure!(
        c.audio.len() == c.recorded_frames,
        "unexpected recording length"
    );
    Ok((c, project::hash(&bytes)))
}

pub fn calibrate(reference: &Path, recorded: &Path, out: &Path) -> Result<()> {
    let bytes = project::read_file(reference, project::MAX_WAV)?;
    let sent_frame = impulse(&audio::decode(&bytes)?)?;
    let (returned, return_sha256) = recording(recorded)?;
    let received_frame = impulse(&returned.audio)?;
    let delay_frames = received_frame
        .checked_sub(sent_frame)
        .context("return precedes reference, check alignment")?;
    let profile = Profile {
        version: 1,
        rate: RATE,
        source: returned.source,
        reference_sha256: project::hash(&bytes),
        return_sha256,
        sent_frame,
        received_frame,
        delay_frames,
    };
    profile.validate()?;
    project::publish(out, false, |f| {
        Ok(serde_json::to_writer_pretty(f, &profile)?)
    })?;
    println!("{}", serde_json::to_string(&profile)?);
    Ok(())
}

pub fn align(dir: &Path, profile: &Path, out: &Path) -> Result<()> {
    let calibration: Profile = serde_json::from_slice(&project::read_file(profile, 16384)?)?;
    calibration.validate()?;
    let (raw, sha256) = recording(dir)?;
    ensure!(
        calibration.source == raw.source,
        "different recording source"
    );
    let offset = calibration.delay_frames;
    ensure!(offset < raw.audio.len(), "delay consumes entire take");
    let aligned = &raw.audio[offset..];
    let receipt = serde_json::json!({"operation":"align-recording","calibration":calibration,"input_sha256":sha256,
        "removed_leading_frames":offset,"frames":aligned.len(),"rate":RATE});
    take::publish(out, aligned, &receipt)?;
    println!("{receipt}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_ambiguous_clipped_and_split_peaks() {
        assert!(impulse(&[[0.25; 2], [0.25; 2]]).is_err());
        assert!(impulse(&[[1.; 2], [0.; 2]]).is_err());
        assert!(impulse(&[[0.1, 0.], [0., 0.1]]).is_err());
        assert_eq!(impulse(&[[0.; 2], [-0.4, 0.2]]).unwrap(), 1);
    }
}
