//! Crash checkpoints are regular, self-contained mix descriptions beside the
//! original project. Never publish over the opened file or a changed backup.
use super::*;
use crate::project;
use anyhow::ensure;
use std::{
    fs::{self, File},
    io::Write,
    path::PathBuf,
    time::Instant,
};

const LIMIT: u64 = 4 * 1024 * 1024;
pub struct Recovery {
    _guard: File,
    file: PathBuf,
    last: Option<Vec<u8>>,
    next: Instant,
}
impl Recovery {
    pub fn open(source: &Path) -> Result<Self> {
        let guard = File::open(source)?;
        guard.try_lock()?;
        let mut key = source.file_name().unwrap().as_encoded_bytes().to_vec();
        key.push(0);
        key.extend(project::read_file(source, LIMIT)?);
        let digest = project::hash(&key);
        let file = source.with_file_name(format!("SMIDJA-Recovery-{}.json", &digest[..24]));
        let last = if file.try_exists()? {
            ensure!(file.symlink_metadata()?.is_file(), "Not a recovery file");
            Some(project::read_file(&file, LIMIT)?)
        } else {
            None
        };
        Ok(Self {
            _guard: guard,
            file,
            last,
            next: Instant::now(),
        })
    }
    pub fn load(&self) -> Result<Option<Mix>> {
        if let Some(data) = &self.last {
            let m: Mix = serde_json::from_slice(data)?;
            m.grid.validate()?;
            Ok(Some(m))
        } else {
            Ok(None)
        }
    }
    fn verify(&self) -> Result<()> {
        if let Some(prior) = &self.last {
            ensure!(
                self.file.symlink_metadata()?.is_file()
                    && project::read_file(&self.file, LIMIT)? == *prior,
                "Recovery file changed"
            );
        }
        Ok(())
    }
    pub fn clear(&mut self) -> Result<()> {
        if self.last.is_some() {
            self.verify()?;
            fs::remove_file(&self.file)?;
            self.last = None;
        }
        Ok(())
    }
    pub fn due(&mut self) -> bool {
        let now = Instant::now();
        if now < self.next {
            return false;
        }
        self.next = now + Duration::from_secs(2);
        true
    }
    pub fn write(&mut self, copy: &Mix) -> Result<()> {
        let data = serde_json::to_vec_pretty(copy)?;
        ensure!(data.len() as u64 <= LIMIT, "Recovery mix too large");
        self.verify()?;
        if self.last.as_ref() == Some(&data) {
            return Ok(());
        }
        project::publish(&self.file, self.last.is_some(), |f| Ok(f.write_all(&data)?))?;
        self.last = Some(data);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn checkpoint_survives_restart_and_rejects_conflicts() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("raw.json");
        let mut base = Mix::empty();
        base.midi_track("Keyboard")?;
        base.publish_new(&path)?;
        let original = fs::read(&path)?;
        let mut rec = Recovery::open(&path)?;
        assert!(rec.load()?.is_none() && rec.due() && !rec.due());
        assert!(Recovery::open(&path).is_err());
        base.nodes[0].level = 0.3;
        rec.write(&base)?;
        base.edit_midi("Keyboard", &["add", "120", "960", "69", "100"])?;
        rec.write(&base)?;
        drop(rec);
        let mut rec = Recovery::open(&path)?;
        let restored = rec.load()?.unwrap();
        assert_eq!(
            restored.render(&path, &[])?.master,
            base.render(&path, &[])?.master
        );
        assert_eq!(restored.levels(), [0.3]);
        assert_eq!(fs::read(&path)?, original);
        rec.clear()?;
        assert!(!rec.file.exists());
        rec.write(&base)?;
        fs::write(&rec.file, b"other")?;
        assert!(rec.write(&base).is_err() && rec.clear().is_err());
        assert_eq!(fs::read(&rec.file)?, b"other");
        Ok(())
    }
}
