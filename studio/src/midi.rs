//! Editable notes in musical time. All sample buffers are built outside SDL callbacks.
mod smf;
use crate::{
    audio::{Frame, MAX_FRAMES},
    host::RATE,
    mix::{Mix, Source, grid::Grid},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

pub const PPQ: usize = 960;
pub const LIMIT: usize = 16384;
pub fn bar(g: Grid) -> usize {
    4 * PPQ * g.beats as usize / g.unit as usize
}
pub fn frame(g: Grid, t: usize) -> usize {
    let rate = g.bpm as u64 * PPQ as u64;
    ((t as u64 * RATE as u64 * 60 + rate / 2) / rate) as usize
}
#[cfg(feature = "desktop")]
pub fn tick(g: Grid, f: usize) -> usize {
    let rate = RATE as usize * 60;
    (f * PPQ * g.bpm as usize + rate / 2) / rate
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub voice: Voice,
    pub length: usize,
    pub notes: Vec<Note>,
}
impl Part {
    pub fn empty(g: Grid) -> Self {
        Self {
            voice: Voice::Keys,
            length: 4 * bar(g),
            notes: vec![],
        }
    }
    pub fn validate(&self, g: Grid) -> Result<usize> {
        ensure!(
            self.length > 0 && self.length <= 2_000 * PPQ && self.notes.len() <= LIMIT,
            "Invalid MIDI length or note count"
        );
        let frames = frame(g, self.length);
        ensure!(frames <= MAX_FRAMES, "MIDI exceeds five minutes");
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
                let step = 4 * PPQ / g.unit as usize / g.snap as usize;
                for n in &mut self.notes {
                    n.at = (n.at + step / 2) / step * step;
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
        let mut audio = vec![[0.; 2]; self.validate(g)?];
        for n in &self.notes {
            tone(
                &mut audio[frame(g, n.at)..frame(g, n.end())],
                self.voice,
                n.key,
                n.velocity,
            );
        }
        Ok(audio)
    }
}

// Integer phase increments for MIDI 0..11, shifted by octave. Use the high
// bits of a 48-bit accumulator so pitch is independent of callback size.
fn tone(out: &mut [Frame], voice: Voice, key: u8, velocity: u8) {
    const STEPS: [u64; 12] = [
        47943391862,
        50794254296,
        53814637832,
        57014622720,
        60404888610,
        63996750201,
        67802194997,
        71833923316,
        76105390677,
        80630852704,
        85425412706,
        90505072083,
    ];
    let step = STEPS[(key % 12) as usize] << (key / 12);
    let mut phase = 0u64;
    let len = out.len();
    let (attack, release, decay) = match voice {
        Voice::Keys => (170, 3000, 18500.),
        Voice::Bass => (85, 1900, 46000.),
        Voice::Pad => (4800, 7200, 135000.),
    };
    let gain = 0.21 * velocity as f32 / 127.;
    // A smooth periodic cubic, with harmonics below Nyquist.
    let wave = |phase: u64| {
        let x = ((phase >> 25) & 0x7fffff) as f32 * (1. / 4194304.) - 1.;
        x * (x * x - 1.) * 2.59
    };
    for (i, pair) in out.iter_mut().enumerate() {
        let env =
            (i as f32 / attack as f32).min(1.) * ((len - 1 - i) as f32 / release as f32).min(1.);
        let level = gain * env / (1. + i as f32 / decay);
        let fundamental = wave(phase);
        let extra = if key > 107 {
            0.
        } else {
            match voice {
                Voice::Keys => 0.32 * wave(phase.wrapping_mul(3)) / (1. + i as f32 / 4600.),
                Voice::Bass => 0.45 * wave(phase.wrapping_mul(2)),
                Voice::Pad => 0.36 * wave(phase.wrapping_add(phase / 350)),
            }
        };
        let sample = (fundamental + extra) * level;
        pair[0] += sample;
        pair[1] += sample;
        phase = phase.wrapping_add(step);
    }
}
#[cfg(feature = "desktop")]
pub fn preview(v: Voice, key: u8, velocity: u8) -> Vec<Frame> {
    let mut out = vec![[0.; 2]; 12000];
    tone(&mut out, v, key, velocity);
    out
}
pub fn is_midi(p: &Path) -> bool {
    p.extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("mid") || v.eq_ignore_ascii_case("midi"))
}
impl Mix {
    pub fn midi_track(&mut self, name: &str) -> Result<()> {
        self.append(name, Source::Midi(Part::empty(self.grid)), None)
    }
    pub fn import_midi(&mut self, path: &Path) -> Result<()> {
        let (g, parts) = smf::read(path)?;
        if self.nodes.is_empty() {
            self.grid = g;
        }
        ensure!(parts.len() + self.nodes.len() <= 64, "Too many tracks");
        for (name, p) in parts {
            p.validate(self.grid)?;
            self.append(&name, Source::Midi(p), None)?;
        }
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
