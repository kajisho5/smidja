//! Project a single, explicitly authorized range into a standalone part.
//! Neither a practice session nor an AI preview loads native plug-ins.
use crate::{
    audio,
    host::RATE,
    midi::{self, Note, Part},
    mix::{Mix, Source, grid::Grid},
    project,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufWriter, Write},
    path::Path,
};
mod mcp;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Patch {
    node: String,
    first: usize,
    last: usize,
    operation: Vec<String>,
    before: String,
    after: String,
    old: Vec<Note>,
    new: Vec<Note>,
}

fn digest(m: &Mix) -> Result<String> {
    Ok(project::hash(&m.document()?))
}
fn track<'a>(m: &'a Mix, id: &str) -> Result<&'a Part> {
    let node = m
        .nodes
        .iter()
        .find(|n| n.id == id)
        .context("unknown track")?;
    let Source::Midi(p) = &node.source else {
        bail!("select a MIDI track")
    };
    p.validate(m.grid)?;
    Ok(p)
}
struct Section<'a> {
    project: &'a Mix,
    node: &'a str,
    first: usize,
    last: usize,
    offset: usize,
    part: Part,
    grid: Grid,
}
impl<'a> Section<'a> {
    fn new(m: &'a Mix, id: &'a str, first: usize, last: usize) -> Result<Self> {
        ensure!(
            first > 0 && first <= last && last <= 288000 && last - first < 16,
            "select 1 to 16 bars"
        );
        let source = track(m, id)?;
        let bar = midi::bar(m.grid);
        let offset = (first - 1) * bar;
        let end = last * bar;
        ensure!(
            offset < source.length && end <= source.length.next_multiple_of(bar),
            "outside track"
        );
        let mut grid = Grid {
            bpm: m.grid.tempo(offset),
            changes: Default::default(),
            ..m.grid
        };
        for c in m.grid.changes.points() {
            let t = c.tick as usize;
            if offset < t && t < end {
                grid.set(t - offset, Some(c.bpm))?;
            }
        }
        let mut part = Part::empty(grid);
        part.voice = source.voice;
        part.length = source.length.min(end) - offset;
        ensure!(
            grid.frame(part.length) <= 60 * RATE as usize,
            "select up to 60 seconds"
        );
        // Only expose notes wholly inside the grant. Do not leak earlier
        // controller state, track IDs, routes, paths or neighboring parts.
        for n in &source.notes {
            if offset <= n.at && n.end() <= end {
                part.notes.push(Note {
                    at: n.at - offset,
                    ..*n
                });
            }
        }
        for p in &source.controls {
            if (offset..end).contains(&p.at) {
                part.controls.push(midi::Point {
                    at: p.at - offset,
                    ..*p
                });
            }
        }
        part.validate(grid)?;
        Ok(Self {
            project: m,
            node: id,
            first,
            last,
            offset,
            part,
            grid,
        })
    }
    fn replace(&self, notes: &[Note]) -> Result<Mix> {
        let mut copy = self.project.clone();
        let node = copy.nodes.iter_mut().find(|n| n.id == self.node).unwrap();
        let Source::Midi(p) = &mut node.source else {
            bail!("not MIDI")
        };
        let end = self.offset + self.part.length;
        p.notes.retain(|n| n.at < self.offset || n.end() > end);
        for n in notes {
            ensure!(n.end() <= self.part.length, "note outside permitted bars");
            p.notes.push(Note {
                at: n.at + self.offset,
                ..*n
            });
        }
        // Keep the exact original ordering of notes outside the grant.
        p.notes.sort_by_key(|n| n.at);
        p.validate(copy.grid)?;
        Ok(copy)
    }
    fn preview(&self, out: &Path, op: &[&str]) -> Result<Value> {
        ensure!(
            matches!(
                op.first(),
                Some(&("add" | "set" | "delete" | "quantize" | "transpose"))
            ),
            "use add, set, delete, quantize or transpose"
        );
        ensure!(
            op.len() <= 6 && op.iter().all(|s| s.len() <= 16),
            "invalid request"
        );
        let mut part = self.part.clone();
        part.edit(self.grid, op)?;
        ensure!(
            part.length == self.part.length && part != self.part,
            "unchanged or outside selection"
        );
        let result = self.replace(&part.notes)?;
        let patch = Patch {
            node: self.node.to_owned(),
            first: self.first,
            last: self.last,
            operation: op.iter().map(|s| s.to_string()).collect(),
            before: digest(self.project)?,
            after: digest(&result)?,
            old: self.part.notes.clone(),
            new: part.notes.clone(),
        };
        let undo = Section::new(&result, self.node, self.first, self.last)?.replace(&patch.old)?;
        ensure!(
            digest(&undo)? == patch.before,
            "cannot guarantee exact undo"
        );
        let mut a = self.part.render(self.grid)?;
        let mut b = part.render(self.grid)?;
        let info = matched(out, &mut a, &mut b)?;
        save(out, "patch.json", &patch)?;
        Ok(info)
    }
    fn practice(&self, out: &Path, memo: &str) -> Result<()> {
        ensure!(
            !memo.trim().is_empty() && memo.len() <= 1024,
            "enter a short practice note"
        );
        ensure!(
            !self.part.notes.is_empty(),
            "no complete notes in these bars"
        );
        let mut grid = self.grid;
        grid.changes = Default::default();
        let mut part = Part::empty(grid);
        part.voice = self.part.voice;
        let len = self.part.length;
        part.length = 3 * len;
        let mut steps = vec![];
        for (pass, pct) in [70, 85, 100].into_iter().enumerate() {
            let start = len * pass;
            let tempo = |b: u16| ((b * pct + 50) / 100).max(20);
            let bpm = tempo(self.grid.bpm);
            grid.set(start, Some(bpm))?;
            steps.push(json!({"tick":start,"bpm":bpm,"percent":pct}));
            for c in self.grid.changes.points() {
                grid.set(start + c.tick as usize, Some(tempo(c.bpm)))?;
            }
            for n in &self.part.notes {
                part.notes.push(Note {
                    at: start + n.at,
                    ..*n
                });
            }
            for p in &self.part.controls {
                if p.at < len {
                    part.controls.push(midi::Point {
                        at: start + p.at,
                        ..*p
                    });
                }
            }
            for channel in 0..16 {
                let affected = |kind: fn(midi::Change) -> bool| {
                    self.part
                        .controls
                        .iter()
                        .any(|p| p.channel == channel && kind(p.value))
                };
                for value in [midi::Change::Pedal(0), midi::Change::Bend(0)] {
                    if match value {
                        midi::Change::Pedal(_) => affected(|v| matches!(v, midi::Change::Pedal(_))),
                        _ => affected(|v| matches!(v, midi::Change::Bend(_))),
                    } {
                        part.controls.push(midi::Point {
                            at: start + len,
                            channel,
                            value,
                        });
                    }
                }
            }
        }
        let pcm = part.render(grid)?;
        let mut exercise = Mix::empty();
        exercise.grid = grid;
        exercise.midi_track("Practice")?;
        exercise.nodes[0].source = Source::Midi(part);
        fs::create_dir(out)?;
        exercise.publish_new(&out.join("practice.json"))?;
        exercise.write_midi(&out.join("practice.mid"))?;
        wav(out, "practice.wav", &pcm)?;
        save(
            out,
            "lesson.json",
            &json!({"memo":memo,"bars":[self.first,self.last],"steps":steps,"source_sha256":digest(self.project)?}),
        )
    }
}
fn save(dir: &Path, name: &str, doc: &impl Serialize) -> Result<()> {
    project::publish(&dir.join(name), false, |f| {
        Ok(serde_json::to_writer_pretty(f, doc)?)
    })
}
fn wav(dir: &Path, name: &str, data: &[audio::Frame]) -> Result<()> {
    project::publish(&dir.join(name), false, |f| {
        audio::encode(BufWriter::new(f), data)
    })
}
pub fn apply(src: &Path, file: &Path, dest: &Path, reverse: bool) -> Result<()> {
    let m = Mix::read(src)?;
    let (updated, _) = candidate(&m, file, reverse)?;
    m.save_copy(src, dest, &updated)
}
#[cfg(feature = "desktop")]
pub fn is_patch(file: &str) -> bool {
    Path::new(file)
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == "patch.json" || n.ends_with(".patch.json"))
}
pub fn candidate(m: &Mix, file: &Path, reverse: bool) -> Result<(Mix, usize)> {
    let patch: Patch = serde_json::from_slice(&project::read_file(file, 8 * 1024 * 1024)?)?;
    let (old, new, before, after) = if reverse {
        (&patch.new, &patch.old, &patch.after, &patch.before)
    } else {
        (&patch.old, &patch.new, &patch.before, &patch.after)
    };
    ensure!(&digest(m)? == before, "stale proposal");
    let range = Section::new(m, &patch.node, patch.first, patch.last)?;
    ensure!(&range.part.notes == old, "selection changed");
    let updated = range.replace(new)?;
    ensure!(&digest(&updated)? == after, "invalid proposal");
    let row = m
        .nodes
        .iter()
        .position(|n| n.id == patch.node)
        .context("missing MIDI track")?;
    Ok((updated, row))
}
pub fn run(
    op: &str,
    src: &Path,
    id: &str,
    first: usize,
    last: usize,
    out: &Path,
    args: &[&str],
) -> Result<()> {
    let m = Mix::read(src)?;
    let section = Section::new(&m, id, first, last)?;
    match (op, args) {
        ("practice", [memo]) => section.practice(out, memo),
        ("score-preview", _) => {
            println!("{}", section.preview(out, args)?);
            Ok(())
        }
        ("score-mcp", []) => mcp::serve(&section, out),
        _ => bail!("invalid score command"),
    }
}

