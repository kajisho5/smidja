//! Linux RawMIDI. The UI drains a nonblocking handle. Only fixed-size synth
//! state crosses the SDL device lock, never a file or an event queue.
use super::*;
use midly::{MidiMessage as Msg, live::LiveEvent, stream::MidiStream};
use rustix::fs::{Mode, OFlags};
use std::{
    fs::{self, File},
    io::{ErrorKind, Read},
    path::PathBuf,
};

pub fn devices() -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    let dir = match fs::read_dir("/dev/snd") {
        Ok(dir) => dir,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(paths),
        Err(e) => return Err(e.into()),
    };
    for entry in dir {
        let entry = entry?;
        if entry.file_name().as_encoded_bytes().starts_with(b"midiC") {
            paths.push(entry.path());
        }
    }
    paths.sort();
    Ok(paths)
}

midly::stack_buffer! { struct RawBuffer([u8;256]); }
pub struct Input {
    file: File,
    parser: MidiStream<RawBuffer>,
    pub take: Performance,
}
impl Input {
    pub fn open(part: Part) -> Result<Self> {
        let path = if let Some(p) = std::env::var_os("SMIDJA_MIDI_IN") {
            PathBuf::from(p)
        } else {
            let all = devices()?;
            ensure!(all.len() <= 1, "Set SMIDJA_MIDI_IN");
            all.into_iter().next().context("No MIDI input device")?
        };
        let fd = rustix::fs::open(
            &path,
            OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC,
            Mode::empty(),
        )
        .with_context(|| format!("Cannot open {}", path.display()))?;
        eprintln!("MIDI input {}", path.display());
        Ok(Self::new(File::from(fd), part))
    }
    fn new(file: File, part: Part) -> Self {
        Self {
            file,
            parser: MidiStream::with_buffer(RawBuffer::default()),
            take: Performance {
                part,
                held: BTreeMap::new(),
                recent: BTreeMap::new(),
            },
        }
    }
    pub fn drain(&mut self, at: Option<usize>, mut monitor: impl FnMut(u8, Msg)) -> Result<()> {
        // Limit work per turn even if the sender floods the port.
        let mut bytes = [0; 512];
        for _ in 0..4 {
            let count = match self.file.read(&mut bytes) {
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => return Err(e.into()),
                Ok(0) => bail!("MIDI input closed"),
                Ok(n) => n,
            };
            let mut result = Ok(());
            self.parser.feed(&bytes[..count], |e| {
                if let LiveEvent::Midi { channel, message } = e
                    && let Some(t) = at
                    && result.is_ok()
                {
                    let ch = channel.as_int();
                    result = self.take.message(t, ch, message);
                    if result.is_ok() {
                        monitor(ch, message)
                    }
                }
            });
            result?;
        }
        Ok(())
    }
}
pub struct Performance {
    part: Part,
    held: BTreeMap<(u8, u8), usize>,
    recent: BTreeMap<(u8, u8), usize>,
}
impl Performance {
    fn release(&mut self, at: usize, ch: u8, key: u8) {
        if let Some(index) = self.held.remove(&(ch, key)) {
            let n = &mut self.part.notes[index];
            n.len = at.saturating_sub(n.at).max(1);
            self.part.length = self.part.length.max(n.end());
        }
    }
    fn message(&mut self, at: usize, ch: u8, msg: Msg) -> Result<()> {
        match msg {
            Msg::NoteOn { key, vel } if vel.as_int() > 0 => {
                let key = key.as_int();
                self.release(at, ch, key);
                // Retriggers in a single hardware buffer can share a tick.
                // Collapse them to the final velocity, never create an overlap.
                if let Some(&index) = self.recent.get(&(ch, key))
                    && self.part.notes[index].at == at
                {
                    self.part.notes[index].velocity = vel.as_int();
                    self.held.insert((ch, key), index);
                    return Ok(());
                }
                self.recent.insert((ch, key), self.part.notes.len());
                ensure!(self.part.notes.len() < LIMIT, "MIDI note limit");
                self.held.insert((ch, key), self.part.notes.len());
                self.part.notes.push(Note {
                    channel: ch,
                    at,
                    len: 1,
                    key,
                    velocity: vel.as_int(),
                });
            }
            Msg::NoteOff { key, .. } | Msg::NoteOn { key, .. } => {
                self.release(at, ch, key.as_int())
            }
            Msg::Controller { controller, .. } if matches!(controller.as_int(), 120 | 123) => {
                for key in 0..128 {
                    self.release(at, ch, key)
                }
            }
            _ => {}
        }
        if let Some(value) = Change::from_msg(msg) {
            ensure!(
                self.part.controls.len() < CONTROL_LIMIT - 32,
                "MIDI controller limit"
            );
            self.part.controls.push(Point {
                at,
                channel: ch,
                value,
            });
        }
        Ok(())
    }
    pub fn count(&self) -> usize {
        self.part.notes.len()
    }
    /// Close the pass at OUT, then seed the next one at IN. The raw
    /// parser and monitoring synth stay live across the boundary.
    pub fn wrap(&mut self, first: usize, last: usize, g: Grid) -> Result<Part> {
        ensure!(first < last, "Empty MIDI loop");
        let mut next = Self {
            part: Part {
                voice: self.part.voice,
                length: last,
                notes: vec![],
                controls: vec![],
            },
            held: BTreeMap::new(),
            recent: BTreeMap::new(),
        };
        let mut state = [[None; 2]; 16];
        for point in &self.part.controls {
            let kind = usize::from(matches!(point.value, Change::Bend(_)));
            state[point.channel as usize][kind] = Some(*point);
        }
        for point in state.into_iter().flatten().flatten() {
            if !matches!(point.value, Change::Bend(0) | Change::Pedal(0..=63)) {
                next.part.controls.push(Point { at: first, ..point });
            }
        }
        for (&key, &i) in &self.held {
            let slot = next.part.notes.len();
            next.part.notes.push(Note {
                at: first,
                len: 1,
                ..self.part.notes[i]
            });
            next.held.insert(key, slot);
            next.recent.insert(key, slot);
        }
        std::mem::replace(self, next).finish(last, g)
    }
    pub fn finish(mut self, at: usize, g: Grid) -> Result<Part> {
        while let Some((&(ch, key), _)) = self.held.first_key_value() {
            self.release(at, ch, key)
        }
        let mut pedal = [false; 16];
        let mut bend = [0; 16];
        for p in &self.part.controls {
            match p.value {
                Change::Pedal(v) => pedal[p.channel as usize] = v >= 64,
                Change::Bend(v) => bend[p.channel as usize] = v,
            }
        }
        for channel in 0..16 {
            if pedal[channel] {
                self.part.controls.push(Point {
                    at,
                    channel: channel as u8,
                    value: Change::Pedal(0),
                });
            }
            if bend[channel] != 0 {
                self.part.controls.push(Point {
                    at,
                    channel: channel as u8,
                    value: Change::Bend(0),
                });
            }
        }
        self.part.length = self.part.length.max(at);
        self.part.notes.sort_by_key(|n| (n.at, n.key, n.channel));
        self.part.validate(g)?;
        Ok(self.part)
    }
}

