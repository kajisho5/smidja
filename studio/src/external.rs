//! Native third-party code is loaded only in a short-lived worker, never from
//! a path embedded in a mix. The parent commits an ordinary frozen track.
mod lv2;
mod steinberg;
use crate::{
    host::{BLOCK, RATE},
    project,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::Path,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub format: String,
    pub name: String,
    pub id: String,
    pub binary_sha256: String,
    pub settings: BTreeMap<String, f64>,
    pub controls: Vec<serde_json::Value>,
    pub latency: usize,
    pub tail: usize,
}

impl Profile {
    fn new(
        format: &str,
        name: String,
        id: String,
        binary: &Path,
        settings: BTreeMap<String, f64>,
    ) -> Result<Self> {
        Ok(Self {
            format: format.into(),
            name,
            id,
            binary_sha256: crate::mix::multitrack::digest(&mut fs::File::open(binary)?)?,
            settings,
            controls: vec![],
            latency: 0,
            tail: 0,
        })
    }
}

// Keep the WAV boundary bounded even for long recordings. Drain the latency
// before committing and preserve finite, declared tails.
type Planes = [[f32; BLOCK]; 2];
fn process(
    input: &Path,
    output: &Path,
    profile: &Profile,
    mut run: impl FnMut(&mut Planes, &mut Planes, usize) -> Result<()>,
) -> Result<()> {
    let mut src = crate::disk::Source::media(input)?;
    let frames = src.len();
    ensure!(
        profile.latency <= RATE as usize
            && profile.tail <= crate::audio::MAX_TAIL
            && frames + profile.tail <= crate::mix::multitrack::LIMIT,
        "unsupported latency or tail"
    );
    let total = frames + profile.latency + profile.tail;
    let mut writer = hound::WavWriter::create(
        output,
        hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )?;
    for at in (0..total).step_by(BLOCK) {
        let n = BLOCK.min(total - at);
        let mut x = [[0.; BLOCK]; 2];
        let mut y = [[0.; BLOCK]; 2];
        if at < frames {
            for (i, f) in src.read(at, n.min(frames - at))?.into_iter().enumerate() {
                x[0][i] = f[0];
                x[1][i] = f[1];
            }
        }
        run(&mut x, &mut y, n)?;
        for j in profile.latency.saturating_sub(at)..n {
            for ch in &y {
                ensure!(ch[j].is_finite(), "non-finite plugin output");
                writer.write_sample(ch[j])?;
            }
        }
    }
    writer.finalize()?;
    Ok(())
}

pub fn worker(plugin: &Path, settings: &[&str]) -> Result<()> {
    ensure!(
        !Path::new("report.json").try_exists()? && !Path::new("output.wav").try_exists()?,
        "worker requires fresh directory"
    );
    let mut values = BTreeMap::new();
    for arg in settings {
        let (key, val) = arg.split_once('=').context("use KEY=VALUE")?;
        let val = val.parse::<f64>()?;
        ensure!(
            val.is_finite() && values.insert(key.to_string(), val).is_none(),
            "invalid or duplicate setting"
        );
    }
    let io = Path::new("input.wav")
        .is_file()
        .then_some((Path::new("input.wav"), Path::new("output.wav")));
    let p = match plugin.extension().and_then(|s| s.to_str()) {
        Some("vst3") => steinberg::host(plugin, values, io)?,
        Some("lv2") => lv2::host(plugin, values, io)?,
        _ => bail!("supply a trusted .lv2 or .vst3 bundle"),
    };
    fs::write("report.json", serde_json::to_vec(&p)?)?;
    Ok(())
}

// Every invocation owns its process group. On timeout include helper processes
// in the stop request, before reaping the group leader and releasing its PID.
fn supervise(command: &mut Command, dir: &Path, idle: Duration, total: Duration) -> Result<()> {
    use rustix::process::{Pid, Signal, kill_process_group};
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    let mut child = command
        .current_dir(dir)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    let output = dir.join("output.wav");
    let mut last = start;
    let mut bytes = 0;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if let Some(signal) = status.signal() {
                    bail!("plugin worker crashed (signal {signal}), session unchanged")
                }
                ensure!(
                    status.success(),
                    "plugin worker failed ({status}), session unchanged"
                );
                return Ok(());
            }
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.into());
            }
        }
        if let Ok(meta) = output.symlink_metadata()
            && meta.is_file()
            && meta.len() > bytes
        {
            bytes = meta.len();
            last = Instant::now();
        }
        if last.elapsed() > idle || start.elapsed() > total {
            let group = Pid::from_child(&child);
            if group == Pid::INIT || kill_process_group(group, Signal::KILL).is_err() {
                let _ = child.kill();
            }
            child.wait()?;
            bail!(
                "plugin timeout after {}s, session unchanged",
                start.elapsed().as_secs()
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn launch(bundle: &Path, dir: &Path, settings: &[&str]) -> Result<Profile> {
    let bundle = bundle.canonicalize()?;
    let format = bundle.extension().and_then(|s| s.to_str()).unwrap_or("");
    ensure!(
        bundle.is_dir() && matches!(format, "vst3" | "lv2") && settings.len() <= 256,
        "expected plugin bundle"
    );
    let input = dir.join("input.wav");
    let frames = if input.try_exists()? {
        hound::WavReader::open(&input)?.duration()
    } else {
        0
    };
    let mut command = Command::new(std::env::current_exe()?);
    command.arg("--external-worker").arg(&bundle).args(settings);
    supervise(
        &mut command,
        dir,
        Duration::from_secs(15),
        Duration::from_secs(30 + 3 * u64::from(frames / RATE)),
    )?;
    let report = dir.join("report.json");
    ensure!(
        report.symlink_metadata()?.is_file(),
        "missing plugin report"
    );
    let profile: Profile = serde_json::from_slice(&project::read_file(&report, 1024 * 1024)?)?;
    ensure!(
        profile.format == format
            && !profile.id.is_empty()
            && profile.binary_sha256.len() == 64
            && profile.binary_sha256.bytes().all(|c| c.is_ascii_hexdigit())
            && profile.settings.len() == settings.len()
            && settings.iter().all(|arg| {
                arg.split_once('=').is_some_and(|(k, v)| {
                    v.parse::<f64>()
                        .is_ok_and(|n| n.is_finite() && profile.settings.get(k) == Some(&n))
                })
            }),
        "unexpected plugin report"
    );
    if frames > 0 {
        let path = dir.join("output.wav");
        ensure!(path.symlink_metadata()?.is_file(), "missing plugin output");
        let wav = hound::WavReader::open(&path)?;
        ensure!(
            wav.spec() == crate::record::meter::mic_spec()
                && profile.latency <= RATE as usize
                && profile.tail <= crate::audio::MAX_TAIL
                && wav.duration() as usize == frames as usize + profile.tail,
            "unexpected plugin output"
        );
    }
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn child_failure_and_stall_do_not_affect_the_next_worker() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let run = |script: &str| {
            supervise(
                Command::new("sh").args(["-c", script]),
                dir.path(),
                Duration::from_millis(250),
                Duration::from_secs(3),
            )
        };
        assert!(
            run("kill -TERM $$")
                .unwrap_err()
                .to_string()
                .contains("signal")
        );
        assert!(run("sleep 8").unwrap_err().to_string().contains("timeout"));
        run("for i in 1 2 3 4; do printf x >>output.wav; sleep 0.1; done")?;
        assert_eq!(fs::read(dir.path().join("output.wav"))?, b"xxxx");
        Ok(())
    }
}
