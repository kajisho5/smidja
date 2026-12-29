//! Session and offline adapter for user-supplied SF2. Ports share the immutable sample bank,
//! never the MIDI controllers, program state, sustain or voice pool.
use super::*;
use crate::{host::RATE, mix::multitrack, project};
use midly::{Format, MetaMessage as Meta, Timing, TrackEventKind as Kind};
use rustysynth::{SoundFont, Synthesizer, SynthesizerSettings};
use std::{collections::BTreeSet, io::Cursor, sync::Arc};

mod import;
mod instrument;
#[cfg(feature = "desktop")]
pub use import::accepts;
#[cfg(feature = "desktop")]
pub use instrument::{Catalog, Monitor};
pub use instrument::{Player, assign, check_key, install, retain};

fn bank(path: &Path) -> Result<(Arc<SoundFont>, String)> {
    let bytes = import::read(path)?;
    Ok((decode(&bytes)?, project::hash(&bytes)))
}
fn decode(bytes: &[u8]) -> Result<Arc<SoundFont>> {
    ensure!(
        bytes.get(..4) == Some(b"RIFF") && bytes.get(8..12) == Some(b"sfbk"),
        "Expected SoundFont 2 bank"
    );
    let font = SoundFont::new(&mut Cursor::new(bytes))?;
    ensure!(!font.get_presets().is_empty(), "Empty SoundFont");
    Ok(Arc::new(font))
}
pub fn info(path: &Path) -> Result<()> {
    let (font, sha) = bank(path)?;
    let programs: BTreeSet<_> = font
        .get_presets()
        .iter()
        .map(|p| (p.get_bank_number(), p.get_patch_number()))
        .collect();
    let missing: Vec<_> = (0..128).filter(|&p| !programs.contains(&(0, p))).collect();
    println!(
        "{}",
        serde_json::json!({"sha256":sha,"presets":programs.len(),"missing_bank0_programs":missing,"drum_bank_128_program_0":programs.contains(&(128,0))})
    );
    Ok(())
}

#[derive(Clone, Copy)]
enum Event {
    Tempo(u32),
    Midi(u8, u8, Msg),
}
struct Song {
    events: Vec<(usize, Event)>,
    ports: BTreeSet<u8>,
    frames: usize,
}
fn timeline(data: &[u8]) -> Result<Song> {
    let (header, tracks) = midly::parse(data)?;
    ensure!(
        header.format != Format::Sequential,
        "SMF type 2 unsupported"
    );
    let Timing::Metrical(res) = header.timing else {
        bail!("SMPTE timing unsupported")
    };
    let divisor = u128::from(res.as_int()) * 1_000_000;
    ensure!(divisor > 0, "Invalid tick resolution");
    let mut events = vec![];
    let mut ports = BTreeSet::new();
    let mut last = 0;
    let mut count = 0;
    let mut notes = false;
    for track in tracks {
        let mut port = 0;
        let mut tick = 0u64;
        for e in track? {
            count += 1;
            ensure!(count <= 200_000, "MIDI event limit");
            let e = e?;
            tick += u64::from(e.delta.as_int());
            last = last.max(tick);
            match e.kind {
                Kind::Meta(Meta::MidiPort(p)) => port = p.as_int(),
                Kind::Meta(Meta::Tempo(v)) => {
                    ensure!(v.as_int() > 0, "Invalid tempo");
                    events.push((tick, Event::Tempo(v.as_int())));
                }
                Kind::Midi { channel, message } => {
                    notes |= matches!(message,Msg::NoteOn{vel,..} if vel.as_int()>0);
                    ports.insert(port);
                    ensure!(ports.len() <= 16, "More than 16 MIDI ports");
                    events.push((tick, Event::Midi(port, channel.as_int(), message)));
                }
                _ => {}
            }
        }
    }
    ensure!(notes, "No MIDI notes");
    events.sort_by_key(|v| v.0);
    let mut time = 0u128;
    let mut previous = 0;
    let mut tempo = 500_000u32;
    let mut frames = 0;
    let mut timed = vec![];
    // Keep fractional samples across tempo changes. Include each track's final rest.
    for (tick, event) in events.into_iter().chain([(last, Event::Tempo(1))]) {
        time += u128::from(tick - previous) * u128::from(tempo) * u128::from(RATE);
        previous = tick;
        frames = usize::try_from((time + divisor / 2) / divisor)?;
        ensure!(
            frames <= multitrack::LIMIT - 2 * RATE as usize,
            "MIDI exceeds render limit"
        );
        match event {
            Event::Tempo(v) => tempo = v,
            _ => timed.push((frames, event)),
        }
    }
    Ok(Song {
        events: timed,
        frames,
        ports,
    })
}

