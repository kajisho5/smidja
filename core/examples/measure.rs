//! Fixed lab experiment only. Supply a trusted VOLUND binary and a local,
//! already forged examples/plain-gain checkout. Never load paths from a song.
use smidja_core::{Document, GuardFailure, guard};
use std::{env, fs, path::PathBuf, process::Command};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn run(command: &mut Command) -> Result<Vec<u8>> {
    let result = command.output()?;
    if !result.status.success() {
        return Err(format!(
            "{command:?}: {} {}",
            String::from_utf8_lossy(&result.stderr),
            String::from_utf8_lossy(&result.stdout)
        )
        .into());
    }
    Ok(result.stdout)
}

fn main() -> Result<()> {
    let [volund, plugin, out]: [PathBuf; 3] = env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "usage: measure VOLUND PLAIN_GAIN NEW_DIRECTORY")?;
    let volund = volund.canonicalize()?;
    let plugin = plugin.canonicalize()?;
    if !plugin.join("build/Plain Gain.clap").is_file() {
        return Err("forge Plain Gain first".into());
    }
    fs::create_dir(&out)?;
    let out = out.canonicalize()?;
    let input = out.join("sine.wav");
    run(Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=997:sample_rate=48000:duration=10",
            "-ac",
            "2",
            "-c:a",
            "pcm_s24le",
        ])
        .arg(&input))?;
    let file = out.join("gain.json");
    let doc: Document = serde_json::from_str(include_str!("gain.json"))?;
    fs::write(&file, serde_json::to_vec_pretty(&doc)?)?;
    let mut audio = Vec::new();
    for revision in 0..4 {
        let saved: Document = serde_json::from_slice(&fs::read(&file)?)?;
        let states = saved.replay().map_err(|e| format!("{e:?}"))?;
        let state = &states[revision];
        let gain = state.gain_mdb as f64 / 1000.0;
        assert_eq!(gain, [0., -6., 0., -6.][revision]);
        assert_eq!(state.clips, doc.initial.clips);
        let dest = out.join(format!("r{revision}"));
        let report = run(Command::new(&volund)
            .arg("listen")
            .arg("-C")
            .arg(&plugin)
            .arg("--input")
            .arg(&input)
            .arg("--out")
            .arg(&dest)
            .arg("--set")
            .arg(format!("gain={gain}"))
            .arg("--json"))?;
        fs::write(dest.join("listen.json"), &report)?;
        let m: serde_json::Value = serde_json::from_slice(&report)?;
        assert_eq!(m["ok"], true);
        assert_eq!(m["file"]["rate"], 48000);
        assert_eq!(m["file"]["channels"], 2);
        assert_eq!(m["file"]["format"], "32-bit float");
        assert_eq!(m["file"]["samples"], 484800);
        let pcm = run(Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(dest.join("sine.wav"))
            .args(["-f", "f32le", "-"]))?;
        assert_eq!(pcm.len(), 484800 * 8);
        println!(
            "r{revision} gain={gain} dB rms={} dBFS",
            m["level"]["rms_dbfs"]
        );
        audio.push(pcm);
    }
    let frames = audio
        .iter()
        .map(|p| p.as_chunks::<8>().0)
        .collect::<Vec<_>>();
    let count = frames[0]
        .iter()
        .zip(frames[1])
        .filter(|(a, b)| a != b)
        .count();
    assert!(count > 0);
    assert_eq!(guard(frames[0], frames[2], 0..0), Ok(()));
    assert_eq!(guard(frames[1], frames[3], 0..0), Ok(()));
    let mut fault = frames[0].to_vec();
    fault[134400][4] ^= 1;
    assert_eq!(
        guard(frames[0], &fault, 67200..134400),
        Err(GuardFailure::Changed(134400))
    );
    println!("r0 vs r1: {count} changed frames; r0=r2, r1=r3; injected bit detected at 134400");
    Ok(())
}
