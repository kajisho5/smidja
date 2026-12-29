//! Standard MIDI file interchange for note tracks on a shared tempo map.
use super::*;
use crate::project;
use midly::{
    Format, Header, MetaMessage as Meta, MidiMessage as Msg, Smf, Timing, TrackEvent,
    TrackEventKind as Kind,
};
pub fn read(path: &Path) -> Result<(Grid, Vec<(String, Part)>)> {
    let data = project::read_file(path, 4 * 1024 * 1024)?;
    let (header, tracks) = midly::parse(&data)?;
    ensure!(
        header.format != Format::Sequential,
        "SMF type 2 unsupported"
    );
    let Timing::Metrical(res) = header.timing else {
        bail!("SMPTE timing unsupported")
    };
    let res = u64::from(res.as_int());
    ensure!(res != 0, "zero MIDI resolution");
    let mut tempos = BTreeMap::new();
    let mut meters = BTreeMap::new();
    let mut parts = vec![];
    let mut total = 0;
    let mut events = 0;
    let mut control_count = 0;
    for (i, track) in tracks.enumerate() {
        // Type 1 exports include a separate tempo track.
        ensure!(i <= crate::mix::MAX_NODES, "MIDI track limit");
        let mut time = 0u64;
        let mut notes = vec![];
        let mut controls = vec![];
        let mut down = BTreeMap::new();
        let mut name = format!("MIDI-{}", i + 1);
        let mut port = 0;
        let mut voice = Voice::Keys;
        let mut at = 0;
        let mut program_seen = false;
        for ev in track? {
            let ev = ev?;
            events += 1;
            ensure!(events <= 200000, "MIDI event limit");
            time += u64::from(ev.delta.as_int());
            at = ((time * PPQ as u64 + res / 2) / res) as usize;
            ensure!(at <= 72_000 * PPQ, "MIDI too long");
            match ev.kind {
                Kind::Meta(Meta::MidiPort(value)) => {
                    ensure!(
                        port == value.as_int()
                            || (notes.is_empty() && down.is_empty() && controls.is_empty()),
                        "Split MIDI port changes into separate tracks"
                    );
                    port = value.as_int();
                }
                Kind::Meta(Meta::Tempo(v)) => {
                    let micros = v.as_int();
                    ensure!(micros > 0, "zero MIDI tempo");
                    let bpm = u16::try_from((60_000_000 + micros / 2) / micros)?;
                    ensure!(
                        tempos.insert(at, bpm).is_none_or(|old| old == bpm),
                        "conflicting tempo events"
                    );
                }
                Kind::Meta(Meta::TimeSignature(a, b, _, _)) => {
                    ensure!(
                        meters.insert(at, (a, b)).is_none_or(|v| v == (a, b)),
                        "conflicting meter events"
                    );
                }
                Kind::Meta(Meta::TrackName(s)) if !s.is_empty() => {
                    name = String::from_utf8_lossy(s).chars().take(18).collect();
                }
                Kind::Midi { channel, message } => {
                    let ch = channel.as_int();
                    if let Some(value) = Change::from_msg(message) {
                        control_count += 1;
                        ensure!(control_count <= CONTROL_LIMIT, "MIDI controller limit");
                        controls.push(Point {
                            at,
                            channel: ch,
                            value,
                        });
                    }
                    match message {
                        Msg::NoteOn { key, vel } if vel.as_int() > 0 => {
                            ensure!(
                                down.insert((ch, key.as_int()), (at, vel.as_int()))
                                    .is_none(),
                                "Repeated note-on without note-off"
                            );
                        }
                        Msg::NoteOn { key, .. } | Msg::NoteOff { key, .. } => {
                            if let Some((start, velocity)) = down.remove(&(ch, key.as_int())) {
                                total += 1;
                                ensure!(total <= LIMIT, "MIDI note limit");
                                notes.push(Note {
                                    at: start,
                                    len: (at - start).max(1),
                                    key: key.as_int(),
                                    velocity,
                                    channel: ch,
                                });
                            }
                        }
                        Msg::ProgramChange { program } if notes.is_empty() && down.is_empty() => {
                            program_seen = true;
                            voice = Voice::program(program.as_int());
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        ensure!(down.is_empty(), "Unclosed MIDI note");
        if !notes.is_empty() || (program_seen || !controls.is_empty()) && at > 0 {
            // Collapse only the exact initial program generated for a single built-in voice.
            let mut defaults = [false; 16];
            let canonical = match voice {
                Voice::Keys => 0,
                Voice::Bass => 33,
                Voice::Pad => 89,
            };
            let simple = controls.iter().all(|p| match p.value {
                Change::Program(v)
                    if v == canonical && p.at == 0 && !defaults[p.channel as usize] =>
                {
                    defaults[p.channel as usize] = true;
                    true
                }
                Change::Program(_) | Change::Bank(_) | Change::BankLsb(_) => false,
                _ => true,
            });
            if simple && notes.iter().all(|n| defaults[n.channel as usize]) {
                controls.retain(|p| !matches!(p.value, Change::Program(_)));
            } else {
                voice = Voice::Keys;
            }
            notes.sort_by_key(|n| (n.at, n.key, n.channel));
            let length = at.max(notes.iter().map(|n| n.end()).max().unwrap_or(0));
            parts.push((
                name,
                Part {
                    port,
                    voice,
                    length,
                    notes,
                    controls,
                },
            ));
        }
    }
    ensure!(!parts.is_empty(), "No MIDI parts");
    let (beats, pow) = meters.remove(&0).unwrap_or((4, 2));
    let mut grid = Grid {
        bpm: tempos.remove(&0).unwrap_or(120),
        changes: Default::default(),
        meters: Default::default(),
        beats,
        unit: 1u8.checked_shl(pow as u32).context("invalid meter")?,
        snap: 2,
    };
    grid.validate()?;
    for (at, (beats, pow)) in meters {
        let unit = 1u8.checked_shl(pow as u32).context("invalid meter")?;
        if grid.meter(at) != (beats, unit) {
            grid.set_meter(at, beats, unit)?;
        }
    }
    let mut prior = grid.bpm;
    for (tick, bpm) in tempos {
        if bpm != prior {
            grid.set(tick, Some(bpm))?;
            prior = bpm;
        }
    }
    grid.validate()?;
    Ok((grid, parts))
}
fn event(delta: usize, kind: Kind<'_>) -> TrackEvent<'_> {
    TrackEvent {
        delta: (delta as u32).into(),
        kind,
    }
}
pub fn write(m: &Mix, path: &Path) -> Result<()> {
    let g = m.grid;
    g.validate()?;
    let mut smf = Smf::new(Header::new(
        Format::Parallel,
        Timing::Metrical((PPQ as u16).into()),
    ));
    smf.tracks.push(vec![
        event(
            0,
            Kind::Meta(Meta::Tempo(
                ((60_000_000 + g.bpm as u32 / 2) / g.bpm as u32).into(),
            )),
        ),
        event(
            0,
            Kind::Meta(Meta::TimeSignature(g.beats, g.unit.ilog2() as u8, 24, 8)),
        ),
    ]);
    let mut markers = vec![];
    for p in g.changes.points() {
        let bpm = p.bpm as u32;
        markers.push((p.tick, Meta::Tempo(((60_000_000 + bpm / 2) / bpm).into())));
    }
    for p in g.meters.points() {
        markers.push((
            p.tick,
            Meta::TimeSignature(p.beats, p.unit.ilog2() as u8, 24, 8),
        ));
    }
    markers.sort_by_key(|v| v.0);
    let mut last = 0;
    for (at, msg) in markers {
        smf.tracks[0].push(event((at - last) as usize, Kind::Meta(msg)));
        last = at;
    }
    smf.tracks[0].push(event(0, Kind::Meta(Meta::EndOfTrack)));
    let mut total = 0;
    let mut control_count = 0;
    for n in &m.nodes {
        let Source::Midi(p) = &n.source else { continue };
        p.validate(g)?;
        total += p.notes.len();
        control_count += p.controls.len();
        ensure!(control_count <= CONTROL_LIMIT, "MIDI controller limit");
        ensure!(total <= LIMIT, "MIDI note limit");
        let mut track = vec![event(0, Kind::Meta(Meta::TrackName(n.id.as_bytes())))];
        if p.port != 0 {
            track.push(event(0, Kind::Meta(Meta::MidiPort(p.port.into()))));
        }
        let program = match p.voice {
            Voice::Keys => 0,
            Voice::Bass => 33,
            Voice::Pad => 89,
        };
        let mut channels = [false; 16];
        for note in &p.notes {
            channels[note.channel as usize] = true;
        }
        if p.notes.is_empty() {
            channels[0] = true;
        }
        for point in &p.controls {
            if point.at == 0 && matches!(point.value, Change::Program(_)) {
                channels[point.channel as usize] = false;
            }
        }
        for (channel, _) in channels.iter().enumerate().filter(|(_, v)| **v) {
            track.push(event(
                0,
                Kind::Midi {
                    channel: (channel as u8).into(),
                    message: Msg::ProgramChange {
                        program: program.into(),
                    },
                },
            ));
        }
        let mut list = vec![];
        for note in &p.notes {
            let key = note.key.into();
            list.push((
                note.at,
                2,
                note.channel,
                Msg::NoteOn {
                    key,
                    vel: note.velocity.into(),
                },
            ));
            list.push((
                note.end(),
                1,
                note.channel,
                Msg::NoteOff { key, vel: 0.into() },
            ));
        }
        for c in &p.controls {
            list.push((c.at, 0, c.channel, c.value.message()));
        }
        // Stable sort keeps controller order, then key up before retrigger.
        list.sort_by_key(|&(at, priority, ..)| (at, priority));
        let mut prev = 0;
        for (at, _, channel, message) in list {
            track.push(event(
                at - prev,
                Kind::Midi {
                    channel: channel.into(),
                    message,
                },
            ));
            prev = at;
        }
        track.push(event(p.length - prev, Kind::Meta(Meta::EndOfTrack)));
        smf.tracks.push(track);
    }
    ensure!(smf.tracks.len() > 1, "No MIDI tracks");
    project::publish(path, false, |f| Ok(smf.write_std(f)?))
}