#[derive(Default, Clone, Copy)]
struct Patch {
    pending: u8,
    lsb: u8,
    active: u8,
    program: u8,
}
impl Patch {
    fn select(
        &mut self,
        number: u8,
        ch: u8,
        msg: Msg,
        presets: &BTreeSet<(i32, i32)>,
    ) -> Result<()> {
        match msg {
            Msg::Controller { controller, value } => match controller.as_int() {
                0 => self.pending = value.as_int(),
                32 => self.lsb = value.as_int(),
                _ => {}
            },
            Msg::ProgramChange { program } => {
                ensure!(
                    self.lsb == 0,
                    "Nonzero bank LSB is unsupported by this SF2 renderer"
                );
                self.active = self.pending;
                self.program = program.as_int();
            }
            Msg::NoteOn { vel, .. } if vel.as_int() > 0 => {
                let bank = i32::from(self.active) + if ch == 9 { 128 } else { 0 };
                ensure!(
                    presets.contains(&(bank, self.program.into())),
                    "Missing SF2 preset {bank}:{} on port {number}, channel {}",
                    self.program,
                    ch + 1
                );
            }
            _ => {}
        }
        Ok(())
    }
}
struct Port {
    synth: Synthesizer,
    patch: [Patch; 16],
}
impl Port {
    fn new(font: &Arc<SoundFont>) -> Result<Self> {
        let mut settings = SynthesizerSettings::new(RATE as i32);
        settings.block_size = 8;
        // GM defaults include CC91 reverb. SFZ maps are dry unless the user adds FX.
        settings.enable_reverb_and_chorus = font.get_info().get_tools() != import::SFZ_TOOL;
        Ok(Self {
            synth: Synthesizer::new(font, &settings)?,
            patch: Default::default(),
        })
    }

    fn send(&mut self, number: u8, ch: u8, msg: Msg, presets: &BTreeSet<(i32, i32)>) -> Result<()> {
        let state = &mut self.patch[ch as usize];
        state.select(number, ch, msg, presets)?;
        let channel = i32::from(ch);
        match msg {
            Msg::Controller { controller, value } if !matches!(controller.as_int(), 0 | 32) => {
                self.synth.process_midi_message(
                    channel,
                    0xb0,
                    controller.as_int().into(),
                    value.as_int().into(),
                );
            }
            Msg::ProgramChange { .. } => {
                self.synth
                    .process_midi_message(channel, 0xb0, 0, state.active.into());
                self.synth
                    .process_midi_message(channel, 0xc0, state.program.into(), 0);
            }
            Msg::NoteOn { key, vel } if vel.as_int() > 0 => {
                self.synth
                    .note_on(channel, key.as_int().into(), vel.as_int().into())
            }
            Msg::NoteOn { key, .. } | Msg::NoteOff { key, .. } => {
                self.synth.note_off(channel, key.as_int().into())
            }
            Msg::PitchBend { bend } => {
                let v = i32::from(bend.as_int()) + 8192;
                self.synth
                    .process_midi_message(channel, 0xe0, v & 127, v >> 7);
            }
            _ => {}
        }
        Ok(())
    }
}
pub fn render(input: &Path, sf2: &Path, out: &Path) -> Result<()> {
    ensure!(!out.try_exists()?, "Choose a new WAV");
    let data = project::read_file(input, 4 * 1024 * 1024)?;
    let song = timeline(&data)?;
    let (font, sha) = bank(sf2)?;
    let frames = song.frames + 2 * RATE as usize;
    let port_count = song.ports.len();
    let peak = bounce(song, &font, out)?;
    println!(
        "{}",
        serde_json::json!({"engine":"rustysynth 1.3.8","sf2_sha256":sha,"midi_sha256":project::hash(&data),"rate":RATE,"ports":port_count,"frames":frames,"peak":peak,"tail_seconds":2})
    );
    Ok(())
}

