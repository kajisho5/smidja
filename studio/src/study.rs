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
pub mod extension;
mod mcp;
pub mod mixer;
pub mod scan;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Patch {
    node: String,
    first: usize,
    last: usize,
    operation: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    following: Vec<Vec<String>>,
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
struct Preview {
    info: Value,
    pcm: [Vec<audio::Frame>; 2],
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
        let offset = m.grid.bar_start(first - 1);
        let end = m.grid.bar_start(last);
        ensure!(m.grid.bar_start(last - 1) < source.length, "outside track");
        let (beats, unit) = m.grid.meter(offset);
        let mut grid = Grid {
            bpm: m.grid.tempo(offset),
            beats,
            unit,
            meters: Default::default(),
            changes: Default::default(),
            ..m.grid
        };
        for c in m.grid.meters.points() {
            let t = c.tick as usize;
            if offset < t && t < end {
                grid.set_meter(t - offset, c.beats, c.unit)?;
            }
        }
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
    fn preview(&self, out: &Path, op: &[&str]) -> Result<Preview> {
        self.recipe(out, &[op.iter().map(|v| v.to_string()).collect()])
    }
    fn recipe(&self, out: &Path, ops: &[Vec<String>]) -> Result<Preview> {
        let part = self.simulate(ops)?;
        let (op, following) = ops.split_first().context("empty recipe")?;
        ensure!(
            part.length == self.part.length && part != self.part,
            "unchanged or outside selection"
        );
        let result = self.replace(&part.notes)?;
        let patch = Patch {
            node: self.node.to_owned(),
            first: self.first,
            last: self.last,
            operation: op.clone(),
            following: following.to_vec(),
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
        save(out, "recipe.json", &ops)?;
        preview_page(out, &patch)?;
        Ok(Preview { info, pcm: [a, b] })
    }
    // Recipes are data. No path, scripting, network or plugin access.
    fn simulate(&self, ops: &[Vec<String>]) -> Result<Part> {
        ensure!((1..=16).contains(&ops.len()), "use 1..16 score operations");
        let mut part = self.part.clone();
        for row in ops {
            let args: Vec<_> = row.iter().map(String::as_str).collect();
            ensure!(
                matches!(
                    args.first(),
                    Some(&("add" | "set" | "delete" | "quantize" | "transpose"))
                ),
                "unsupported recipe operation"
            );
            ensure!(
                args.len() <= 6
                    && args[1..]
                        .iter()
                        .all(|s| s.len() <= 16 && s.parse::<i32>().is_ok()),
                "invalid recipe argument"
            );
            part.edit(self.grid, &args)?;
            ensure!(
                part.length == self.part.length,
                "recipe outside allowed bars"
            );
        }
        Ok(part)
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
        grid.meters = Default::default();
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
            if grid.meter(start) != (self.grid.beats, self.grid.unit) {
                grid.set_meter(start, self.grid.beats, self.grid.unit)?;
            }
            for p in self.grid.meters.points() {
                grid.set_meter(start + p.tick as usize, p.beats, p.unit)?;
            }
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
    let initial = if reverse { &updated } else { m };
    let allowed = Section::new(initial, &patch.node, patch.first, patch.last)?;
    let mut ops = vec![patch.operation];
    ops.extend(patch.following);
    ensure!(
        allowed.simulate(&ops)?.notes == patch.new,
        "proposal operations do not match changes"
    );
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
            println!("{}", section.preview(out, args)?.info);
            Ok(())
        }
        ("score-recipe", [file]) => {
            let ops: Vec<Vec<String>> =
                serde_json::from_slice(&project::read_file(Path::new(file), 8192)?)?;
            println!("{}", section.recipe(out, &ops)?.info);
            Ok(())
        }
        ("score-extension", _) => extension::run(&section, out, args),
        ("score-mcp", [] | ["--audio"] | ["--drafts"] | ["--audio", "--drafts"]) => mcp::serve(
            &section,
            out,
            args.contains(&"--audio"),
            args.contains(&"--drafts"),
        ),
        _ => bail!("invalid score command"),
    }
}

fn matched(out: &Path, a: &mut [audio::Frame], b: &mut [audio::Frame]) -> Result<Value> {
    audition(out, a, b, true)
}
fn audition(
    out: &Path,
    a: &mut [audio::Frame],
    b: &mut [audio::Frame],
    match_level: bool,
) -> Result<Value> {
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
    if match_level && left > 0. && right > 0. {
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
    let info = json!({"before_rms":left,"after_rms":right,"preview_gains":gains,"matched":match_level && left>0. && right>0.,"frames":a.len(),"method":if match_level {"RMS"} else {"common peak"}});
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

// Only validated decimal arguments and fixed operation names are displayed.
// Do not expose the project path or the track name in the preview.
fn preview_page(dir: &Path, p: &Patch) -> Result<()> {
    let mut rows = String::new();
    for step in std::iter::once(&p.operation).chain(&p.following) {
        let name = match step[0].as_str() {
            "transpose" => "移調",
            "quantize" => "タイミングをそろえる",
            "set" => "音符を変更",
            "delete" => "音符を削除",
            "add" => "音符を追加",
            _ => bail!("invalid step"),
        };
        rows.push_str(&format!(
            "<li>{name} <code lang=\"en\">{}</code></li>",
            step.join(" ")
        ));
    }
    let page = format!(
        r#"<!doctype html><html lang="ja"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; media-src 'self' file:">
<title>変更の試聴 · SMIDJA</title><style>
body{{margin:auto;max-width:42rem;padding:2rem 5vw;color:#f3f5f6;background:#121619;font:1.1rem/1.6 system-ui,sans-serif;color-scheme:dark;overflow-wrap:anywhere}}
h1{{font-size:clamp(1.7rem,6vw,2.6rem)}}h2{{font-size:1.3rem}}section{{margin:1.5rem 0;border-top:1px solid #455159}}a{{color:#a7f0d3;display:block;padding:.85rem 0;min-height:24px}}audio{{width:100%;min-height:54px}}:focus-visible{{outline:4px solid #ffca75;outline-offset:3px}}code{{display:block;color:#c9d7e0}}
</style><header>SMIDJA　/　<span lang="en">Score preview</span></header>
<main><h1>第{}〜{}小節の変更案</h1><p>元の曲は変更されていません。<span lang="en">Preview only. Original unchanged.</span></p>
<section><h2 id="a">変更前　<span lang="en">Before</span> · {}音</h2><audio aria-labelledby="a" controls preload="metadata" src="before.wav"></audio><a href="before.wav">変更前を開く / Open original</a></section>
<section><h2 id="b">変更後　<span lang="en">After</span> · {}音</h2><audio aria-labelledby="b" controls preload="metadata" src="after.wav"></audio><a href="after.wav">変更後を開く / Open preview</a></section>
<section><h2>操作の順番　<span lang="en">Steps</span></h2><ol>{rows}</ol>
<a download href="patch.json">変更案を保存 / Download patch</a><a download href="recipe.json">手順を保存 / Download steps</a>
<p>SMIDJAで元の曲を開き、patch.jsonをドロップ。Zで取り消し、Sで別名保存。</p><p lang="en">Drop patch.json on the open session. Z undoes the edit. S saves a copy.</p></section></main></html>"#,
        p.first,
        p.last,
        p.old.len(),
        p.new.len()
    );
    project::publish(&dir.join("index.html"), false, |f| {
        Ok(f.write_all(page.as_bytes())?)
    })
}
