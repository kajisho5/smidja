//! A session names a trusted local bank by content. Neither a path supplied by
//! the project nor an implicit substitute is ever passed to the SF2 decoder.
use super::*;
use std::{
    fs,
    io::Write,
    path::PathBuf,
    sync::{Mutex, Weak},
};

pub fn check_key(key: &str) -> Result<()> {
    ensure!(
        key.len() == 64
            && key
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "Invalid SF2 identifier"
    );
    Ok(())
}

fn library() -> Result<PathBuf> {
    let root = std::env::var_os("SMIDJA_SF2_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
                .map(|p| p.join("smidja/sf2"))
        })
        .context("Set SMIDJA_SF2_DIR")?;
    ensure!(root.is_absolute(), "Choose an absolute SF2 library path");
    Ok(root)
}

pub fn install(path: &Path) -> Result<String> {
    install_into(path, &library()?)
}
fn install_into(path: &Path, root: &Path) -> Result<String> {
    let bytes = project::read_file(path, 512 * 1024 * 1024)?;
    let key = project::hash(&bytes);
    let dest = root.join(format!("{key}.sf2"));
    if dest.try_exists()? {
        load(root, &key)?;
    } else {
        decode(&bytes)?;
        fs::create_dir_all(root)?;
        project::publish(&dest, false, |file| Ok(file.write_all(&bytes)?))?;
    }
    Ok(key)
}

struct Bank {
    font: Arc<SoundFont>,
    presets: BTreeSet<(i32, i32)>,
}
fn load(root: &Path, key: &str) -> Result<Arc<Bank>> {
    check_key(key)?;
    let path = root.join(format!("{key}.sf2"));
    // Keep samples shared while graphs overlap, release them when the last user closes.
    static CACHE: Mutex<BTreeMap<PathBuf, Weak<Bank>>> = Mutex::new(BTreeMap::new());
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(bank) = cache.get(&path).and_then(Weak::upgrade) {
        return Ok(bank);
    }
    ensure!(
        path.symlink_metadata().is_ok_and(|m| m.is_file()),
        "Missing SF2 {key}. Run smidja sf2-install with the matching bank"
    );
    let bytes = project::read_file(&path, 512 * 1024 * 1024)?;
    ensure!(project::hash(&bytes) == key, "SF2 content changed: {key}");
    let font = decode(&bytes)?;
    let presets = font
        .get_presets()
        .iter()
        .map(|p| (p.get_bank_number(), p.get_patch_number()))
        .collect();
    let bank = Arc::new(Bank { font, presets });
    cache.retain(|_, w| w.strong_count() > 0);
    cache.insert(path, Arc::downgrade(&bank));
    Ok(bank)
}

impl Bank {
    fn check(&self, port: u8, events: &[(usize, u8, Msg)]) -> Result<()> {
        let mut state = [Patch::default(); 16];
        for &(_, ch, msg) in events {
            state[ch as usize].select(port, ch, msg, &self.presets)?;
        }
        Ok(())
    }
}

// Keep one reference per bank while a memory session renders successive
// tracks. Disk players already hold their own references.
pub fn retain(mix: &Mix) -> Result<BTreeMap<&str, Catalog>> {
    let mut held = BTreeMap::new();
    for n in &mix.nodes {
        if let Source::Midi(part) = &n.source
            && let Some(key) = part.sf2.as_deref()
            && let std::collections::btree_map::Entry::Vacant(slot) = held.entry(key)
        {
            slot.insert(Catalog::open(key)?);
        }
    }
    Ok(held)
}

pub fn assign(mix: &mut Mix, id: &str, bank: &str) -> Result<()> {
    let mut parts = mix
        .nodes
        .iter_mut()
        .filter(|n| id == "--all" || n.id == id)
        .filter_map(|n| match &mut n.source {
            Source::Midi(p) => Some(p),
            _ => None,
        })
        .peekable();
    ensure!(parts.peek().is_some(), "No matching MIDI track");
    if bank == "builtin" {
        for p in parts {
            p.sf2 = None;
        }
    } else {
        let key = install(Path::new(bank))?;
        let catalog = Catalog::open(&key)?;
        for p in parts {
            p.sf2 = Some(key.clone());
            p.validate(mix.grid)?;
            let events = smf::messages(p)
                .into_iter()
                .map(|(t, _, c, m)| (t, c, m))
                .collect::<Vec<_>>();
            catalog.0.check(p.port, &events)?;
        }
    }
    Ok(())
}

