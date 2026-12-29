//! A deliberately small, loss-detecting RPP interchange for 48 kHz stems.
//! A project cannot request native code or resolve external/absolute paths.
use crate::{
    host::RATE,
    mix::{Mix, Source, arrange::Clip},
    project,
};
use anyhow::{Context, Result, bail, ensure};
use std::{
    fmt::Write as _,
    io::Write,
    path::{Component, Path},
};

fn seconds(frame: usize) -> f64 {
    frame as f64 / f64::from(RATE)
}

pub fn export(src: &Path, out: &Path) -> Result<()> {
    let mix = Mix::read(src)?;
    mix.check(src)?;
    let parent = |p: &Path| {
        p.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .canonicalize()
    };
    ensure!(
        parent(src)? == parent(out)?,
        "keep RPP beside the WAV assets"
    );
    let g = mix.grid;
    ensure!(
        g.changes.empty() && g.meters.empty(),
        "tempo markers need a tempo envelope"
    );
    let mut text = format!(
        "<REAPER_PROJECT 0.1 \"7.0/linux-x86_64\" 0\n  SAMPLERATE 48000 1 0\n  TEMPO {} {} {}\n",
        g.bpm, g.beats, g.unit
    );
    let mut events = Vec::new();
    for c in &mix.cues {
        ensure!(
            !c.name.contains('"') && !c.name.trim_start().starts_with('!'),
            "unsupported RPP cue name"
        );
        events.push((
            c.at,
            1,
            format!(
                "  MARKER {} {:.12} \"{}\" {} 0 1 B",
                c.id,
                seconds(c.at),
                c.name,
                u8::from(c.end.is_some())
            ),
        ));
        if let Some(end) = c.end {
            events.push((
                end,
                0,
                format!("  MARKER {} {:.12} \"\" 1", c.id, seconds(end)),
            ));
        }
    }
    events.sort();
    for (_, _, line) in events {
        writeln!(text, "{line}")?;
    }
    for n in &mix.nodes {
        let Source::Audio { sha256, frames } = &n.source else {
            bail!("{}: render MIDI, buses and projects to WAV first", n.id)
        };
        ensure!(
            n.output.as_deref() == Some("master") && n.sends.is_empty() && n.sidechain.is_none(),
            "{}: unsupported routing",
            n.id
        );
        ensure!(
            n.insert.is_none() && n.after.is_empty() && n.trim.is_empty() && !n.bypass_original,
            "{}: render FX and automation first",
            n.id
        );
        ensure!(
            n.arrangement.pan == 0.,
            "{}: consolidate pan before export",
            n.id
        );
        crate::mix::multitrack::file_source(src, sha256, *frames, true)?;
        let clips = n.clips(src)?;
        ensure!(!clips.is_empty(), "{}: empty track", n.id);
        writeln!(
            text,
            "  <TRACK\n    NAME \"{}\"\n    VOLPAN {} 0 -1 -1 1\n    MUTESOLO {} 0 0",
            n.id,
            n.level,
            u8::from(n.arrangement.mute)
        )?;
        let mut checked = std::collections::BTreeSet::new();
        for c in clips {
            let asset = c.asset.unwrap_or(n.asset()?);
            let sha256 = asset.key();
            if c.asset.is_some() && checked.insert(asset) {
                crate::mix::multitrack::file_source(src, &sha256, asset.frames, true)?;
            }
            ensure!(!c.reverse, "print reversed items before export");
            ensure!(
                c.fade_in == 0 && c.fade_out == 0 && c.cross_in == 0,
                "{}: render fades before export",
                n.id
            );
            writeln!(
                text,
                "    <ITEM\n      POSITION {:.12}\n      LENGTH {:.12}\n      LOOP 0\n      FADEIN 1 0 0 1 0 0 0\n      FADEOUT 1 0 0 1 0 0 0\n      MUTE {} 0\n      VOLPAN {} 0 1 -1\n      SOFFS {:.12}\n      <SOURCE WAVE\n        FILE \"asset-{sha256}.wav\"\n      >\n    >",
                seconds(c.start),
                seconds(c.frames),
                u8::from(c.mute),
                c.gain.unwrap_or(1.),
                seconds(c.offset)
            )?;
        }
        writeln!(text, "  >")?;
    }
    text.push_str(">\n");
    project::publish(out, false, |f| Ok(f.write_all(text.as_bytes())?))
}

