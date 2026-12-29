//! Import written partwise MusicXML into editable notes. No URL resolution,
//! entity expansion, or extraction of archive paths to the filesystem.
use super::*;
use roxmltree::{Document, Node, ParsingOptions};
use std::io::{Cursor, Read};
const MAX: u64 = 8 * 1024 * 1024;
pub fn accepts(p: &Path) -> bool {
    p.extension().is_some_and(|e| {
        ["xml", "musicxml", "mxl"]
            .iter()
            .any(|ext| e.eq_ignore_ascii_case(ext))
    })
}
fn parse(s: &str) -> Result<Document<'_>> {
    ensure!(!s.contains("<!ENTITY"), "XML entities unsupported");
    Ok(Document::parse_with_options(
        s,
        ParsingOptions {
            allow_dtd: true,
            nodes_limit: 300000,
            ..Default::default()
        },
    )?)
}
fn xml(path: &Path) -> Result<String> {
    let bytes = crate::project::read_file(path, MAX)?;
    if !bytes.starts_with(b"PK") {
        return Ok(String::from_utf8(bytes)?);
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))?;
    ensure!(archive.len() <= 512, "too many MXL entries");
    let mut entry = |name: &str| -> Result<String> {
        let file = archive.by_name(name)?;
        ensure!(file.size() <= MAX, "MXL entry too large");
        let mut s = String::new();
        file.take(MAX + 1).read_to_string(&mut s)?;
        ensure!(s.len() as u64 <= MAX, "expanded MXL entry too large");
        Ok(s)
    };
    let container = entry("META-INF/container.xml")?;
    let doc = parse(&container)?;
    let root = doc
        .descendants()
        .find(|n| n.tag_name().name() == "rootfile")
        .and_then(|n| n.attribute("full-path"))
        .context("missing MXL rootfile")?;
    entry(root)
}
fn child<'a, 'b>(n: Node<'a, 'b>, name: &str) -> Option<Node<'a, 'b>> {
    n.children().find(|v| v.tag_name().name() == name)
}
fn field<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    child(n, name)?.text().map(str::trim)
}
fn number(n: Node<'_, '_>, name: &str) -> Result<i64> {
    let x = field(n, name)
        .with_context(|| format!("missing {name}"))?
        .parse::<i64>()?;
    ensure!(x.unsigned_abs() <= 100_000_000, "invalid {name}");
    Ok(x)
}
fn pitch(n: Node<'_, '_>, transpose: i64) -> Result<u8> {
    let p = child(n, "pitch").context("expected pitched note")?;
    let step = match field(p, "step") {
        Some("C") => 0,
        Some("D") => 2,
        Some("E") => 4,
        Some("F") => 5,
        Some("G") => 7,
        Some("A") => 9,
        Some("B") => 11,
        _ => bail!("invalid pitch step"),
    };
    let alter = field(p, "alter").unwrap_or("0").parse::<f64>()?;
    ensure!(
        alter.fract() == 0. && alter.abs() <= 12.,
        "fractional pitches unsupported"
    );
    let k = (number(p, "octave")? + 1) * 12 + step + alter as i64 + transpose;
    ensure!((0..=127).contains(&k), "pitch outside MIDI range");
    Ok(k as u8)
}
fn ticks(units: i64, div: i64) -> Result<usize> {
    ensure!(
        (0..=1_000_000_000).contains(&units),
        "MusicXML cursor outside measure"
    );
    Ok(((units * PPQ as i64 + div / 2) / div) as usize)
}
fn direction(
    n: Node<'_, '_>,
    at: usize,
    tempos: &mut BTreeMap<usize, u16>,
    velocity: &mut u8,
) -> Result<()> {
    let sound = if n.tag_name().name() == "sound" {
        Some(n)
    } else {
        child(n, "sound")
    };
    if let Some(d) = sound.and_then(|s| s.attribute("dynamics")) {
        let d = d.parse::<f64>()?;
        ensure!(d.is_finite(), "invalid dynamics");
        *velocity = (d * 0.9).round().clamp(1., 127.) as u8;
    }
    let bpm = if let Some(s) = sound.and_then(|s| s.attribute("tempo")) {
        s.parse::<f64>()?
    } else if let Some(m) = n.descendants().find(|v| v.tag_name().name() == "metronome")
        && let Some(rate) = field(m, "per-minute")
    {
        let unit = match field(m, "beat-unit") {
            Some("whole") => 4.,
            Some("half") => 2.,
            Some("quarter") => 1.,
            Some("eighth") => 0.5,
            Some("16th") => 0.25,
            _ => bail!("unsupported metronome unit"),
        };
        rate.parse::<f64>()?
            * unit
            * if child(m, "beat-unit-dot").is_some() {
                1.5
            } else {
                1.
            }
    } else {
        return Ok(());
    };
    ensure!((20.0..=400.0).contains(&bpm), "tempo outside 20..400");
    let bpm = bpm.round() as u16;
    ensure!(
        tempos.insert(at, bpm).is_none_or(|old| old == bpm),
        "conflicting MusicXML tempos"
    );
    Ok(())
}
pub fn read(path: &Path) -> Result<(Grid, Vec<(String, Part)>)> {
    let input = xml(path)?;
    let doc = parse(&input)?;
    let root = doc.root_element();
    ensure!(
        root.tag_name().name() == "score-partwise",
        "need score-partwise MusicXML"
    );
    let mut grid = Grid {
        snap: 2,
        ..Default::default()
    };

    let mut tempos = BTreeMap::new();
    let mut tracks = vec![];
    let mut count = 0;
    let mut names = BTreeMap::new();
    for item in root
        .descendants()
        .filter(|n| n.tag_name().name() == "score-part")
    {
        if let Some(id) = item.attribute("id") {
            names.insert(id, item);
        }
    }
    let mut measure_lengths = vec![];
    for (i, part) in root
        .children()
        .filter(|n| n.tag_name().name() == "part")
        .enumerate()
    {
        ensure!(i < crate::mix::MAX_NODES, "too many parts");
        let id = part.attribute("id").context("missing part ID")?;
        let info = names.get(id).copied();
        let name = info
            .and_then(|v| field(v, "part-name"))
            .unwrap_or(id)
            .to_owned();
        let inst = info.and_then(|v| child(v, "midi-instrument"));
        let channel = inst
            .and_then(|v| field(v, "midi-channel"))
            .map(str::parse::<u8>)
            .transpose()?
            .unwrap_or((i % 16 + 1) as u8);
        ensure!((1..=16).contains(&channel), "invalid MIDI channel");
        let channel = channel - 1;
        let mut p = Part::empty(grid);
        p.voice = match inst
            .and_then(|v| field(v, "midi-program"))
            .map(str::parse::<u8>)
            .transpose()?
        {
            Some(33..=40) => Voice::Bass,
            Some(89..=96) => Voice::Pad,
            _ => Voice::Keys,
        };
        let mut ties = BTreeMap::<(u8, String), usize>::new();
        let (mut div, mut transpose, mut base, mut velocity) = (1i64, 0i64, 0usize, 88u8);
        for (index, measure) in part
            .children()
            .filter(|n| n.tag_name().name() == "measure")
            .enumerate()
        {
            let (mut cursor, mut furthest, mut previous) = (0i64, 0i64, None);
            for el in measure.children().filter(Node::is_element) {
                match el.tag_name().name() {
                    "attributes" => {
                        if child(el, "divisions").is_some() {
                            let value = number(el, "divisions")?;
                            ensure!(
                                value > 0 && (value == div || furthest == 0),
                                "unsupported divisions change within measure"
                            );
                            div = value;
                        }
                        if let Some(time) = child(el, "time") {
                            let sig = (
                                u8::try_from(number(time, "beats")?)?,
                                u8::try_from(number(time, "beat-type")?)?,
                            );
                            ensure!(cursor == 0 && furthest == 0, "meter change inside measure");
                            if i == 0 && sig != grid.meter(base) {
                                grid.set_meter(base, sig.0, sig.1)?;
                            }
                            ensure!(
                                grid.meter(base) == sig,
                                "part meters disagree in measure {}",
                                index + 1
                            );
                        }
                        if let Some(t) = child(el, "transpose") {
                            transpose = number(t, "chromatic")?
                                + 12 * if child(t, "octave-change").is_some() {
                                    number(t, "octave-change")?
                                } else {
                                    0
                                };
                        }
                    }
                    "direction" | "sound" => {
                        let offset = if child(el, "offset").is_some() {
                            number(el, "offset")?
                        } else {
                            0
                        };
                        let at = base + ticks(cursor + offset, div)?;
                        direction(el, at, &mut tempos, &mut velocity)?;
                        for ped in el.descendants().filter(|n| n.tag_name().name() == "pedal") {
                            let value = match ped.attribute("type") {
                                Some("start" | "resume") => 127,
                                Some("stop" | "discontinue") => 0,
                                Some("change") => {
                                    p.controls.push(Point {
                                        at,
                                        channel,
                                        value: Change::Pedal(0),
                                    });
                                    127
                                }
                                _ => continue,
                            };
                            p.controls.push(Point {
                                at,
                                channel,
                                value: Change::Pedal(value),
                            });
                        }
                    }
                    op @ ("backup" | "forward") => {
                        let d = number(el, "duration")?;
                        ensure!(d > 0, "invalid duration");
                        cursor += if op == "backup" { -d } else { d };
                        ensure!(cursor >= 0, "backup before measure start");
                        previous = None;
                    }
                    "note" => {
                        if child(el, "grace").is_some() {
                            continue;
                        }
                        let d = number(el, "duration")?;
                        ensure!(d > 0, "invalid note duration");
                        let pos = if child(el, "chord").is_some() {
                            previous.context("chord without a note")?
                        } else {
                            let start = cursor;
                            previous = Some(cursor);
                            cursor += d;
                            start
                        };
                        furthest = furthest.max(pos + d);
                        if child(el, "rest").is_some() {
                            continue;
                        }
                        let at = base + ticks(pos, div)?;
                        let end = base + ticks(pos + d, div)?;
                        ensure!(end > at, "duration below tick resolution");
                        let key = pitch(el, transpose)?;
                        let tied = |kind: &str| {
                            el.descendants().any(|n| {
                                matches!(n.tag_name().name(), "tie" | "tied")
                                    && n.attribute("type") == Some(kind)
                            })
                        };
                        let voice = (key, field(el, "voice").unwrap_or("1").to_owned());
                        let slot = if tied("stop") {
                            let slot = ties.remove(&voice).context("unmatched tie stop")?;
                            ensure!(p.notes[slot].end() == at, "discontinuous tie");
                            p.notes[slot].len = end - p.notes[slot].at;
                            slot
                        } else {
                            count += 1;
                            ensure!(count <= LIMIT, "too many MusicXML notes");
                            p.notes.push(Note {
                                key,
                                at,
                                len: end - at,
                                channel,
                                velocity,
                            });
                            p.notes.len() - 1
                        };
                        if tied("start") {
                            ensure!(ties.insert(voice, slot).is_none(), "duplicate tie");
                        }
                    }
                    "barline" if child(el, "repeat").is_some() => {
                        bail!("expand repeats before import")
                    }
                    _ => {}
                }
                furthest = furthest.max(cursor);
            }
            let duration = ticks(furthest, div)?;
            let span = if measure.attribute("implicit") == Some("yes") {
                duration
            } else {
                let (beats, unit) = grid.meter(base);
                duration.max(4 * PPQ * beats as usize / unit as usize)
            };
            if i == 0 {
                measure_lengths.push(span)
            } else {
                ensure!(
                    measure_lengths.get(index) == Some(&span),
                    "part measure lengths disagree"
                );
            }
            base += span;
            ensure!(base <= 72_000 * PPQ, "score too long");
        }
        ensure!(ties.is_empty(), "unclosed tie");
        p.notes.sort_by_key(|n| (n.at, n.key, n.channel));
        p.controls.sort_by_key(|v| v.at);
        p.length = base;
        if base > 0 {
            tracks.push((name, p));
        }
    }
    ensure!(count > 0, "score contains no pitched notes");
    let mut prior = grid.bpm;
    for (at, bpm) in tempos {
        if bpm != prior {
            grid.set(at, Some(bpm))?;
            prior = bpm;
        }
    }
    Ok((grid, tracks))
}
