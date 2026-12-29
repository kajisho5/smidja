//! Editable notes in musical time. All sample buffers are built outside SDL callbacks.
#[cfg(feature = "desktop")]
pub mod input;
mod score;
mod smf;
pub mod soundfont;
use crate::{
    audio::{Frame, MAX_FRAMES},
    mix::{Mix, Source, grid::Grid},
};
use anyhow::{Context, Result, bail, ensure};
use midly::MidiMessage as Msg;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

pub const PPQ: usize = 960;
pub const LIMIT: usize = 16384;
#[cfg(feature = "desktop")]
pub fn bar(g: Grid) -> usize {
    4 * PPQ * g.beats as usize / g.unit as usize
}
pub fn frame(g: Grid, t: usize) -> usize {
    g.frame(t)
}
#[cfg(feature = "desktop")]
pub fn tick(g: Grid, f: usize) -> usize {
    g.tick(f)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Voice {
    #[default]
    Keys,
    Bass,
    Pad,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Note {
    pub at: usize,
    pub len: usize,
    pub key: u8,
    pub velocity: u8,
    #[serde(default)]
    pub channel: u8,
}
impl Note {
    pub fn end(self) -> usize {
        self.at.saturating_add(self.len)
    }
}
const CONTROL_LIMIT: usize = 32768;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    Program(u8),
    Bank(u8),
    BankLsb(u8),
    Pedal(u8),
    Bend(i16),
}
impl Change {
    fn from_msg(msg: Msg) -> Option<Self> {
        match msg {
            Msg::ProgramChange { program } => Some(Self::Program(program.as_int())),
            Msg::Controller { controller, value } if controller.as_int() == 0 => {
                Some(Self::Bank(value.as_int()))
            }
            Msg::Controller { controller, value } if controller.as_int() == 32 => {
                Some(Self::BankLsb(value.as_int()))
            }
            Msg::Controller { controller, value } if controller.as_int() == 64 => {
                Some(Self::Pedal(value.as_int()))
            }
            Msg::PitchBend { bend } => Some(Self::Bend(bend.as_int())),
            _ => None,
        }
    }
    fn message(self) -> Msg {
        match self {
            Self::Program(x) => Msg::ProgramChange { program: x.into() },
            Self::Bank(x) | Self::BankLsb(x) => Msg::Controller {
                controller: if matches!(self, Self::Bank(_)) {
                    0.into()
                } else {
                    32.into()
                },
                value: x.into(),
            },
            Self::Pedal(x) => Msg::Controller {
                controller: 64.into(),
                value: x.into(),
            },
            Self::Bend(x) => Msg::PitchBend {
                bend: midly::PitchBend::from_int(x),
            },
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Point {
    pub at: usize,
    pub channel: u8,
    pub value: Change,
}
#[derive(Default)]
struct Channel {
    programs: Vec<(usize, u8)>,
    // Only state changes are needed for lookup, but keep the original CCs on disk.
    pedal: Vec<(usize, bool)>,
    bends: Vec<(usize, i16)>,
}
impl Channel {
    fn release(&self, end: usize, limit: usize) -> usize {
        let i = self.pedal.partition_point(|&(at, _)| at <= end);
        if i > 0 && self.pedal[i - 1].1 {
            self.pedal.get(i).map_or(limit, |&(up, _)| up.min(limit))
        } else {
            end
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    #[serde(default, skip_serializing_if = "is_zero")]
    pub port: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sf2: Option<String>,
    pub voice: Voice,
    pub length: usize,
    pub notes: Vec<Note>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controls: Vec<Point>,
}
fn is_zero(n: &u8) -> bool {
    *n == 0
}
impl Voice {
    pub(super) fn number(self) -> u8 {
        match self {
            Self::Keys => 0,
            Self::Bass => 33,
            Self::Pad => 89,
        }
    }

    pub fn program(p: u8) -> Self {
        match p {
            32..=39 => Self::Bass,
            88..=95 => Self::Pad,
            _ => Self::Keys,
        }
    }
}
impl Part {
    pub fn empty(g: Grid) -> Self {
        Self {
            port: 0,
            sf2: None,
            voice: Voice::Keys,
            length: g.bar_start(4),
            notes: vec![],
            controls: vec![],
        }
    }
    pub fn validate(&self, g: Grid) -> Result<usize> {
        ensure!(
            self.length > 0 && self.length <= 72_000 * PPQ && self.notes.len() <= LIMIT,
            "Invalid MIDI length or note count"
        );
        ensure!(self.port < 128, "Invalid MIDI port");
        if let Some(key) = &self.sf2 {
            soundfont::check_key(key)?;
        }
        let frames = frame(g, self.length);
        ensure!(
            frames <= crate::mix::multitrack::LIMIT,
            "MIDI exceeds three hours"
        );
        ensure!(
            self.controls.len() <= CONTROL_LIMIT,
            "MIDI controller limit"
        );
        let mut last = 0;
        for p in &self.controls {
            ensure!(
                p.at >= last
                    && p.at <= self.length
                    && p.channel < 16
                    && match p.value {
                        Change::Program(x)
                        | Change::Bank(x)
                        | Change::BankLsb(x)
                        | Change::Pedal(x) => x <= 127,
                        Change::Bend(x) => (-8192..=8191).contains(&x),
                    },
                "Invalid MIDI controller event"
            );
            last = p.at;
        }
        let mut ends = BTreeMap::new();
        let mut total = 0;
        let mut prior = 0;
        for n in &self.notes {
            ensure!(
                n.len > 0
                    && n.end() <= self.length
                    && n.key < 128
                    && (1..=127).contains(&n.velocity)
                    && n.channel < 16,
                "Invalid MIDI note"
            );
            ensure!(n.at >= prior, "Unsorted MIDI notes");
            prior = n.at;
            ensure!(
                ends.insert((n.channel, n.key), n.end())
                    .is_none_or(|end| end <= n.at),
                "Overlapping notes on same key"
            );
            total += n.len;
        }
        ensure!(total <= self.length * 32, "MIDI processing limit");
        Ok(frames)
    }
    /// Each new channel gets an unused destination when its number is
    /// already occupied. This isolates sustained keys and channel bends.
    pub fn overdub(&self, mut layer: Part, g: Grid) -> Result<Self> {
        self.validate(g)?;
        layer.validate(g)?;
        if self.sf2.is_some() {
            let mut recorded = [false; 16];
            for n in &layer.notes {
                recorded[n.channel as usize] = true;
            }
            layer.controls.retain(|p| recorded[p.channel as usize]);
        }
        let mut used = [false; 16];
        for ch in self.notes.iter().map(|n| n.channel).chain(
            self.controls
                .iter()
                .filter(|_| self.sf2.is_none())
                .map(|p| p.channel),
        ) {
            used[ch as usize] = true;
        }
        let mut reserved = [false; 16];
        if self.sf2.is_some() {
            for c in &self.controls {
                reserved[c.channel as usize] = true;
            }
            for n in &layer.notes {
                reserved[n.channel as usize] = true;
            }
        }
        let mut remap = [None; 16];
        for ch in layer
            .notes
            .iter_mut()
            .map(|n| &mut n.channel)
            .chain(layer.controls.iter_mut().map(|p| &mut p.channel))
        {
            let i = *ch as usize;
            if remap[i].is_none() {
                let dst = if used[i] {
                    ensure!(
                        self.sf2.is_none() || i != 9,
                        "Drum channel in use / N for new track"
                    );
                    used.iter()
                        .enumerate()
                        .position(|(ch, &v)| !v && !reserved[ch] && (self.sf2.is_none() || ch != 9))
                        .context("No free channel / N for new track")?
                } else {
                    i
                };
                used[dst] = true;
                remap[i] = Some(dst as u8);
            }
            *ch = remap[i].unwrap();
        }
        let mut result = self.clone();
        result.length = result.length.max(layer.length);
        result.notes.extend(layer.notes);
        result.controls.extend(layer.controls);
        result.notes.sort_by_key(|n| (n.at, n.key, n.channel));
        result.controls.sort_by_key(|p| p.at);
        result.validate(g)?;
        Ok(result)
    }
    pub fn edit(&mut self, g: Grid, args: &[&str]) -> Result<()> {
        fn index(s: &str, n: usize) -> Result<usize> {
            let i = s.parse::<usize>()?;
            ensure!(i > 0 && i <= n, "No such note");
            Ok(i - 1)
        }
        match args {
            ["voice", v] => {
                self.voice = match *v {
                    "keys" => Voice::Keys,
                    "bass" => Voice::Bass,
                    "pad" => Voice::Pad,
                    _ => bail!("unknown voice"),
                }
            }
            ["quantize"] => {
                ensure!(g.snap != 0, "Choose snap first (G)");

                for n in &mut self.notes {
                    n.at = g.snap_tick(n.at);
                    self.length = self.length.max(n.end());
                }
                self.notes.sort_by_key(|n| (n.at, n.key, n.channel));
            }
            ["transpose", amount] => {
                let delta = amount.parse::<i16>()?;
                ensure!((-127..=127).contains(&delta), "Invalid transpose");
                for n in &mut self.notes {
                    let k = n.key as i16 + delta;
                    ensure!((0..=127).contains(&k), "Pitch outside MIDI range");
                    n.key = k as u8;
                }
            }
            ["port", port] => self.port = port.parse()?,
            [
                kind @ ("pedal" | "bend" | "program" | "bank" | "bank-lsb"),
                t,
                ch,
                value,
            ] => {
                let at = t.parse()?;
                let channel = ch.parse()?;
                let value = if *kind == "program" {
                    Change::Program(value.parse()?)
                } else if *kind == "bank" {
                    Change::Bank(value.parse()?)
                } else if *kind == "bank-lsb" {
                    Change::BankLsb(value.parse()?)
                } else if *kind == "pedal" {
                    Change::Pedal(value.parse()?)
                } else {
                    Change::Bend(value.parse()?)
                };
                let i = self.controls.partition_point(|p| p.at <= at);
                self.controls.insert(i, Point { at, channel, value });
                self.length = self.length.max(at);
            }
            ["remove-control", i] => {
                self.controls.remove(index(i, self.controls.len())?);
            }
            ["length", v] => self.length = v.parse()?,
            ["delete", i] => {
                self.notes.remove(index(i, self.notes.len())?);
            }
            ["add", a, l, k, v] | ["set", _, a, l, k, v] => {
                let mut n = Note {
                    at: a.parse()?,
                    len: l.parse()?,
                    key: k.parse()?,
                    velocity: v.parse()?,
                    channel: 0,
                };
                if args[0] == "set" {
                    let i = index(args[1], self.notes.len())?;
                    n.channel = self.notes[i].channel;
                    self.notes[i] = n;
                } else {
                    self.notes.push(n);
                }
                self.length = self.length.max(n.end());
                self.notes.sort_by_key(|n| (n.at, n.key, n.channel));
            }
            _ => bail!("expected add, set, delete, length or voice"),
        }
        self.validate(g)?;
        Ok(())
    }
    pub fn render(&self, g: Grid) -> Result<Vec<Frame>> {
        let len = self.validate(g)?;
        ensure!(len <= MAX_FRAMES, "use a disk session for long MIDI");
        let mut audio = vec![[0.; 2]; len];
        if let Some(key) = &self.sf2 {
            soundfont::Player::open(self, g, key)?.fill(0, &mut audio)?;
        } else {
            self.sequence(g)?.fill(0, &mut audio);
        }
        Ok(audio)
    }
    pub fn sequence(&self, g: Grid) -> Result<Sequence> {
        self.validate(g)?;
        let mut channels: [Channel; 16] = Default::default();
        for p in &self.controls {
            let c = &mut channels[p.channel as usize];
            match p.value {
                Change::Program(x) => c.programs.push((p.at, x)),
                Change::Bank(_) | Change::BankLsb(_) => {}
                Change::Pedal(x) => {
                    let down = x >= 64;
                    if c.pedal.last().is_some_and(|v| v.1) != down {
                        c.pedal.push((p.at, down))
                    }
                }
                Change::Bend(x) => {
                    let at = frame(g, p.at);
                    if let Some(last) = c.bends.last_mut()
                        && last.0 == at
                    {
                        last.1 = x
                    } else {
                        c.bends.push((at, x));
                    }
                }
            }
        }
        let mut next = BTreeMap::new();
        let mut ends = vec![0; self.notes.len()];
        let mut work = 0;
        for (n, end) in self.notes.iter().zip(&mut ends).rev() {
            let limit = next.insert((n.channel, n.key), n.at).unwrap_or(self.length);
            *end = channels[n.channel as usize].release(n.end(), limit);
            work += *end - n.at;
        }
        ensure!(work <= self.length * 32, "Sustained MIDI processing limit");
        let notes = self
            .notes
            .iter()
            .zip(ends)
            .map(|(n, end)| {
                let start = frame(g, n.at);
                let programs = &channels[n.channel as usize].programs;
                let count = programs.partition_point(|(at, _)| *at <= n.at);
                let voice = if count == 0 {
                    self.voice
                } else {
                    Voice::program(programs[count - 1].1)
                };
                Tone {
                    start,
                    end: frame(g, end),
                    channel: n.channel as usize,
                    initial: Osc::new(voice, n.key, n.velocity),
                }
            })
            .collect();
        Ok(Sequence {
            notes,
            channels: Box::new(channels),
            active: Vec::new(),
            next: 0,
            cursor: Some(0),
        })
    }
}

struct Tone {
    start: usize,
    end: usize,
    channel: usize,
    initial: Osc,
}
struct Sounding {
    index: usize,
    osc: Osc,
    bend: usize,
}
/// Retain oscillators between blocks. After a seek, advance phase over bend
/// intervals analytically, without synthesizing the preceding audio.
pub struct Sequence {
    notes: Vec<Tone>,
    channels: Box<[Channel; 16]>,
    active: Vec<Sounding>,
    next: usize,
    cursor: Option<usize>,
}
impl Sequence {
    pub fn fill(&mut self, at: usize, out: &mut [Frame]) {
        let stop = at + out.len();
        if self.cursor != Some(at) {
            self.next = 0;
            self.active.clear();
        }
        while let Some(t) = self.notes.get(self.next).filter(|n| n.start < stop) {
            let index = self.next;
            self.next += 1;
            if t.end <= at {
                continue;
            }
            let mut osc = t.initial;
            let changes = &self.channels[t.channel].bends;
            let mut bend = changes.partition_point(|&(p, _)| p <= t.start);
            if bend > 0 {
                osc.bend(changes[bend - 1].1);
            }
            let mut pos = t.start;
            while let Some(&(p, v)) = changes.get(bend).filter(|&&(p, _)| p <= at) {
                osc.advance(p - pos);
                pos = p;
                osc.bend(v);
                bend += 1;
            }
            osc.advance(at.saturating_sub(pos));
            self.active.push(Sounding { index, osc, bend });
        }
        self.active.retain_mut(|s| {
            let t = &self.notes[s.index];
            let mut pos = at.max(t.start);
            let end = t.end.min(stop);
            let changes = &self.channels[t.channel].bends;
            while let Some(&(p, v)) = changes.get(s.bend).filter(|&&(p, _)| p < end) {
                s.osc.render(&mut out[pos - at..p - at], t.end - pos);
                s.osc.bend(v);
                s.bend += 1;
                pos = p;
            }
            s.osc.render(&mut out[pos - at..end - at], t.end - pos);
            end < t.end
        });
        self.cursor = Some(stop);
    }
}

include!("midi/osc.rs");
#[cfg(feature = "desktop")]
pub fn preview(v: Voice, key: u8, velocity: u8) -> Vec<Frame> {
    let mut out = vec![[0.; 2]; 12000];
    Osc::new(v, key, velocity).render(&mut out, 12000);
    out
}
pub fn is_midi(p: &Path) -> bool {
    score::accepts(p)
        || p.extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("mid") || v.eq_ignore_ascii_case("midi"))
}
impl Mix {
    pub fn midi_track(&mut self, name: &str) -> Result<()> {
        self.append(name, Source::Midi(Part::empty(self.grid)), None)
    }
    pub fn import_midi(&mut self, path: &Path) -> Result<()> {
        let (g, parts) = if score::accepts(path) {
            score::read(path)?
        } else {
            smf::read(path)?
        };
        if self.nodes.is_empty() {
            self.grid = g;
            for (_, part) in &parts {
                if part.validate(g)? > MAX_FRAMES {
                    self.enable_disk();
                }
            }
        }
        ensure!(
            parts.len() + self.nodes.len() <= crate::mix::MAX_NODES,
            "Too many tracks"
        );
        for (name, p) in parts {
            p.validate(self.grid)?;
            self.append(&name, Source::Midi(p), None)?;
        }
        Ok(())
    }
    pub fn overdub_file(&mut self, id: &str, path: &Path) -> Result<()> {
        let (_, parts) = smf::read(path)?;
        let node = self
            .nodes
            .iter_mut()
            .find(|n| n.id == id)
            .context("missing track")?;
        let Source::Midi(part) = &mut node.source else {
            bail!("not a MIDI track")
        };
        let mut next = part.clone();
        for (_, layer) in parts {
            next = next.overdub(layer, self.grid)?;
        }
        *part = next;
        Ok(())
    }
    pub fn write_midi(&self, path: &Path) -> Result<()> {
        smf::write(self, path)
    }
    pub fn edit_midi(&mut self, id: &str, args: &[&str]) -> Result<()> {
        let node = self
            .nodes
            .iter_mut()
            .find(|n| n.id == id)
            .context("missing track")?;
        let Source::Midi(part) = &mut node.source else {
            bail!("not a MIDI track")
        };
        part.validate(self.grid)?;
        let mut next = part.clone();
        next.edit(self.grid, args)?;
        *part = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn program_changes_are_per_channel_and_only_apply_to_new_notes() -> Result<()> {
        let g = Grid::default();
        let mut part = Part::empty(g);
        part.length = 960;
        for (at, channel) in [(0, 0), (240, 1), (480, 0)] {
            part.notes.push(Note {
                at,
                channel,
                key: 60,
                velocity: 64,
                len: 480,
            });
        }
        part.edit(g, &["program", "0", "0", "35"])?;
        part.edit(g, &["program", "240", "0", "90"])?;
        assert!(
            part.clone()
                .edit(g, &["program", "500", "0", "128"])
                .is_err()
        );
        let s = part.sequence(g)?;
        assert_eq!(
            s.notes.iter().map(|n| n.initial.voice).collect::<Vec<_>>(),
            [Voice::Bass, Voice::Keys, Voice::Pad]
        );
        let mut mix = Mix::empty();
        mix.append("Part", Source::Midi(part.clone()), None)?;
        let d = tempfile::tempdir()?;
        let p = d.path().join("ports.mid");
        mix.write_midi(&p)?;
        let (_, parts) = smf::read(&p)?;
        assert_eq!(parts[0].1.render(g)?, part.render(g)?);
        Ok(())
    }
    #[test]
    fn pedal_stops_at_release_or_retrigger_and_stays_on_channel() -> Result<()> {
        let g = Grid::default();
        let mut p = Part::empty(g);
        p.length = 960;
        p.edit(g, &["add", "0", "100", "69", "100"])?;
        let dry = p.render(g)?;
        p.edit(g, &["pedal", "20", "1", "127"])?;
        assert_eq!(dry, p.render(g)?);
        p.edit(g, &["pedal", "10", "0", "64"])?;
        p.edit(g, &["pedal", "300", "0", "127"])?;
        p.edit(g, &["pedal", "700", "0", "63"])?;
        p.edit(g, &["add", "500", "40", "69", "100"])?;
        let sustained = p.render(g)?;
        let mut expected = Part::empty(g);
        expected.length = 960;
        expected.edit(g, &["add", "0", "500", "69", "100"])?;
        expected.edit(g, &["add", "500", "200", "69", "100"])?;
        assert_eq!(sustained, expected.render(g)?);
        Ok(())
    }
    #[test]
    fn bend_has_continuous_phase_and_fixed_two_semitone_range() -> Result<()> {
        let mut osc = Osc::new(Voice::Keys, 69, 100);
        for b in [-8192, -4096, 0, 4096, 8191] {
            osc.bend(b);
            let ratio = osc.step as f64 / Osc::base(69) as f64;
            assert!((ratio - 2f64.powf(f64::from(b) / 49152.)).abs() < 1e-8);
        }
        let g = Grid::default();
        let mut p = Part::empty(g);
        p.length = 960;
        p.edit(g, &["add", "0", "960", "69", "100"])?;
        let dry = p.render(g)?;
        p.edit(g, &["bend", "100", "1", "-8192"])?;
        p.edit(g, &["bend", "350", "0", "8191"])?;
        p.edit(g, &["bend", "650", "0", "0"])?;
        let bent = p.render(g)?;
        let edge = frame(g, 350);
        assert_eq!(bent[..=edge], dry[..=edge]);
        assert_ne!(bent[edge + 1..], dry[edge + 1..]);
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn dense_pitch_capture_is_reopenable() -> Result<()> {
    let mut mix = Mix::empty();
    mix.midi_track("Keys")?;
    let Source::Midi(p) = &mut mix.nodes[0].source else {
        unreachable!()
    };
    p.length = CONTROL_LIMIT;
    p.controls = (0..CONTROL_LIMIT)
        .map(|at| Point {
            at,
            channel: 0,
            value: Change::Bend((at % 16384) as i16 - 8192),
        })
        .collect();
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("dense.json");
    assert!(serde_json::to_vec_pretty(&mix)?.len() > 4 * 1024 * 1024);
    mix.publish_new(&path)?;
    assert_eq!(Mix::read(&path)?.document()?, mix.document()?);
    Ok(())
}
