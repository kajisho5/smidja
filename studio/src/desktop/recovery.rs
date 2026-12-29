//! Two atomic generations next to the source. A second writer must not
//! replace either a checkpoint or an externally changed recovery file.
use super::*;
use crate::project;
use anyhow::{Context, ensure};
use std::{
    fs::{self, File},
    io::Write,
    path::PathBuf,
    time::Instant,
};

const LIMIT: u64 = 4 * 1024 * 1024;

struct Slot {
    file: PathBuf,
    data: Option<Vec<u8>>,
    broken: bool,
}
impl Slot {
    fn read(file: &Path) -> Result<Option<Vec<u8>>> {
        match file.symlink_metadata() {
            Ok(meta) => ensure!(meta.is_file(), "Not a recovery file"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        }
        Ok(Some(project::read_file(file, LIMIT)?))
    }
    fn open(file: PathBuf) -> Result<Self> {
        let data = Self::read(&file)?;
        let mut slot = Self {
            file,
            data,
            broken: false,
        };
        if let Err(e) = slot.mix() {
            eprintln!("Invalid checkpoint {}: {e:#}", slot.file.display());
            slot.broken = true;
        }
        Ok(slot)
    }
    fn mix(&self) -> Result<Option<Mix>> {
        let Some(bytes) = &self.data else {
            return Ok(None);
        };
        let copy: Mix = serde_json::from_slice(bytes)?;
        copy.check(&self.file)?;
        Ok(Some(copy))
    }
    fn verify(&self) -> Result<()> {
        ensure!(
            Self::read(&self.file)? == self.data,
            "Recovery file changed"
        );
        Ok(())
    }
    fn replace(&mut self, bytes: Option<Vec<u8>>) -> Result<()> {
        if self.data == bytes {
            return Ok(());
        }
        self.verify()?;
        // Keep malformed input as evidence before rotating or clearing it.
        if self.broken {
            let original = self.data.as_deref().context("missing checkpoint")?;
            let dest = self
                .file
                .with_file_name(format!("SMIDJA-Damaged-{}.bak", project::hash(original)));
            if dest.try_exists()? {
                ensure!(
                    Self::read(&dest)?.as_deref() == Some(original),
                    "backup conflict"
                );
            } else {
                project::publish(&dest, false, |f| Ok(f.write_all(original)?))?;
            }
        }
        match &bytes {
            Some(data) => {
                project::publish(&self.file, self.data.is_some(), |f| Ok(f.write_all(data)?))?
            }
            None => {
                fs::remove_file(&self.file)?;
                File::open(
                    self.file
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or(Path::new(".")),
                )?
                .sync_all()?;
            }
        }
        self.data = bytes;
        self.broken = false;
        Ok(())
    }
}

pub struct Recovery {
    _guard: File,
    head: Slot,
    previous: Slot,
    next: Instant,
}
impl Recovery {
    pub fn open(source: &Path) -> Result<Self> {
        let guard = File::open(source)?;
        guard.try_lock().context("Session in use")?;
        let stem = crate::library::checkpoint_stem(source)?;
        Ok(Self {
            _guard: guard,
            head: Slot::open(source.with_file_name(format!("{stem}.json")))?,
            previous: Slot::open(source.with_file_name(format!("{stem}-previous.json")))?,
            next: Instant::now(),
        })
    }
    pub fn load(&self) -> Result<Option<Mix>> {
        for slot in [&self.head, &self.previous] {
            if !slot.broken && slot.data.is_some() {
                return slot.mix();
            }
        }
        Ok(None)
    }
    pub fn notice(&self) -> &'static str {
        if !self.head.broken && self.head.data.is_some() {
            "Recovered / S save copy"
        } else if !self.previous.broken && self.previous.data.is_some() {
            "Recovered previous edit / S save copy"
        } else if self.head.broken || self.previous.broken {
            "Damaged autosave / opened original"
        } else {
            ""
        }
    }
    fn verify(&self) -> Result<()> {
        self.head.verify()?;
        self.previous.verify()
    }
    pub fn clear(&mut self) -> Result<()> {
        self.verify()?;
        self.previous.replace(None)?;
        self.head.replace(None)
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
        let data = copy.document()?;
        self.verify()?;
        if self.head.data.as_ref() == Some(&data) {
            return Ok(());
        }
        if self.head.data.is_some() && !self.head.broken {
            self.previous.replace(self.head.data.clone())?;
        }
        self.head.replace(Some(data))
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
        assert!(!rec.head.file.exists());
        rec.write(&base)?;
        fs::write(&rec.head.file, b"other")?;
        assert!(rec.write(&base).is_err() && rec.clear().is_err());
        assert_eq!(fs::read(&rec.head.file)?, b"other");
        Ok(())
    }

    #[test]
    fn broken_head_falls_back_preserves_evidence_and_resumes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("draft.json");
        let mut mix = Mix::empty();
        mix.midi_track("First")?;
        mix.publish_new(&path)?;
        let mut r = Recovery::open(&path)?;
        mix.nodes[0].level = 0.25;
        r.write(&mix)?;
        mix.nodes[0].level = 0.75;
        r.write(&mix)?;
        r.write(&mix)?;
        let head = r.head.file.clone();
        let previous = r.previous.file.clone();
        drop(r);
        fs::write(&head, b"{broken")?;
        let mut r = Recovery::open(&path)?;
        assert_eq!(r.load()?.unwrap().levels(), [0.25]);
        assert!(r.notice().contains("previous"));
        let items = crate::library::scan(dir.path())?;
        assert_eq!(
            items
                .iter()
                .find(|e| e.path == previous)
                .unwrap()
                .original
                .as_ref(),
            Some(&path)
        );
        let safe = crate::library::rescue(&previous)?;
        assert_eq!(Mix::read(&safe)?.levels(), [0.25]);
        r.write(&mix)?;
        let backup =
            path.with_file_name(format!("SMIDJA-Damaged-{}.bak", project::hash(b"{broken")));
        assert_eq!(fs::read(backup)?, b"{broken");
        assert_eq!(Mix::read(&head)?.levels(), [0.75]);
        assert_eq!(Mix::read(&previous)?.levels(), [0.25]);
        fs::write(&previous, b"other")?;
        assert!(r.clear().is_err());
        assert!(head.exists());
        drop(r);
        Recovery::open(&path)?.clear()?;
        assert!(!previous.exists() && !head.exists() && safe.exists());
        assert_eq!(Mix::read(&path)?.levels(), [1.0]);
        Ok(())
    }
}
