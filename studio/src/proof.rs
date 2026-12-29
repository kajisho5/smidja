//! Compare independently rendered masters across machines. Hash canonical
//! sample bits, never RIFF chunk order, file paths or hardware identifiers.
use crate::{disk::Source, host::RATE, mix::Mix, project};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{io::Write, path::Path};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Proof {
    version: u8,
    system: String,
    project_sha256: String,
    rate: u32,
    frames: usize,
    pcm_sha256: String,
    seconds: Vec<String>,
}
pub fn run(src: &Path, report: &Path, reference: Option<&Path>, plugins: &[&str]) -> Result<()> {
    ensure!(!report.try_exists()?, "choose a new proof");
    let original = reference
        .map(|p| -> Result<Proof> {
            let r: Proof = serde_json::from_slice(&project::read_file(p, 1024 * 1024)?)?;
            ensure!(
                r.version == 1
                    && r.rate == RATE
                    && r.seconds.len() == r.frames.div_ceil(RATE as usize),
                "invalid proof"
            );
            Ok(r)
        })
        .transpose()?;
    let m = Mix::read(src)?;
    let parent = report
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let dir = tempfile::tempdir_in(parent)?;
    let path = dir.path().join("render.wav");
    m.export(src, &path, plugins)?;
    let mut input = Source::media(&path)?;
    let frames = input.len();
    let mut hash = Sha256::new();
    let mut seconds = vec![];
    for at in (0..frames).step_by(RATE as usize) {
        let pcm = input.read(at, (frames - at).min(RATE as usize))?;
        let bytes: Vec<_> = pcm
            .as_flattened()
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        hash.update(&bytes);
        seconds.push(project::hash(&bytes));
    }
    let proof = Proof {
        version: 1,
        system: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        project_sha256: project::hash(&m.document()?),
        rate: RATE,
        frames,
        pcm_sha256: format!("{:x}", hash.finalize()),
        seconds,
    };
    project::publish(report, false, |f| {
        Ok(f.write_all(&serde_json::to_vec_pretty(&proof)?)?)
    })?;
    if let Some(r) = original {
        let same_project = r.project_sha256 == proof.project_sha256;
        let first = (0..proof.seconds.len().max(r.seconds.len()))
            .find(|&i| proof.seconds.get(i) != r.seconds.get(i));
        let same_audio = r.frames == frames && r.pcm_sha256 == proof.pcm_sha256 && first.is_none();
        println!(
            "{}",
            serde_json::json!({"same_project":same_project,"same_audio":same_audio,"first_different_second":first})
        );
        ensure!(
            same_audio && same_project,
            "comparison failed, new report saved"
        );
    }
    Ok(())
}