fn matched(out: &Path, a: &mut [audio::Frame], b: &mut [audio::Frame]) -> Result<Value> {
    let rms = |p: &[audio::Frame]| {
        (p.as_flattened()
            .iter()
            .map(|&x| f64::from(x).powi(2))
            .sum::<f64>()
            / (2 * p.len()) as f64)
            .sqrt()
    };
    let (left, right) = (rms(a), rms(b));
    let mut gains = [1., 1.];
    if left > 0. && right > 0. {
        let target = left.min(right);
        gains = [target / left, target / right];
    }
    let peak = a
        .as_flattened()
        .iter()
        .chain(b.as_flattened())
        .map(|x| x.abs())
        .fold(1., f32::max);
    for (pcm, gain) in [a.iter_mut(), b.iter_mut()].into_iter().zip(&mut gains) {
        *gain /= f64::from(peak);
        for x in pcm.flatten() {
            *x *= *gain as f32;
        }
    }
    let info = json!({"before_rms":left,"after_rms":right,"preview_gains":gains,"matched":left>0. && right>0.,"frames":a.len(),"method":"RMS"});
    fs::create_dir(out)?;
    wav(out, "before.wav", a)?;
    wav(out, "after.wav", b)?;
    save(out, "levels.json", &info)?;
    Ok(info)
}