fn frames(v: &str) -> Result<usize> {
    let x = v.parse::<f64>()? * f64::from(RATE);
    ensure!(
        (0.0..=crate::mix::multitrack::LIMIT as f64).contains(&x),
        "invalid RPP time"
    );
    Ok(x.round() as usize)
}
fn quoted(s: &str) -> Result<&str> {
    s.strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .filter(|v| !v.contains('"'))
        .context("use a double-quoted name")
}
#[derive(Default)]
struct Stem {
    name: String,
    files: Vec<String>,
    level: Option<f32>,
    mute: bool,
    clips: Vec<Clip>,
}
// A REAPER save adds UI, recording and export settings. Only skip known
// non-playback fields, or exact neutral values. Never skip an FX or
// automation block just because it appears in a re-saved project.
fn metadata(depth: usize, key: &str, line: &str) -> bool {
    match depth {
        1 => {
            matches!(
                key,
                "RIPPLE"
                    | "GROUPOVERRIDE"
                    | "AUTOXFADE"
                    | "ENVATTACH"
                    | "POOLEDENVATTACH"
                    | "TCPUIFLAGS"
                    | "MIXERUIFLAGS"
                    | "PEAKGAIN"
                    | "PROJOFFS"
                    | "GRID"
                    | "TIMEMODE"
                    | "CURSOR"
                    | "ZOOM"
                    | "VZOOMEX"
                    | "USE_REC_CFG"
                    | "RECMODE"
                    | "SMPTESYNC"
                    | "LOOP"
                    | "LOOPGRAN"
                    | "RECORD_PATH"
                    | "RENDER_FILE"
                    | "RENDER_PATTERN"
                    | "RENDER_FMT"
                    | "RENDER_1X"
                    | "RENDER_RANGE"
                    | "RENDER_RESAMPLE"
                    | "RENDER_ADDTOPROJ"
                    | "RENDER_STEMS"
                    | "RENDER_DITHER"
                    | "RENDER_TRIM"
                    | "TIMELOCKMODE"
                    | "TEMPOENVLOCKMODE"
                    | "DEFPITCHMODE"
                    | "TAKELANE"
                    | "LOCK"
                    | "SELECTION"
                    | "SELECTION2"
                    | "MASTERTRACKHEIGHT"
                    | "MASTERPEAKCOL"
                    | "MASTERTRACKVIEW"
                    | "MASTER_TRACKID"
                    | "MASTER_SEL"
                    | "RULERHEIGHT"
                    | "RULERLANE"
            ) || matches!(
                line,
                "FEEDBACK 0"
                    | "PANLAW 1"
                    | "MAXPROJLEN 0 0"
                    | "ITEMMIX 1"
                    | "GLOBAL_AUTO -1"
                    | "PLAYRATE 1 0 0.25 4"
                    | "MASTERAUTOMODE 0"
                    | "MASTERMUTESOLO 0"
                    | "MASTERHWOUT 0 0 1 0 0 0 0 -1"
                    | "MASTER_NCH 2 2"
                    | "MASTER_VOLUME 1 0 -1 -1 1"
                    | "MASTER_FX 1"
            )
        }
        2 => {
            matches!(
                key,
                "PEAKCOL"
                    | "BEAT"
                    | "BUSCOMP"
                    | "SHOWINMIX"
                    | "SEL"
                    | "REC"
                    | "TRACKHEIGHT"
                    | "INQ"
                    | "TRACKID"
                    | "PERF"
            ) || matches!(
                line,
                "AUTOMODE 0"
                    | "IPHASE 0"
                    | "PLAYOFFS 0 1"
                    | "ISBUS 0 0"
                    | "LANEREC -1 -1 -1 0"
                    | "NCHAN 2"
                    | "FX 1"
                    | "MIDIOUT -1 -1"
                    | "MAINSEND 1 0"
            )
        }
        3 => {
            matches!(key, "SNAPOFFS" | "SEL" | "IGUID" | "IID" | "NAME" | "GUID")
                || matches!(
                    line,
                    "ALLTAKES 0" | "PLAYRATE 1 1 0 -1 0 0.0025" | "CHANMODE 0"
                )
        }
        _ => false,
    }
}

