//! Stable edit requests. Only the caller can select an installed implementation.
mod ffmpeg;
use crate::{
    audio::{self, Frame},
    host::RATE,
    project, take,
};
use anyhow::{Context, Result, ensure};
pub(crate) use ffmpeg::{loudness, stretch, track, video};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gain {
    pub start: usize,
    pub end: usize,
    pub amplitude: f32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    version: u32,
    input_sha256: String,
    rate: u32,
    gain: Gain,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    plan: Plan,
    engine: String,
    engine_version: String,
    output_pcm_sha256: String,
}

trait Engine: Sync {
    fn id(&self) -> &'static str;
    fn version(&self) -> Result<String>;
    // The adapter can only change samples in this slice. Data is stereo f32 at RATE.
    fn gain(&self, selected: &mut [Frame], amplitude: f32) -> Result<()>;
}

struct Native;
impl Engine for Native {
    fn id(&self) -> &'static str {
        "native"
    }
    fn version(&self) -> Result<String> {
        Ok(concat!("smidja-gain/1 ", env!("CARGO_PKG_VERSION")).into())
    }
    fn gain(&self, selected: &mut [Frame], amplitude: f32) -> Result<()> {
        for v in selected.iter_mut().flatten() {
            *v *= amplitude;
        }
        Ok(())
    }
}
static ENGINES: [&dyn Engine; 2] = [&Native, &ffmpeg::Ffmpeg];

pub fn list() -> Result<()> {
    let items:Vec<_>=ENGINES.iter().map(|e|{
        let version=e.version().ok();
        serde_json::json!({"id":e.id(),"available":version.is_some(),"version":version,"operations":["gain"],"rate":RATE,"channels":2})
    }).collect();
    println!("{}", serde_json::to_string_pretty(&items)?);
    Ok(())
}
fn pcm_hash(samples: &[Frame]) -> String {
    let mut hash = Sha256::new();
    for v in samples.iter().flatten() {
        hash.update(v.to_le_bytes());
    }
    format!("{:x}", hash.finalize())
}
pub fn edit(id: &str, input: &Path, out: &Path, gain: Gain) -> Result<()> {
    let bytes = project::read_file(input, project::MAX_WAV)?;
    let plan = Plan {
        version: 1,
        input_sha256: project::hash(&bytes),
        rate: RATE,
        gain,
    };
    render(id, &bytes, out, plan, None)
}
pub fn replay(id: &str, input: &Path, old: &Path, out: &Path) -> Result<()> {
    let receipt: Receipt =
        serde_json::from_slice(&project::read_file(&old.join("receipt.json"), 16384)?)?;
    let bytes = project::read_file(input, project::MAX_WAV)?;
    ensure!(
        project::hash(&bytes) == receipt.plan.input_sha256,
        "source changed"
    );
    let prior = audio::decode(&project::read_file(
        &old.join("take.wav"),
        project::MAX_WAV,
    )?)?;
    ensure!(
        pcm_hash(&prior) == receipt.output_pcm_sha256,
        "reference take changed"
    );
    render(id, &bytes, out, receipt.plan, Some(&prior))
}
fn render(
    id: &str,
    bytes: &[u8],
    out: &Path,
    plan: Plan,
    reference: Option<&[Frame]>,
) -> Result<()> {
    let engine = ENGINES
        .iter()
        .find(|e| e.id() == id)
        .context("unknown media engine")?;
    ensure!(
        plan.version == 1 && plan.rate == RATE,
        "unsupported edit plan"
    );
    let mut samples = audio::decode(bytes)?;
    let Gain {
        start,
        end,
        amplitude,
    } = plan.gain;
    ensure!(
        start < end && end <= samples.len() && (0.0..=4.0).contains(&amplitude),
        "invalid frame range or amplitude"
    );
    let engine_version = engine
        .version()
        .with_context(|| format!("unavailable media engine {id}"))?;
    engine.gain(&mut samples[start..end], amplitude)?;
    if let Some(prior) = reference {
        let diff = audio::differences(prior, &samples, 0..0)?;
        ensure!(
            diff.passed,
            "replacement changed PCM: {}",
            serde_json::to_string(&diff)?
        );
    }
    let receipt = Receipt {
        plan,
        engine: id.into(),
        engine_version,
        output_pcm_sha256: pcm_hash(&samples),
    };
    take::publish(out, &samples, &receipt)?;
    println!("{}", serde_json::to_string(&receipt)?);
    Ok(())
}

pub fn import(path: &Path) -> Result<Vec<Frame>> {
    let data = project::read_file(path, project::MAX_WAV)?;
    if let Ok(pcm) = audio::decode(&data) {
        return Ok(pcm);
    }
    ffmpeg::import(&data).context("need a supported WAV or FFmpeg for conversion")
}
