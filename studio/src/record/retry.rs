//! Explicit re-takes. Never conceal a broken input by splicing over a gap.
use super::*;
use crate::project;
use std::{
    fs,
    io::{BufRead, BufReader},
    thread,
};

#[derive(Default, Serialize)]
struct Health {
    samples: usize,
    peak_pipewire_errors: Option<u64>,
}
impl Health {
    fn observe(&mut self, line: &str, node: &str) {
        let mut fields = line.split_ascii_whitespace();
        if fields.next_back() != Some(node) {
            return;
        }
        if let Some(count) = fields.nth(8).and_then(|v| v.parse::<u64>().ok()) {
            self.samples += 1;
            self.peak_pipewire_errors = Some(self.peak_pipewire_errors.unwrap_or(0).max(count));
        }
    }
}
fn watch() -> Option<(std::process::Child, thread::JoinHandle<Health>)> {
    let mut child = Command::new("stdbuf")
        .args(["-oL", "pw-top"])
        .arg("-b")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let name = format!("smidja-record-{}", std::process::id());
    let handle = thread::spawn(move || {
        let mut health = Health::default();
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            health.observe(&line, &name);
        }
        health
    });
    Some((child, handle))
}
pub fn run(target: &str, dir: &Path, frames: usize, limit: usize) -> Result<()> {
    validate_target(target)?;
    ensure!(
        (1..=MAX_FRAMES).contains(&frames) && (1..=5).contains(&limit),
        "use 1..5 attempts of up to 15 minutes"
    );
    fs::create_dir(dir)?;
    for i in 1..=limit {
        let out = dir.join(format!("take-{i:02}"));
        let monitor = watch();
        let mut report = Attempt::default();
        let result = attempt(target, &out, frames, &mut report);
        let health = monitor
            .and_then(|(mut child, handle)| {
                let _ = child.kill();
                let _ = child.wait();
                handle.join().ok()
            })
            .unwrap_or_default();
        match health.peak_pipewire_errors {
            Some(0) => {}
            Some(n) => eprintln!("PipeWire ERR reached {n}. Check the take for dropouts."),
            None => eprintln!("No PipeWire error samples available."),
        }
        let receipt = out.join("receipt.json");
        let take = if receipt.exists() {
            Some(serde_json::from_slice::<Capture>(&project::read_file(
                &receipt,
                4 * 1024 * 1024,
            )?)?)
        } else {
            None
        };
        let levels = if take.is_some() {
            let meter = report.levels;
            if meter.full_scale > 0 {
                eprintln!("Input reached full scale on {} frames.", meter.full_scale);
            }
            if meter.peak < 0.0001 {
                eprintln!("No signal above -80 dBFS. Check input routing.");
            }
            Some(meter.stats())
        } else {
            None
        };
        let summary = serde_json::json!({
            "attempt": i,
            "complete": result.is_ok(),
            "monitor": health,
            "levels": levels,
            "input_stalls": take.as_ref().map(|t| &t.input_stalls),
            "frames": take.as_ref().map_or(0, |t| t.recorded_frames),
            "error": result.as_ref().err().map(ToString::to_string)
        });
        project::publish(&dir.join(format!("attempt-{i:02}.json")), false, |f| {
            Ok(serde_json::to_writer_pretty(f, &summary)?)
        })?;
        if result.is_ok() || i == limit {
            return result;
        }
        // Do not keep retrying disk errors, bad input or invalid setup.
        if !report.retry {
            return result;
        }
        thread::sleep(std::time::Duration::from_millis(400));
    }
    unreachable!()
}
#[test]
fn monitor_distinguishes_unknown_from_zero_and_filters_other_nodes() {
    let mut h = Health::default();
    h.observe("R 37 512 48000 1us 0us 0 0 5 F32LE + other", "mine");
    assert!(h.peak_pipewire_errors.is_none());
    for n in [0, 2, 1] {
        h.observe(
            &format!("R 37 512 48000 1us 0us 0 0 {n} F32LE + mine"),
            "mine",
        );
    }
    assert_eq!((h.samples, h.peak_pipewire_errors), (3, Some(2)));
}