// A region is two records with the same number. REAPER may remove
// quotes on single words and add a GUID and lane information on save.
#[derive(Default)]
struct CueReader {
    open: std::collections::BTreeMap<u32, (usize, String)>,
}
impl CueReader {
    fn parse(&mut self, m: &mut Mix, text: &str) -> Result<()> {
        use crate::mix::cues::Cue;
        let word = |s: &str| s.find(char::is_whitespace).context("missing marker field");
        let (id, rest) = text.split_at(word(text)?);
        let id = id.parse::<u32>()?;
        let rest = rest.trim_start();
        let (at, rest) = rest.split_at(word(rest)?);
        let at = frames(at)?;
        let rest = rest.trim_start();
        let (name, flags) = if let Some(label) = rest.strip_prefix('"') {
            let (label, flags) = label.split_once('"').context("unclosed marker name")?;
            ensure!(
                flags.starts_with(char::is_whitespace),
                "bad marker separator"
            );
            (label, flags)
        } else {
            let (name, flags) = rest.split_at(word(rest)?);
            ensure!(
                !name.contains(['"', '\'', '`']),
                "unsupported marker quotes"
            );
            (name, flags)
        };
        ensure!(
            !name.trim_start().starts_with('!'),
            "action marker not supported"
        );
        let fields: Vec<_> = flags.split_whitespace().collect();
        let (&kind, extra) = fields.split_first().context("missing marker type")?;
        ensure!(
            matches!(extra, [] | ["0", "1", "B"])
                || matches!(extra,["0","1","B",guid,"0","1"|"2"] if guid.starts_with('{') && guid.ends_with('}')),
            "unsupported marker settings"
        );
        ensure!(m.cues.len() + self.open.len() <= 4096, "too many cues");
        match kind {
            "0" => m.cues.push(Cue {
                id,
                at,
                end: None,
                name: name.into(),
            }),
            "1" if extra.is_empty() && name.is_empty() => {
                let (start, name) = self.open.remove(&id).context("unmatched region end")?;
                m.cues.push(Cue {
                    id,
                    at: start,
                    end: Some(at),
                    name,
                });
            }
            "1" => ensure!(
                self.open.insert(id, (at, name.into())).is_none(),
                "duplicate region start"
            ),
            _ => bail!("unsupported marker type"),
        }
        Ok(())
    }
}

