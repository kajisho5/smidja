//! No paths or filter strings from the project cross this boundary.
use super::{Engine, Frame, RATE};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fs::File,
    io::{BufReader, BufWriter, Read, Seek, Write},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

pub(super) struct Ffmpeg;

// File-backed streams avoid blocking on full pipes. No user filenames are passed to FFmpeg.
fn run(args: &[&str], input: Stdio, limit: u64) -> Result<File> {
    let mut output = tempfile::tempfile()?;
    let mut child = Command::new("ffmpeg")
        .args(args)
        .stdin(input)
        .stdout(output.try_clone()?)
        .stderr(Stdio::null())
        .spawn()
        .context("start ffmpeg")?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "ffmpeg exited with {status}");
            break;
        }
        if start.elapsed() > Duration::from_secs(30) || output.metadata()?.len() > limit {
            let _ = child.kill();
            child.wait()?;
            bail!("ffmpeg exceeded time or output limit");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    ensure!(
        output.metadata()?.len() <= limit,
        "unexpected ffmpeg output length"
    );
    output.rewind()?;
    Ok(output)
}
impl Engine for Ffmpeg {
    fn id(&self) -> &'static str {
        "ffmpeg"
    }
    fn version(&self) -> Result<String> {
        let mut version = String::new();
        run(&["-version"], Stdio::null(), 65536)?.read_to_string(&mut version)?;
        let line = version.lines().next().context("empty ffmpeg version")?;
        ensure!(
            line.starts_with("ffmpeg version ") && line.len() <= 1024,
            "unexpected ffmpeg version"
        );
        Ok(line.to_owned())
    }
    fn gain(&self, selected: &mut [Frame], amplitude: f32) -> Result<()> {
        let mut raw = tempfile::tempfile()?;
        {
            let mut buf = BufWriter::new(&mut raw);
            for v in selected.iter().flatten() {
                buf.write_all(&v.to_le_bytes())?;
            }
            buf.flush()?;
        }
        raw.rewind()?;
        let bytes = selected.len() as u64 * 8;
        let result = run(
            &[
                "-nostdin",
                "-v",
                "error",
                "-f",
                "f32le",
                "-ar",
                &RATE.to_string(),
                "-ac",
                "2",
                "-i",
                "pipe:0",
                "-af",
                &format!("volume={amplitude}:precision=float"),
                "-f",
                "f32le",
                "pipe:1",
            ],
            raw.into(),
            bytes,
        )?;
        ensure!(result.metadata()?.len() == bytes, "short ffmpeg output");
        let mut reader = BufReader::new(result);
        for v in selected.iter_mut().flatten() {
            let mut b = [0; 4];
            reader.read_exact(&mut b)?;
            *v = f32::from_le_bytes(b);
        }
        Ok(())
    }
}
