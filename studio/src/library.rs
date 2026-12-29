//! Local session discovery. No recursive walk, media decoding or native FX
//! loading while browsing. A rescue always gets its own session file.
use crate::{mix::Mix, record};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Session,
    Autosave,
    Previous,
    Microphone,
}
#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub path: PathBuf,
    pub kind: Kind,
    pub original: Option<PathBuf>,
    pub tracks: Option<usize>,
    pub modified_ms: u128,
}
fn kind(path: &Path) -> Option<Kind> {
    let name = path.file_name()?.to_str()?;
    if name.starts_with("Mic-partial-") && name.ends_with(".wav") {
        Some(Kind::Microphone)
    } else if !name.ends_with(".json") {
        None
    } else if name.starts_with("SMIDJA-Recovery-") {
        Some(if name.ends_with("-previous.json") {
            Kind::Previous
        } else {
            Kind::Autosave
        })
    } else {
        Some(Kind::Session)
    }
}
pub fn checkpoint_stem(source: &Path) -> Result<String> {
    let mut key = source
        .file_name()
        .context("missing mix name")?
        .as_encoded_bytes()
        .to_vec();
    key.push(0);
    key.extend(crate::project::read_file(source, 4 * 1024 * 1024)?);
    Ok(format!(
        "SMIDJA-Recovery-{}",
        &crate::project::hash(&key)[..24]
    ))
}

pub fn scan(root: &Path) -> Result<Vec<Entry>> {
    let mut candidates = vec![];
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let files = match fs::read_dir(&dir) {
            Ok(files) => files,
            Err(e) if dir == root => return Err(e.into()),
            Err(_) => continue,
        };
        for file in files.flatten() {
            let Ok(meta) = file.metadata() else { continue };
            if meta.is_dir()
                && dir == root
                && let Some(name) = file.file_name().to_str()
                && name
                    .strip_prefix("Session-")
                    .is_some_and(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            {
                dirs.push(file.path());
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let Some(kind) = kind(&file.path()) else {
                continue;
            };
            if kind != Kind::Microphone && meta.len() > 4 * 1024 * 1024 {
                continue;
            }
            let modified = meta.modified().unwrap_or(UNIX_EPOCH);
            candidates.push((modified, file.path(), kind));
        }
    }
    candidates.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut entries = vec![];
    for (time, path, kind) in candidates {
        let tracks = if kind == Kind::Microphone {
            None
        } else {
            let Ok(m) = Mix::read(&path) else { continue };
            if m.check(&path).is_err() {
                continue;
            }
            Some(m.nodes.len())
        };
        entries.push(Entry {
            path,
            kind,
            original: None,
            tracks,
            modified_ms: time
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis(),
        });
        if entries.len() == 256 {
            break;
        }
    }
    if entries
        .iter()
        .any(|e| matches!(e.kind, Kind::Autosave | Kind::Previous))
    {
        let mut sources = std::collections::HashMap::new();
        for entry in entries.iter().filter(|e| e.kind == Kind::Session) {
            if let Ok(stem) = checkpoint_stem(&entry.path) {
                for suffix in [".json", "-previous.json"] {
                    sources.insert(
                        entry.path.with_file_name(format!("{stem}{suffix}")),
                        entry.path.clone(),
                    );
                }
            }
        }
        for entry in &mut entries {
            entry.original = sources.remove(&entry.path);
        }
    }
    Ok(entries)
}

pub fn rescue(path: &Path) -> Result<PathBuf> {
    ensure!(path.symlink_metadata()?.is_file(), "Select a regular file");
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let out = (1..=9999)
        .map(|i| dir.join(format!("Recovered-{i:03}.json")))
        .find(|p| {
            p.symlink_metadata()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        })
        .context("No free recovery name")?;
    match kind(path) {
        Some(Kind::Microphone) => {
            let tmp = tempfile::tempdir_in(dir)?;
            let wav = tmp.path().join("Microphone.wav");
            record::meter::recover(path, &wav)?;
            let mut m = Mix::empty();
            m.enable_disk();
            m.add_disk(&out, &wav)?;
            m.publish_new(&out)?;
        }
        Some(Kind::Autosave | Kind::Previous | Kind::Session) => {
            let m = Mix::read(path)?;
            m.save_copy(path, &out, &m)?;
        }
        None => anyhow::bail!("Choose a session or Mic-partial WAV"),
    }
    Ok(out)
}
