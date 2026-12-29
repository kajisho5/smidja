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

pub fn launch(bundle: &Path, dir: &Path, settings: &[&str]) -> Result<Profile> {
    let bundle = bundle.canonicalize()?;
    ensure!(
        bundle.is_dir() && settings.len() <= 256,
        "expected plugin bundle"
    );
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--external-worker")
        .arg(bundle)
        .args(settings)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()?;
    let start = Instant::now();
    let frames = hound::WavReader::open(dir.join("input.wav")).map_or(0, |w| w.duration());
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(
                status.success(),
                "plugin worker failed ({status}), session unchanged"
            );
            break;
        }
        if start.elapsed() > Duration::from_secs(15 + u64::from(frames / RATE)) {
            let _ = child.kill();
            child.wait()?;
            bail!("plugin timeout");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(serde_json::from_slice(&project::read_file(
        &dir.join("report.json"),
        1024 * 1024,
    )?)?)
}
