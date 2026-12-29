//! Find exact copies of missing project WAVs. Never trust a filename or
//! overwrite a local asset when the bytes disagree with the project.
use super::{Mix, Source, multitrack::digest};
use anyhow::{Result, ensure};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::{self, Seek},
    path::Path,
};

impl Mix {
    pub fn relink(&self, path: &Path, search: Option<&Path>) -> Result<()> {
        self.check(path)?;
        let mut wanted = BTreeSet::new();
        for n in &self.nodes {
            if matches!(n.source, Source::Audio { .. }) {
                wanted.insert(n.asset()?.key());
                for c in n.arrangement.clips.iter().flatten() {
                    if let Some(src) = c.asset {
                        wanted.insert(src.key());
                    }
                }
            }
        }
        let asset = |key: &str| path.with_file_name(format!("asset-{key}.wav"));
        let mut missing = BTreeSet::new();
        for key in wanted {
            let p = asset(&key);
            match p.symlink_metadata() {
                Ok(meta) => ensure!(
                    meta.is_file() && digest(&mut File::open(p)?)? == key,
                    "asset conflict {key}"
                ),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    missing.insert(key);
                }
                Err(e) => return Err(e.into()),
            }
        }
        let mut restored = vec![];
        if let Some(dir) = search {
            let parent = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            for item in fs::read_dir(dir)? {
                if missing.is_empty() {
                    break;
                }
                let item = item?;
                if !item.file_type()?.is_file()
                    || !item
                        .path()
                        .extension()
                        .is_some_and(|s| s.eq_ignore_ascii_case("wav"))
                {
                    continue;
                }
                let mut file = File::open(item.path())?;
                let key = digest(&mut file)?;
                if !missing.contains(&key) {
                    continue;
                }
                file.rewind()?;
                let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
                io::copy(&mut file, &mut tmp)?;
                ensure!(
                    digest(tmp.as_file_mut())? == key,
                    "backup changed during copy"
                );
                tmp.as_file().sync_all()?;
                tmp.persist_noclobber(asset(&key))?;
                missing.remove(&key);
                restored.push(key);
            }
        }
        println!(
            "{}",
            serde_json::json!({"restored":restored,"missing":missing})
        );
        ensure!(missing.is_empty(), "missing project WAV files");
        Ok(())
    }
}