struct Instrument {
    bank: Arc<Bank>,
    port: Port,
    number: u8,
}
impl Instrument {
    fn new(bank: Arc<Bank>, number: u8) -> Result<Self> {
        Ok(Self {
            port: Port::new(&bank.font)?,
            bank,
            number,
        })
    }
    fn send(&mut self, ch: u8, msg: Msg) -> Result<()> {
        self.port.send(self.number, ch, msg, &self.bank.presets)
    }
    fn render(&mut self, out: &mut [Frame], add: bool) {
        let mut left = [0.; 512];
        let mut right = [0.; 512];
        for frames in out.chunks_mut(512) {
            let n = frames.len();
            self.port.synth.render(&mut left[..n], &mut right[..n]);
            for (i, f) in frames.iter_mut().enumerate() {
                if add {
                    f[0] += left[i];
                    f[1] += right[i];
                } else {
                    *f = [left[i], right[i]];
                }
            }
        }
    }
}

pub struct Player {
    instrument: Instrument,
    events: Vec<(usize, u8, Msg)>,
    length: usize,
    cursor: usize,
    next: usize,
}
impl Player {
    pub fn open(part: &Part, grid: Grid, key: &str) -> Result<Self> {
        Self::new(part, grid, load(&library()?, key)?)
    }
    fn new(part: &Part, grid: Grid, bank: Arc<Bank>) -> Result<Self> {
        let length = part.validate(grid)?;
        let events = smf::messages(part)
            .into_iter()
            .map(|(tick, _, ch, msg)| (frame(grid, tick), ch, msg))
            .collect::<Vec<_>>();
        // Fail before playback or export if a later note requires a missing preset.
        bank.check(part.port, &events)?;
        Ok(Self {
            instrument: Instrument::new(bank, part.port)?,
            events,
            length,
            cursor: 0,
            next: 0,
        })
    }
    pub fn fill(&mut self, at: usize, out: &mut [Frame]) -> Result<()> {
        out.fill([0.; 2]);
        if at >= self.length || out.is_empty() {
            return Ok(());
        }
        if at == 0 && self.cursor != 0 {
            // Recreate the chorus and reverb too. Clearing active voices alone
            // would leave phase history from a previous lap.
            self.instrument.port = Port::new(&self.instrument.bank.font)?;
            self.cursor = 0;
            self.next = 0;
        }
        ensure!(at == self.cursor, "SF2 seek requires DSP warmup");
        let stop = (at + out.len()).min(self.length);
        while self.cursor < stop {
            while let Some(&(frame, ch, msg)) = self.events.get(self.next) {
                if frame > self.cursor {
                    break;
                }
                self.instrument.send(ch, msg)?;
                self.next += 1;
            }
            let end = self.events.get(self.next).map_or(stop, |e| e.0.min(stop));
            self.instrument
                .render(&mut out[self.cursor - at..end - at], false);
            self.cursor = end;
        }
        ensure!(
            out.as_flattened().iter().all(|v| v.is_finite()),
            "Nonfinite SF2 output"
        );
        Ok(())
    }
}

#[cfg(feature = "desktop")]
pub struct Monitor(Instrument);
#[cfg(feature = "desktop")]
impl Monitor {
    pub fn open(part: &Part, key: &str, tick: usize) -> Result<Self> {
        let mut synth = Instrument::new(load(&library()?, key)?, part.port)?;
        for ch in 0..16 {
            if ch != 9 {
                synth.send(ch, Change::Program(part.voice.number()).message())?;
            }
        }
        for p in part.controls.iter().take_while(|p| p.at <= tick) {
            synth.send(p.channel, p.value.message())?;
        }
        Ok(Self(synth))
    }
    pub fn message(&mut self, ch: u8, msg: Msg) -> Result<()> {
        self.0.send(ch, msg)
    }
    pub fn mix(&mut self, frames: &mut [Frame]) {
        self.0.render(frames, true)
    }
}