fn bounce(song: Song, font: &Arc<SoundFont>, out: &Path) -> Result<f32> {
    let presets = font
        .get_presets()
        .iter()
        .map(|p| (p.get_bank_number(), p.get_patch_number()))
        .collect();
    let mut ports = BTreeMap::new();
    for &p in &song.ports {
        ports.insert(p, Port::new(font)?);
    }
    let mut events = song.events.into_iter().peekable();
    let mut left = vec![0.; 16384];
    let mut right = left.clone();
    let mut tail = false;
    let frames = song.frames + 2 * RATE as usize;
    let mut peak = 0f32;
    project::publish(out, false, |file| {
        multitrack::write(file, frames, |start, n| {
            let mut dst = vec![[0.; 2]; n];
            let mut pos = start;
            while pos < start + n {
                while let Some((_, Event::Midi(port, ch, msg))) =
                    events.next_if(|(at, _)| *at == pos)
                {
                    ports
                        .get_mut(&port)
                        .unwrap()
                        .send(port, ch, msg, &presets)?;
                }
                if !tail && pos >= song.frames {
                    for p in ports.values_mut() {
                        p.synth.note_off_all(false);
                    }
                    tail = true;
                }
                let mut end = events.peek().map_or(start + n, |e| e.0.min(start + n));
                if !tail {
                    end = end.min(song.frames);
                }
                for p in ports.values_mut() {
                    p.synth
                        .render(&mut left[..end - pos], &mut right[..end - pos]);
                    for (i, v) in dst[pos - start..end - start].iter_mut().enumerate() {
                        v[0] += left[i];
                        v[1] += right[i];
                    }
                }
                pos = end;
            }
            for v in dst.iter().flatten() {
                ensure!(v.is_finite(), "Nonfinite render");
                peak = peak.max(v.abs());
            }
            Ok(dst)
        })?;
        ensure!(
            peak > 0.,
            "Silent SF2 render: check key ranges, velocities and bank"
        );
        Ok(())
    })?;
    Ok(peak)
}