/// Check every frame, but keep only the authorized listening window in memory.
/// Decisions are separate so that the user can audition before signing off.
pub fn review(a: &Path, b: &Path, start: usize, end: usize, out: &Path) -> Result<()> {
    ensure!(
        start < end && end - start <= RATE as usize * 60,
        "select 1 frame to 60 seconds"
    );
    let diff = project::compare(a, b, start..end)?;
    let read = |path: &Path| crate::disk::Source::media(path)?.read(start, end - start);
    let mut left = read(a)?;
    let mut right = read(b)?;
    matched(out, &mut left, &mut right)?;
    save(
        out,
        "review.json",
        &json!({"allowed":[start,end],"comparison":diff,"previews":fingerprints(out)?}),
    )?;
    ensure!(diff.passed, "protected audio changed, see review.json");
    Ok(())
}
fn fingerprints(dir: &Path) -> Result<Vec<String>> {
    ["before.wav", "after.wav", "levels.json"]
        .iter()
        .map(|name| {
            Ok(project::hash(&project::read_file(
                &dir.join(name),
                24 * 1024 * 1024,
            )?))
        })
        .collect()
}
pub fn decide(dir: &Path, decision: &str, reason: &str) -> Result<()> {
    ensure!(
        matches!(decision, "accept" | "reject")
            && !reason.trim().is_empty()
            && reason.len() <= 1024,
        "use accept or reject with a reason"
    );
    let data = project::read_file(&dir.join("review.json"), 16384)?;
    let doc: Value = serde_json::from_slice(&data)?;
    ensure!(
        doc["previews"] == json!(fingerprints(dir)?),
        "preview changed"
    );
    ensure!(
        decision == "reject" || doc["comparison"]["passed"] == true,
        "protected audio changed"
    );
    save(
        dir,
        "decision.json",
        &json!({"decision":decision,"reason":reason,"review_sha256":project::hash(&data)}),
    )
}