#[derive(Clone)]
pub struct Catalog(Arc<Bank>);
impl Catalog {
    pub fn open(key: &str) -> Result<Self> {
        Ok(Self(load(&library()?, key)?))
    }
    #[cfg(feature = "desktop")]
    pub fn initial(&self, p: &Part, ch: u8) -> (i32, u8, &str) {
        let mut state = Patch {
            program: if ch == 9 { 0 } else { p.voice.number() },
            ..Default::default()
        };
        for c in p
            .controls
            .iter()
            .take_while(|p| p.at == 0)
            .filter(|c| c.channel == ch)
        {
            let _ = state.select(p.port, ch, c.value.message(), &self.0.presets);
        }
        let bank = state.active as i32 + if ch == 9 { 128 } else { 0 };
        let name = self
            .0
            .font
            .get_presets()
            .iter()
            .find(|x| {
                x.get_bank_number() == bank && x.get_patch_number() == i32::from(state.program)
            })
            .map_or("Missing", |x| x.get_name());
        (bank, state.program, name)
    }
    #[cfg(feature = "desktop")]
    pub fn step(&self, part: &mut Part, ch: u8, forward: bool) -> Result<()> {
        let (bank, pgm, _) = self.initial(part, ch);
        let next = (1..=128)
            .map(|i| (pgm as i32 + if forward { i } else { -i }).rem_euclid(128))
            .find(|&n| self.0.presets.contains(&(bank, n)))
            .context("No presets in this bank")?;
        let value = Change::Program(next as u8);
        let stop = part.controls.partition_point(|p| p.at == 0);
        if let Some(point) = part.controls[..stop]
            .iter_mut()
            .rev()
            .find(|p| p.channel == ch && matches!(p.value, Change::Program(_)))
        {
            point.value = value;
        } else {
            part.controls.insert(
                0,
                Point {
                    at: 0,
                    channel: ch,
                    value,
                },
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(dir: &Path) -> Result<String> {
        let path = dir.join("trusted.sf2");
        fs::write(&path, super::super::tests::fixture())?;
        let key = install_into(&path, dir)?;
        assert_eq!(install_into(&path, dir)?, key);
        Ok(key)
    }
    #[test]
    fn library_holds_verified_samples_only_while_in_use() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let key = fixture(root)?;
        assert!(load(root, "../../bank").is_err());
        let bank = load(root, &key)?;
        assert!(Arc::ptr_eq(&bank, &load(root, &key)?));
        drop(bank);
        let path = root.join(format!("{key}.sf2"));
        fs::write(&path, b"changed")?;
        assert!(load(root, &key).is_err());
        fs::remove_file(&path)?;
        assert!(load(root, &key).is_err());
        Ok(())
    }
    #[test]
    fn whole_blocks_restart_and_tail_agree_with_direct_smf() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let key = fixture(dir)?;
        let mut mix = Mix::empty();
        mix.midi_track("test")?;
        let g = mix.grid;
        let Source::Midi(p) = &mut mix.nodes[0].source else {
            unreachable!()
        };
        p.sf2 = Some(key.clone());
        p.length = 1920;
        p.edit(g, &["add", "0", "80", "60", "80"])?;
        p.edit(g, &["pedal", "1", "0", "127"])?;
        p.edit(g, &["bend", "25", "0", "1000"])?;
        p.edit(g, &["pedal", "110", "0", "0"])?;
        p.notes.push(Note {
            at: 753,
            len: 200,
            key: 60,
            velocity: 70,
            channel: 9,
        });
        let len = p.validate(g)?;
        let mut player = Player::new(p, g, load(dir, &key)?)?;
        let mut first = vec![[0.; 2]; len];
        player.fill(0, &mut first)?;
        assert!(first.iter().any(|f| f[0] != 0.));
        let mut again = vec![[1.; 2]; len + 19];
        for (i, out) in again.chunks_mut(137).enumerate() {
            player.fill(i * 137, out)?;
        }
        assert_eq!(first, again[..len]);
        assert_eq!(again[len..], [[0.; 2]; 19]);
        let mid = dir.join("test.mid");
        let out = dir.join("test.wav");
        mix.write_midi(&mid)?;
        render(&mid, &dir.join("trusted.sf2"), &out)?;
        let pcm = hound::WavReader::open(out)?
            .samples::<f32>()
            .take(len * 2)
            .collect::<Result<Vec<_>, _>>()?;
        assert_eq!(first.as_flattened(), pcm);
        Ok(())
    }
    #[test]
    fn invalid_later_preset_is_rejected_before_start() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let key = fixture(tmp.path())?;
        let g = Grid::default();
        let mut p = Part::empty(g);
        p.sf2 = Some(key.clone());
        p.edit(g, &["add", "0", "480", "60", "90"])?;
        p.edit(g, &["program", "960", "0", "9"])?;
        p.edit(g, &["add", "960", "480", "60", "90"])?;
        assert!(Player::new(&p, g, load(tmp.path(), &key)?).is_err());
        Ok(())
    }
}