#[derive(Clone, Copy)]
struct Playing {
    channel: u8,
    key: u8,
    down: bool,
    osc: Osc,
    tail: Option<usize>,
}
#[derive(Default)]
pub struct Keyboard {
    slots: [Option<Playing>; 32],
    pedal: [bool; 16],
    bend: [i16; 16],
}
impl Keyboard {
    pub fn message(&mut self, voice: Voice, ch: u8, msg: Msg) {
        let c = ch as usize;
        match msg {
            Msg::NoteOn { key, vel } if vel.as_int() > 0 => {
                let key = key.as_int();
                let i = self
                    .slots
                    .iter()
                    .position(|s| s.is_some_and(|v| v.channel == ch && v.key == key))
                    .or_else(|| self.slots.iter().position(Option::is_none))
                    .unwrap_or_else(|| {
                        self.slots
                            .iter()
                            .enumerate()
                            .max_by_key(|(_, v)| v.unwrap().osc.age)
                            .unwrap()
                            .0
                    });
                let mut osc = Osc::new(voice, key, vel.as_int());
                osc.bend(self.bend[c]);
                self.slots[i] = Some(Playing {
                    channel: ch,
                    key,
                    down: true,
                    osc,
                    tail: None,
                });
            }
            Msg::NoteOn { key, .. } | Msg::NoteOff { key, .. } => {
                for v in self
                    .slots
                    .iter_mut()
                    .flatten()
                    .filter(|v| v.channel == ch && v.key == key.as_int())
                {
                    v.down = false;
                }
            }
            Msg::Controller { controller, .. } if matches!(controller.as_int(), 120 | 123) => {
                for v in self.slots.iter_mut().flatten().filter(|v| v.channel == ch) {
                    v.down = false;
                    if controller.as_int() == 120 {
                        v.tail = Some(1)
                    }
                }
            }
            _ => {}
        }
        match Change::from_msg(msg) {
            Some(Change::Pedal(x)) => self.pedal[c] = x >= 64,
            Some(Change::Bend(b)) => {
                self.bend[c] = b;
                for v in self.slots.iter_mut().flatten().filter(|v| v.channel == ch) {
                    v.osc.bend(b)
                }
            }
            None => {}
        }
        if !self.pedal[c] {
            for v in self
                .slots
                .iter_mut()
                .flatten()
                .filter(|v| v.channel == ch && !v.down)
            {
                v.tail.get_or_insert(240);
            }
        }
    }
    pub fn mix(&mut self, output: &mut [f32]) {
        for slot in &mut self.slots {
            let Some(v) = slot else { continue };
            for pair in output.as_chunks_mut::<2>().0 {
                let amp = if let Some(left) = &mut v.tail {
                    *left -= 1;
                    if *left == 0 {
                        *slot = None;
                        break;
                    }
                    *left as f32 / 240.
                } else {
                    1.
                };
                let x = v.osc.next(usize::MAX) * amp;
                for sample in pair {
                    *sample = (*sample + x).clamp(-1., 1.)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        os::{fd::OwnedFd, unix::net::UnixStream},
    };
    #[test]
    fn held_key_and_controls_roll_to_independent_passes() -> Result<()> {
        let g = Grid::default();
        let (mut tx, rx) = UnixStream::pair()?;
        rx.set_nonblocking(true)?;
        let mut input = Input::new(File::from(OwnedFd::from(rx)), Part::empty(g));
        tx.write_all(&[0x91, 60, 95, 0xb1, 64, 120, 0xe1, 0, 96])?;
        input.drain(Some(3600), |_, _| {})?;
        let first = input.take.wrap(1920, 3840, g)?;
        assert_eq!(first.notes[0].len, 240);
        assert_eq!(first.controls.last().unwrap().value, Change::Bend(0));
        let second = input.take.wrap(1920, 3840, g)?;
        assert_eq!(second.notes[0].len, 1920);
        assert_eq!(second.controls[0].value, Change::Pedal(120));
        assert_eq!(second.controls[1].value, Change::Bend(4096));
        tx.write_all(&[0x81, 60, 0, 0xb1, 64, 0, 0xe1, 0, 64])?;
        input.drain(Some(2100), |_, _| {})?;
        let third = input.take.wrap(1920, 3840, g)?;
        assert_eq!((third.notes[0].at, third.notes[0].len), (1920, 180));
        assert_eq!(input.take.count(), 0);
        assert!(input.take.finish(3840, g)?.controls.is_empty());
        Ok(())
    }
    #[test]
    fn raw_port_to_monitor_and_saved_take() -> Result<()> {
        let g = Grid::default();
        let (mut tx, rx) = UnixStream::pair()?;
        rx.set_nonblocking(true)?;
        let mut input = Input::new(File::from(OwnedFd::from(rx)), Part::empty(g));
        let mut keyboard = Keyboard::default();
        let mut send = |at, bytes: &[u8], kbd: &mut Keyboard| -> Result<()> {
            tx.write_all(bytes)?;
            input.drain(at, |ch, msg| kbd.message(Voice::Keys, ch, msg))
        };
        send(None, &[0x90, 55, 100], &mut keyboard)?;
        send(Some(10), &[0x91, 60, 0xf8], &mut keyboard)?;
        send(Some(12), &[95, 64, 80, 64, 85], &mut keyboard)?;
        send(Some(80), &[0xb1, 64, 64, 0xe1, 127, 127], &mut keyboard)?;
        send(Some(100), &[0x91, 60, 0, 0x81, 64, 50], &mut keyboard)?;
        let mut audio = [0.; 2048];
        keyboard.mix(&mut audio);
        assert!(audio[1200..].iter().any(|&v| v != 0.));
        send(Some(200), &[0xb1, 64, 63], &mut keyboard)?;
        audio.fill(0.);
        keyboard.mix(&mut audio);
        assert!(audio[500..].iter().all(|&v| v == 0.));
        send(Some(250), &[0x92, 70, 99], &mut keyboard)?;
        drop(tx);
        assert!(input.drain(Some(260), |_, _| {}).is_err());
        let p = input.take.finish(310, g)?;
        assert_eq!(p.notes.len(), 3);
        assert_eq!(
            p.notes[0],
            Note {
                at: 12,
                len: 88,
                velocity: 95,
                channel: 1,
                key: 60
            }
        );
        assert_eq!(p.notes[1].velocity, 85);
        assert_eq!(p.notes[2].len, 60);
        assert_eq!(p.controls[1].value, Change::Bend(8191));
        assert_eq!(p.controls.last().unwrap().value, Change::Bend(0));
        let mut mix = Mix::empty();
        mix.midi_track("Test")?;
        mix.nodes[0].source = Source::Midi(p.clone());
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("take.mid");
        mix.write_midi(&path)?;
        let mut read = Mix::empty();
        read.import_midi(&path)?;
        let Source::Midi(copy) = &read.nodes[0].source else {
            panic!()
        };
        assert_eq!(copy, &p);
        assert_eq!(copy.render(g)?, p.render(g)?);
        Ok(())
    }
}