pub fn import(src: &Path, dest: &Path) -> Result<()> {
    ensure!(!dest.try_exists()?, "choose a new session");
    let data = project::read_file(src, 4 * 1024 * 1024)?;
    let mut m = Mix::empty();
    m.enable_disk();
    let mut stems = vec![];
    let mut cues = CueReader::default();
    let mut depth = 0;
    let mut closed = false;
    let mut track = Stem::default();
    let mut clip = Clip::default();
    let mut complete = false;
    let mut block = None;
    for (i, line) in std::str::from_utf8(&data)?.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        ensure!(!closed, "data after project");
        let (key, value) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let text = value.trim();
        if let Some(kind) = block {
            if line == ">" {
                block = None;
            } else {
                ensure!(
                    !key.starts_with('<')
                        && match kind {
                            "<TEMPOENVEX" | "<MASTERPLAYSPEEDENV" => matches!(
                                key,
                                "EGUID" | "ACT" | "VIS" | "LANEHEIGHT" | "ARM" | "DEFSHAPE"
                            ),
                            "<PROJBAY" => false,
                            _ => true,
                        },
                    "unsupported {kind} field at line {}: {key}",
                    i + 1
                );
            }
            continue;
        }
        if depth == 1
            && matches!(
                key,
                "<METRONOME"
                    | "<RECORD_CFG"
                    | "<APPLYFX_CFG"
                    | "<RENDER_CFG"
                    | "<PROJBAY"
                    | "<TEMPOENVEX"
                    | "<MASTERPLAYSPEEDENV"
                    | "<NOTES"
            )
        {
            block = Some(key);
            continue;
        }
        if metadata(depth, key, line) {
            continue;
        }
        let fields: Vec<_> = text.split_whitespace().collect();
        match (depth, key, fields.as_slice()) {
            (0, "<REAPER_PROJECT", ["0.1", ..]) => depth = 1,
            (1, "MARKER", _) => cues.parse(&mut m, text)?,
            (1, "SAMPLERATE", ["48000", ..]) => {}
            (1, "TEMPO", [bpm, beats, unit] | [bpm, beats, unit, "0"]) => {
                m.grid.bpm = bpm.parse()?;
                m.grid.beats = beats.parse()?;
                m.grid.unit = unit.parse()?;
                m.grid.validate()?;
            }
            (1, "<TRACK", _) => {
                ensure!(stems.len() < crate::mix::MAX_NODES, "track limit");
                depth = 2;
            }
            (2, "NAME", _) => {
                track.name = if fields.len() == 1 && !text.contains('"') {
                    text
                } else {
                    quoted(text)?
                }
                .to_owned()
            }
            (2, "VOLPAN", [gain, "0", "-1", "-1", "1"]) => track.level = Some(gain.parse()?),
            (2, "MUTESOLO", [v @ ("0" | "1"), "0", "0"]) => track.mute = *v == "1",
            (2, "<ITEM", []) => {
                depth = 3;
                clip = Clip::default();
                complete = false;
            }
            (3, "MUTE", [v @ ("0" | "1"), "0"]) => clip.mute = *v == "1",
            (3, "VOLPAN", [g, "0", "1", "-1"]) => {
                let amp = g.parse::<f32>()?;
                ensure!((0.0..=4.).contains(&amp), "invalid item gain");
                clip.gain = (amp != 1.).then_some(amp);
            }
            (3, "POSITION", [v]) => clip.start = frames(v)?,
            (3, "LENGTH", [v]) => clip.frames = frames(v)?,
            (3, "SOFFS", [v]) => clip.offset = frames(v)?,
            (3, "LOOP", ["0"])
            | (
                3,
                "FADEIN" | "FADEOUT",
                ["1", "0", "0", "1", "0", "0", "0"]
                | [
                    "1",
                    "0",
                    "0",
                    "1",
                    "0",
                    "0",
                    "0",
                    "1",
                    "0",
                    "0",
                    "1",
                    "0",
                    "0",
                ],
            ) => {}
            (3, "<SOURCE", ["WAVE"]) if !complete => depth = 4,
            (4, "FILE", _) if !complete => {
                let name = quoted(text)?;
                ensure!(
                    matches!(
                        Path::new(name).components().collect::<Vec<_>>().as_slice(),
                        [Component::Normal(_)]
                    ) && !name.contains(['/', '\\', ':'])
                        && name.to_ascii_lowercase().ends_with(".wav"),
                    "require a sibling WAV"
                );
                track.files.push(name.to_owned());
                complete = true;
            }
            (4, ">", []) if complete => depth = 3,
            (3, ">", []) if complete && clip.frames > 0 => {
                ensure!(track.clips.len() < 1024, "clip limit");
                track.clips.push(clip);
                depth = 2;
            }
            (2, ">", []) if !track.clips.is_empty() => {
                stems.push(std::mem::take(&mut track));
                depth = 1;
            }
            (1, ">", []) => closed = true,
            _ => bail!(
                "unsupported or incomplete RPP field at line {}: {key}",
                i + 1
            ),
        }
    }
    ensure!(closed && !stems.is_empty(), "incomplete RPP");
    ensure!(cues.open.is_empty(), "unclosed region");
    m.cues.sort_by_key(|c| (c.at, c.end, c.id));
    crate::mix::cues::validate(&m.cues)?;
    let mut loaded = std::collections::BTreeMap::new();
    for mut t in stems {
        ensure!(t.files.len() == t.clips.len(), "item source mismatch");
        for (index, (name, clip)) in t.files.iter().zip(&mut t.clips).enumerate() {
            let asset = if let Some(asset) = loaded.get(name) {
                *asset
            } else {
                let file = src.with_file_name(name);
                ensure!(
                    file.symlink_metadata()?.is_file(),
                    "need a regular sibling WAV"
                );
                let asset = m.load_asset(dest, &file)?;
                loaded.insert(name.clone(), asset);
                asset
            };
            if index == 0 {
                let label = Path::new(name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Audio");
                m.append(
                    label,
                    Source::Audio {
                        sha256: asset.key(),
                        frames: asset.frames,
                    },
                    None,
                )?;
            } else if asset != m.nodes.last().unwrap().asset()? {
                clip.asset = Some(asset);
            }
        }
        let node = m.nodes.last_mut().unwrap();
        if !t.name.is_empty() {
            node.id = t.name;
        }
        node.level = t.level.unwrap_or(1.);
        node.arrangement.mute = t.mute;
        node.arrangement.clips = Some(t.clips);
    }
    m.publish_new(dest)
}

/// Explicitly flatten the master for projects outside the editable subset.
/// Keep the fixed grid separate from the original musical timeline.
pub fn print_mix(src: &Path, dir: &Path, plugins: &[&str]) -> Result<()> {
    let m = Mix::read(src)?;
    std::fs::create_dir(dir)?;
    let temp = tempfile::tempdir_in(dir)?;
    let wav = temp.path().join("Print.wav");
    m.export(src, &wav, plugins)?;
    let path = dir.join("print.json");
    let mut mix = Mix::empty();
    mix.enable_disk();
    mix.cues.clone_from(&m.cues);
    mix.grid.bpm = m.grid.bpm;
    mix.grid.unit = m.grid.unit;
    mix.grid.beats = m.grid.beats;
    mix.add_disk(&path, &wav)?;
    mix.publish_new(&path)?;
    export(&path, &dir.join("print.rpp"))?;
    let Source::Audio { sha256, frames } = &mix.nodes[0].source else {
        bail!("missing printed WAV")
    };
    let receipt = serde_json::json!({"format":"stereo-print","source":project::hash(&m.document()?),"source_grid":m.grid,"frames":frames,"sha256":sha256,"rate":RATE});
    project::publish(&dir.join("print-receipt.json"), false, |f| {
        Ok(serde_json::to_writer_pretty(f, &receipt)?)
    })
}
