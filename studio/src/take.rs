//! Publish audio and its receipt as a unit, without overwriting an existing take.
use crate::{
    audio::{self, Frame},
    project,
};
use anyhow::{Context, Result, ensure};
use rustix::fs::{CWD, RenameFlags, renameat_with};
use serde::Serialize;
use std::{fs::File, path::Path};

pub fn publish(dir: &Path, signal: &[Frame], receipt: &impl Serialize) -> Result<()> {
    ensure!(
        !signal.is_empty() && signal.iter().flatten().all(|v| v.is_finite()),
        "empty or nonfinite take"
    );
    let parent = dir
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let tmp = tempfile::tempdir_in(parent)?;
    project::publish(&tmp.path().join("take.wav"), false, |f| {
        audio::encode(std::io::BufWriter::new(f), signal)
    })?;
    project::publish(&tmp.path().join("receipt.json"), false, |f| {
        Ok(serde_json::to_writer_pretty(f, receipt)?)
    })?;
    renameat_with(CWD, tmp.path(), CWD, dir, RenameFlags::NOREPLACE)
        .context("choose a new take folder")?;
    File::open(parent)?.sync_all()?;
    Ok(())
}
