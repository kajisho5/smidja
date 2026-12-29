//! Bounded capture via the PipeWire CLI. Never monitor the input automatically.
pub mod alignment;
pub mod long;
pub mod meter;
pub mod retry;
use crate::{
    audio::{Frame, MAX_FRAMES},
    host::{BLOCK, RATE},
    take,
};
use anyhow::{Context, Result, ensure};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use serde::Serialize;
use std::{
    io::Read,
    os::fd::AsFd,
    path::Path,
    process::{Command, Stdio},
    time::Instant,
};

#[derive(Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Gap {
    before_frame: usize,
    wait_ms: u128,
}
#[derive(Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Capture {
    source: String,
    rate: u32,
    requested_frames: usize,
    recorded_frames: usize,
    end_reason: String,
    input_stalls: Vec<Gap>,
    #[serde(skip)]
    audio: Vec<Frame>,
    #[serde(skip)]
    levels: meter::Meter,
}

impl Capture {
    fn new(source: &str, frames: usize) -> Self {
        Self {
            source: source.into(),
            rate: RATE,
            requested_frames: frames,
            recorded_frames: 0,
            end_reason: String::new(),
            input_stalls: vec![],
            audio: Vec::with_capacity(frames),
            levels: meter::Meter::default(),
        }
    }

    fn receive(&mut self, mut input: impl Read + AsFd) -> Result<&'static str> {
        let mut bytes = [0u8; BLOCK * 8];
        let mut rem = 0;
        let mut last = Instant::now();
        while self.audio.len() < self.requested_frames {
            let first = self.audio.is_empty();
            let timeout = Timespec {
                tv_sec: if first { 5 } else { 2 },
                tv_nsec: 0,
            };
            if poll(&mut [PollFd::new(&input, PollFlags::IN)], Some(&timeout))? == 0 {
                return Ok("timeout");
            }
            // The same continuous stream may feed the next segment.
            let want = bytes
                .len()
                .min((self.requested_frames - self.audio.len()) * 8);
            let n = input.read(&mut bytes[rem..want])?;
            if n == 0 {
                return Ok("disconnected");
            }
            let wait_ms = last.elapsed().as_millis();
            last = Instant::now();
            // This is a gap in delivery, not a measurement of device xruns.
            if !first && wait_ms >= 100 {
                self.input_stalls.push(Gap {
                    before_frame: self.audio.len(),
                    wait_ms,
                });
            }
            let used = rem + n;
            let (pairs, rest) = bytes[..used].as_chunks::<8>();
            for pair in pairs.iter().take(self.requested_frames - self.audio.len()) {
                let (l, r) = pair.split_at(4);
                let frame = [
                    f32::from_ne_bytes(l.try_into()?),
                    f32::from_ne_bytes(r.try_into()?),
                ];
                if frame.iter().any(|x| !x.is_finite()) {
                    return Ok("invalid sample");
                }
                self.levels.observe(frame[0].abs().max(frame[1].abs()));
                self.audio.push(frame);
            }
            rem = rest.len();
            bytes.copy_within(used - rem..used, 0);
        }
        Ok("complete")
    }

    fn finish(mut self, out: &Path, reason: String) -> Result<()> {
        self.recorded_frames = self.audio.len();
        self.end_reason = reason;
        ensure!(
            self.recorded_frames > 0,
            "no complete audio frames: {}",
            self.end_reason
        );
        take::publish(out, &self.audio, &self)?;
        println!("{}", serde_json::to_string(&self)?);
        ensure!(
            self.end_reason == "complete",
            "recording interrupted, partial take saved"
        );
        Ok(())
    }
}

fn validate_target(target: &str) -> Result<()> {
    ensure!(
        !target.is_empty()
            && target.len() <= 256
            && !target.starts_with('-')
            && !target.chars().any(char::is_control),
        "specify a PipeWire node name or serial"
    );
    Ok(())
}
fn input_device(target: &str, frames: usize, latency: usize) -> Result<std::process::Child> {
    let name = format!("smidja-record-{}", std::process::id());
    let props = format!(
        "{{ node.name = {name} node.dont-fallback = true node.dont-reconnect = true adapter.auto-port-config = {{ mode = dsp monitor = false position = preserve }} }}"
    );
    let child = Command::new("pw-record")
        .args([
            "--raw",
            "--target",
            target,
            "--format",
            "f32",
            "--rate",
            &RATE.to_string(),
            "--channels",
            "2",
            "--channel-map",
            "stereo",
            "--latency",
            &latency.to_string(),
            "-P",
            &props,
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .context("start PipeWire pw-record")?;
    eprintln!("REC {name} • {frames} frames • {target}");
    Ok(child)
}

pub fn record(target: &str, out: &Path, frames: usize) -> Result<()> {
    attempt(target, out, frames, &mut Attempt::default())
}
#[derive(Default)]
struct Attempt {
    retry: bool,
    levels: meter::Meter,
}
fn attempt(target: &str, out: &Path, frames: usize, report: &mut Attempt) -> Result<()> {
    ensure!(
        (1..=MAX_FRAMES).contains(&frames),
        "recording must be between one frame and fifteen minutes"
    );
    validate_target(target)?;
    ensure!(!out.try_exists()?, "choose a new take folder");
    let dir = out
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // Verify we can stage a take here before opening the input.
    let _probe = tempfile::tempdir_in(dir)?;
    let mut capture = Capture::new(target, frames);
    let mut child = input_device(target, frames, BLOCK)?;
    let result = capture.receive(child.stdout.take().expect("piped stdout"));
    let _ = child.kill();
    let _ = child.wait();
    let reason = result
        .map(str::to_owned)
        .unwrap_or_else(|e| format!("read error: {e}"));
    let lost = matches!(reason.as_str(), "timeout" | "disconnected");
    let empty = capture.audio.is_empty();
    report.levels = capture.levels;
    let result = capture.finish(out, reason);
    report.retry = lost && (empty || out.join("receipt.json").is_file());
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, os::unix::net::UnixStream};
    fn capture(values: &[f32], frames: usize) -> (Capture, String) {
        let (mut tx, rx) = UnixStream::pair().unwrap();
        for v in values {
            tx.write_all(&v.to_ne_bytes()).unwrap();
        }
        drop(tx);
        let mut recording = Capture::new("test", frames);
        let result = recording.receive(rx).unwrap().to_string();
        (recording, result)
    }
    #[test]
    fn disconnect_keeps_only_full_frames_and_reports_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("partial");
        let (recording, reason) = capture(&[0.5, -0.5, 0.2], 10);
        assert_eq!(recording.audio, [[0.5, -0.5]]);
        assert!(recording.finish(&out, reason).is_err());
        let receipt: serde_json::Value =
            serde_json::from_slice(&std::fs::read(out.join("receipt.json")).unwrap()).unwrap();
        assert_eq!(receipt["end_reason"], "disconnected");
        assert_eq!(receipt["recorded_frames"], 1);
        assert_eq!(
            hound::WavReader::open(out.join("take.wav"))
                .unwrap()
                .duration(),
            1
        );
    }
    #[test]
    fn exact_end_and_invalid_samples() {
        let (recording, reason) = capture(&[0.1, 0.3, 0.2, 0.5], 1);
        assert_eq!(reason, "complete");
        assert_eq!(recording.audio, [[0.1, 0.3]]);
        let (recording, reason) = capture(&[f32::NAN, 0.], 1);
        assert_eq!(reason, "invalid sample");
        assert!(recording.audio.is_empty());
    }
}