/// Render each active MIDI address in isolation, retaining the original clock.
/// Different stems do not share voice stealing or reverb history.
pub fn stems(input: &Path, source: &Path, dest: &Path, mode: &str) -> Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    ensure!(matches!(mode, "port" | "channel"), "Choose port or channel");
    ensure!(!dest.try_exists()?, "Choose a new stem directory");
    let data = project::read_file(input, 4 * 1024 * 1024)?;
    let song = timeline(&data)?;
    let frames = song.frames + 2 * RATE as usize;
    let mut jobs = BTreeSet::new();
    for &(_, e) in &song.events {
        if let Event::Midi(port, ch, Msg::NoteOn { vel, .. }) = e
            && vel.as_int() > 0
        {
            jobs.insert((port, (mode == "channel").then_some(ch)));
        }
    }
    let parent = dest
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let space = rustix::fs::statvfs(parent)?;
    let estimate = (frames as u64 * 8 + 4096) * jobs.len() as u64 + 65536;
    ensure!(
        estimate <= space.f_bavail.saturating_mul(space.f_frsize),
        "Insufficient space for {estimate} bytes"
    );
    let (font, sha) = bank(source)?;
    let stage = tempfile::tempdir_in(parent)?;
    let mut index = Vec::new();
    for (port, channel) in jobs {
        let mut name = format!("port-{:03}", u16::from(port) + 1);
        if let Some(ch) = channel {
            name.push_str(&format!("-ch-{:02}", ch + 1));
        }
        name.push_str(".wav");
        let events=song.events.iter().copied().filter(|&(_,e)|matches!(e,Event::Midi(p,c,_) if p==port && channel.is_none_or(|ch|c==ch))).collect();
        let part = Song {
            ports: BTreeSet::from([port]),
            events,
            frames: song.frames,
        };
        let peak = bounce(part, &font, &stage.path().join(&name))
            .with_context(|| format!("Failed to render {name}"))?;
        index.push(serde_json::json!({"file":name,"port":u16::from(port)+1,"channel":channel.map(|c|c+1),"peak":peak}));
    }
    let manifest = serde_json::json!({"mode":mode,"rate":RATE,"frames":frames,"tail_seconds":2,"sf2_sha256":sha,"midi_sha256":project::hash(&data),"stems":index});
    std::fs::write(
        stage.path().join("stems.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    renameat_with(CWD, stage.path(), CWD, dest, RenameFlags::NOREPLACE)?;
    println!("{} stems, {frames} frames", index.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    // A short synthetic pulse, one instrument, two presets. No third party bank.
    pub(super) fn fixture() -> Vec<u8> {
        fn chunk(tag: &[u8], data: &[u8]) -> Vec<u8> {
            [tag, &(data.len() as u32).to_le_bytes(), data].concat()
        }
        fn list(tag: &[u8], chunks: &[Vec<u8>]) -> Vec<u8> {
            chunk(b"LIST", &[tag, chunks.concat().as_slice()].concat())
        }
        let info = list(
            b"INFO",
            &[
                chunk(b"ifil", &[2, 0, 1, 0]),
                chunk(b"isng", b"EMU8000\0"),
                chunk(b"INAM", b"test"),
            ],
        );
        let mut data = vec![0u8; 2 * (4096 + 46)];
        for i in 240..3500 {
            data[i * 2 + 1] = if i % 64 < 32 { 32 } else { 224 };
        }
        let samples = list(b"sdta", &[chunk(b"smpl", &data)]);
        let mut presets = vec![0; 38 * 3];
        presets[38 + 22] = 128;
        presets[38 + 24] = 1;
        presets[76 + 24] = 2;
        let mut inst = vec![0; 44];
        inst[42] = 1;
        let mut header = vec![0; 92];
        for (i, v) in [(24, 4096u32), (28, 10), (32, 4080), (36, 48000)] {
            header[i..i + 4].copy_from_slice(&v.to_le_bytes());
        }
        header[40] = 60;
        header[44] = 1;
        let params = list(
            b"pdta",
            &[
                chunk(b"phdr", &presets),
                chunk(b"pbag", &[0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]),
                chunk(b"pmod", &[0; 10]),
                chunk(b"pgen", &[41, 0, 0, 0, 41, 0, 0, 0, 0, 0, 0, 0]),
                chunk(b"inst", &inst),
                chunk(b"ibag", &[0, 0, 0, 0, 1, 0, 0, 0]),
                chunk(b"imod", &[0; 10]),
                chunk(b"igen", &[53, 0, 0, 0, 0, 0, 0, 0]),
                chunk(b"shdr", &header),
            ],
        );
        chunk(b"RIFF", &[&b"sfbk"[..], &info, &samples, &params].concat())
    }

    #[test]
    fn stems_keep_ports_channels_and_time_and_never_publish_partial_sets() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let sf = dir.join("bank.sf2");
        fs::write(&sf, fixture())?;
        let mut mix = Mix::empty();
        for (i, channels) in [(0, vec![0, 9]), (3, vec![0])] {
            let mut part = Part::empty(mix.grid);
            part.port = i;
            part.length = PPQ;
            for ch in channels {
                part.notes.push(Note {
                    at: 120,
                    len: 480,
                    key: 60,
                    velocity: 64,
                    channel: ch,
                });
            }
            mix.append(&format!("port{i}"), Source::Midi(part), None)?;
        }
        let mid = dir.join("in.mid");
        mix.write_midi(&mid)?;
        let dest = dir.join("split");
        stems(&mid, &sf, &dest, "channel")?;
        assert!(stems(&mid, &sf, &dest, "channel").is_err());
        for file in [
            "port-001-ch-01.wav",
            "port-001-ch-10.wav",
            "port-004-ch-01.wav",
        ] {
            let mut wav = hound::WavReader::open(dest.join(file))?;
            assert_eq!(wav.duration(), 120000);
            let pcm = wav.samples::<f32>().collect::<Result<Vec<_>, _>>()?;
            assert!(pcm[..5900].iter().all(|x| *x == 0.));
            assert!(pcm[6000..].iter().any(|x| *x != 0.));
        }
        stems(&mid, &sf, &dir.join("byport"), "port")?;
        assert_eq!(fs::read_dir(dir.join("byport"))?.count(), 3);
        mix.edit_midi("port3", &["program", "0", "0", "12"])?;
        let bad = dir.join("bad.mid");
        mix.write_midi(&bad)?;
        assert!(stems(&bad, &sf, &dir.join("invalid"), "port").is_err());
        assert!(!dir.join("invalid").exists());
        Ok(())
    }

    #[test]
    fn silent_render_does_not_create_an_output() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let sf = dir.path().join("bank.sf2");
        fs::write(&sf, fixture())?;
        let mid = dir.path().join("test.mid");
        let out = dir.path().join("test.wav");
        let mut m = Mix::empty();
        m.midi_track("Quiet")?;
        m.edit_midi("Quiet", &["add", "0", "480", "60", "2"])?;
        m.write_midi(&mid)?;
        assert!(
            render(&mid, &sf, &out)
                .unwrap_err()
                .to_string()
                .contains("Silent SF2 render")
        );
        assert!(!out.exists());
        Ok(())
    }

    #[test]
    fn ports_and_drum_bank_render_or_fail_without_publishing() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let sf = dir.path().join("bank.sf2");
        fs::write(&sf, fixture())?;
        let mid = dir.path().join("test.mid");
        let out = dir.path().join("test.wav");
        let mut m = Mix::empty();
        for i in 0..16 {
            let mut part = Part::empty(m.grid);
            part.port = i;
            part.length = PPQ;
            for ch in 0..16 {
                part.notes.push(Note {
                    at: 0,
                    len: 480,
                    key: 60,
                    velocity: 32,
                    channel: ch,
                });
                part.controls.push(Point {
                    at: 0,
                    channel: ch,
                    value: Change::Program(0),
                });
            }
            m.append(&format!("P{i}"), Source::Midi(part), None)?;
        }
        m.write_midi(&mid)?;
        let song = timeline(&fs::read(&mid)?)?;
        assert_eq!(song.ports.len(), 16);
        assert_eq!(song.frames, 24_000);
        let mut copy = Mix::empty();
        copy.import_midi(&mid)?;
        assert_eq!(copy.nodes.len(), 16);
        for (i, node) in copy.nodes.iter().enumerate() {
            let Source::Midi(part) = &node.source else {
                panic!()
            };
            assert_eq!(part.port as usize, i);
            assert_eq!(part.notes.len(), 16);
        }
        render(&mid, &sf, &out)?;
        let mut reader = hound::WavReader::open(&out)?;
        assert_eq!(reader.duration(), 120000);
        assert!(reader.samples::<f32>().any(|x| x.unwrap().abs() > 1e-6));
        assert!(render(&mid, &sf, &out).is_err());
        fs::remove_file(&mid)?;
        fs::remove_file(&out)?;
        m.edit_midi("P0", &["program", "0", "0", "44"])?;
        m.write_midi(&mid)?;
        assert!(
            render(&mid, &sf, &out)
                .unwrap_err()
                .to_string()
                .contains("Missing SF2 preset")
        );
        assert!(!out.exists());
        Ok(())
    }
}
