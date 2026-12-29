// The SDL event pump is process-global. Run the virtual keyboard and disk
// window in an isolated process with its own current directory and FIFO.
use super::*;
use std::io::Write;
fn key(k: Keycode) -> Event {
    Event::KeyDown {
        timestamp: 0,
        window_id: 1,
        keycode: Some(k),
        scancode: None,
        keymod: sdl2::keyboard::Mod::NOMOD,
        repeat: false,
    }
}
#[test]
#[ignore = "requires SDL dummy drivers"]
fn keyboard_and_disk_windows() -> Result<()> {
    use rustix::fs::{CWD, Mode, mkfifoat};
    if std::env::var_os("SMIDJA_TEST_CHILD").is_none() {
        let dir = tempfile::tempdir()?;
        let status = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--ignored",
                "--exact",
                "desktop::input_test::keyboard_and_disk_windows",
                "--nocapture",
            ])
            .current_dir(dir.path())
            .env("SMIDJA_TEST_CHILD", "1")
            .env("SDL_AUDIODRIVER", "dummy")
            .env("SDL_VIDEODRIVER", "dummy")
            .env("SMIDJA_MIDI_IN", "test-port")
            .status()?;
        assert!(status.success());
        return Ok(());
    }
    mkfifoat(CWD, "test-port", Mode::RUSR | Mode::WUSR)?;
    let mut port = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("test-port")?;
    let sdl = sdl2::init().map_err(Error::msg)?;
    let events = sdl.event().map_err(Error::msg)?;
    let sender = events.event_sender();
    let path = Path::new("keys.json");
    let mut m = Mix::empty();
    m.midi_track("Keys")?;
    m.publish_new(path)?;
    let player = Player::new(&m, m.render(path, &[])?);
    let controller = std::thread::spawn(move || {
        let wait = || std::thread::sleep(Duration::from_millis(120));
        wait();
        sender.push_event(key(Keycode::B)).unwrap();
        for data in [
            &[0x92, 67, 98][..],
            &[0xb2, 64, 127],
            &[0x82, 67, 0],
            &[0xe2, 0, 96],
            &[0xb2, 64, 0],
        ] {
            wait();
            port.write_all(data).unwrap();
        }
        for k in [Keycode::B, Keycode::Home, Keycode::B] {
            wait();
            sender.push_event(key(k)).unwrap();
        }
        wait();
        port.write_all(&[0x92, 67, 78]).unwrap();
        wait();
        port.write_all(&[0x82, 67, 0]).unwrap();
        for k in [
            Keycode::B,
            Keycode::Z,
            Keycode::Y,
            Keycode::S,
            Keycode::I,
            Keycode::E,
            Keycode::Escape,
        ] {
            wait();
            sender.push_event(key(k)).unwrap();
        }
    });
    run(&m, player, Some((path, &[])))?;
    controller.join().unwrap();
    let saved = Mix::read(Path::new("keys-001.json"))?;
    let Source::Midi(part) = &saved.nodes[0].source else {
        panic!()
    };
    assert_eq!(part.notes.len(), 2);
    assert_ne!(part.notes[0].channel, part.notes[1].channel);
    let n = *part.notes.iter().find(|n| n.channel == 2).unwrap();
    assert_eq!((n.key, n.velocity, n.channel), (67, 98, 2));
    assert!(n.len > 1 && n.end() <= part.controls[1].at);
    assert_eq!(part.controls[1].value, crate::midi::Change::Bend(4096));
    let mut imported = Mix::empty();
    imported.import_midi(Path::new("keys-001.mid"))?;
    let pcm = crate::audio::decode(&std::fs::read("keys-001.wav")?)?;
    assert_eq!(imported.render(path, &[])?.master, pcm);
    assert_eq!(saved.render(path, &[])?.master, pcm);
    let sender = events.event_sender();
    let controller = std::thread::spawn(move || {
        for k in [
            Keycode::Space,
            Keycode::Space,
            Keycode::Home,
            Keycode::I,
            Keycode::Right,
            Keycode::O,
            Keycode::Return,
        ] {
            std::thread::sleep(Duration::from_millis(100));
            sender.push_event(key(k)).unwrap();
        }
    });
    let created = stream::run(Path::new("keys-001.wav"))?.unwrap();
    controller.join().unwrap();
    let slice = Mix::read(&created)?;
    assert_eq!(slice.render(&created, &[])?.master, pcm[..240000]);
    let path = Path::new("disk.json");
    let m = Mix::disk_session(path, &["keys-001.wav", "keys-001.wav"])?;
    let sender = events.event_sender();
    let controller = std::thread::spawn(move || {
        for k in [
            Keycode::Right,
            Keycode::X,
            Keycode::Z,
            Keycode::Y,
            Keycode::M,
            Keycode::Space,
            Keycode::Space,
            Keycode::S,
            Keycode::E,
            Keycode::Escape,
        ] {
            std::thread::sleep(Duration::from_millis(105));
            sender.push_event(key(k)).unwrap();
        }
    });
    stream::tracks::run(path, m, &[])?;
    controller.join().unwrap();
    let saved = Mix::read(Path::new("disk-001.json"))?;
    assert_eq!(saved.nodes[0].clips(path)?.len(), 2);
    assert!(saved.nodes[0].arrangement.mute);
    assert_eq!(crate::audio::decode(&std::fs::read("disk-001.wav")?)?, pcm);
    let mut port = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("test-port")?;
    let sender = events.event_sender();
    let controller = std::thread::spawn(move || {
        let wait = || std::thread::sleep(Duration::from_millis(150));
        for k in [Keycode::N, Keycode::B] {
            wait();
            sender.push_event(key(k)).unwrap();
        }
        for data in [
            [0x90, 60, 96],
            [0xb0, 64, 127],
            [0x80, 60, 0],
            [0xe0, 0, 96],
            [0xb0, 64, 0],
        ] {
            wait();
            port.write_all(&data).unwrap();
        }
        for k in [Keycode::B, Keycode::V, Keycode::Z, Keycode::Y, Keycode::F4] {
            wait();
            sender.push_event(key(k)).unwrap();
        }
        wait();
        sender
            .push_event(Event::MouseButtonDown {
                timestamp: 0,
                window_id: 1,
                which: 0,
                mouse_btn: MouseButton::Left,
                clicks: 1,
                x: 498,
                y: 110,
            })
            .unwrap();
        for k in [
            Keycode::T,
            Keycode::S,
            Keycode::I,
            Keycode::E,
            Keycode::Escape,
        ] {
            wait();
            sender.push_event(key(k)).unwrap();
        }
    });
    let eq = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/plugins/eq/build/SMIDJA EQ.clap"
    );
    stream::tracks::run(path, Mix::read(path)?, &[eq])?;
    controller.join().unwrap();
    let saved = Mix::read(Path::new("disk-002.json"))?;
    let Source::Midi(part) = &saved.nodes[2].source else {
        panic!()
    };
    assert_eq!(part.notes.len(), 1);
    assert_eq!(part.voice, crate::midi::Voice::Bass);
    assert_eq!(part.controls[1].value, crate::midi::Change::Bend(4096));
    assert!(saved.nodes[2].insert.is_some());
    assert!(Path::new("disk-001.mid").is_file());
    saved.disk_export(path, Path::new("reload.wav"), &[eq])?;
    assert_eq!(std::fs::read("disk-002.wav")?, std::fs::read("reload.wav")?);
    let path = Path::new("disk-002.json");
    let comp = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/plugins/compressor/build/SMIDJA Compressor.clap"
    );
    stream::check_live(&sdl, path, &[eq, comp])?;
    let sender = events.event_sender();
    let controller = std::thread::spawn(move || {
        for k in [
            Keycode::Right,
            Keycode::F7,
            Keycode::F5,
            Keycode::Right,
            Keycode::F6,
            Keycode::F8,
            Keycode::Z,
            Keycode::Y,
            Keycode::PageUp,
            Keycode::F10,
            Keycode::F12,
            Keycode::L,
            Keycode::K,
            Keycode::C,
            Keycode::F9,
            Keycode::R,
            Keycode::Space,
            Keycode::F9,
            Keycode::Z,
            Keycode::Y,
            Keycode::S,
            Keycode::Escape,
        ] {
            std::thread::sleep(Duration::from_millis(if k == Keycode::Space {
                3410
            } else {
                130
            }));
            sender.push_event(key(k)).unwrap();
        }
    });
    stream::tracks::run(path, saved.clone(), &[eq])?;
    controller.join().unwrap();
    let dir = Path::new("Screen-001");
    let video = Path::new("screen.mkv");
    stream::screen::render(dir, video)?;
    let mut source = crate::disk::Source::open(&dir.join("playback.wav"))?;
    let total = source.len();
    assert!((48000..96000).contains(&total));
    let data = source.read(0, total)?;
    assert_eq!(&data[..total - 48000], &data[48000..]);
    // Neither the count nor the monitor-only click belongs in the screen mix.
    let mut original = crate::disk::Source::open(Path::new("reload.wav"))?;
    assert_eq!(original.read(48000, 48000)?, data[..48000]);
    assert_eq!(
        std::fs::read_to_string(dir.join("screen.jsonl"))?
            .lines()
            .count(),
        total.div_ceil(1600)
    );
    if let Some(d) = std::env::var_os("SMIDJA_TEST_VIDEO") {
        std::fs::copy(video, d)?;
    }
    let layered = Mix::read(Path::new("disk-002-001.json"))?;
    assert_eq!(layered.nodes.len(), 5);
    assert_eq!(layered.cues.len(), 2);
    assert_eq!(
        std::fs::read("disk-002-stems-001/master.wav")?,
        std::fs::read("reload.wav")?
    );
    assert_eq!(layered.cues[0].at, 48000);
    assert_eq!(layered.cues[1].end, Some(96000));
    let mut region = crate::disk::Source::open(Path::new("disk-002-regions-001/region-001.wav"))?;
    assert_eq!(region.len(), 48000);
    assert_eq!(region.read(0, 48000)?, data[..48000]);
    for (i, n) in layered.nodes[3..].iter().enumerate() {
        let c = n.clips(path)?[0];
        assert_eq!(c.start, 48000);
        assert_eq!(c.offset, i * 48000);
        assert_eq!(n.arrangement.mute, i == 1);
    }
    layered.disk_export(path, Path::new("mic.wav"), &[eq])?;
    assert_eq!(std::fs::read("mic.wav")?, std::fs::read("reload.wav")?);
    let sender = events.event_sender();
    let mut midi = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("test-port")?;
    let controller = std::thread::spawn(move || {
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        for k in [
            Keycode::Right,
            Keycode::F5,
            Keycode::Right,
            Keycode::F6,
            Keycode::L,
            Keycode::C,
            Keycode::P,
            Keycode::B,
        ] {
            wait(130);
            sender.push_event(key(k)).unwrap();
        }
        wait(320);
        // Discard a complete input event during the count.
        midi.write_all(&[0x90, 77, 110, 0x80, 77, 0]).unwrap();
        wait(2000);
        midi.write_all(&[0x91, 62, 95, 0xb1, 64, 120, 0xe1, 0, 96])
            .unwrap();
        wait(920);
        midi.write_all(&[0x81, 62, 0, 0xb1, 64, 0, 0xe1, 0, 64])
            .unwrap();
        for k in [
            Keycode::B,
            Keycode::Z,
            Keycode::Y,
            Keycode::S,
            Keycode::Escape,
        ] {
            wait(120);
            sender.push_event(key(k)).unwrap();
        }
    });
    stream::tracks::run(path, saved.clone(), &[eq])?;
    controller.join().unwrap();
    let result = Mix::read(Path::new("disk-002-002.json"))?;
    assert_eq!(result.nodes.len(), 5);
    assert!(result.nodes[2].chain() == saved.nodes[2].chain());
    for (i, n) in result.nodes.iter().enumerate().skip(3) {
        let Source::Midi(p) = &n.source else { panic!() };
        assert_eq!(p.notes.len(), 1);
        assert_eq!(p.notes[0].key, 62);
        assert_eq!(n.arrangement.mute, i == 4);
        assert!(n.chain() == saved.nodes[2].chain());
        if i == 3 {
            assert_eq!(p.notes[0].end(), 3840);
        } else {
            assert_eq!(p.notes[0].at, 1920);
        }
    }
    check_proposal_history(&sdl)?;
    let mut chosen = result.clone();
    chosen.choose_take(4)?;
    assert!(chosen.nodes[3].arrangement.mute && !chosen.nodes[4].arrangement.mute);
    assert_eq!(
        chosen.nodes[0].arrangement.mute,
        result.nodes[0].arrangement.mute
    );
    chosen.choose_take(3)?;
    assert_eq!(chosen.document()?, result.document()?);
    // Simulate a bounded punch after one second of transport pre-roll.
    let punch_path = Path::new("punch.json");
    let m = Mix::disk_session(punch_path, &["keys-001.wav"])?;
    let sender = events.event_sender();
    let controller = std::thread::spawn(move || {
        let press = |k| {
            std::thread::sleep(Duration::from_millis(120));
            sender.push_event(key(k)).unwrap()
        };
        for k in [
            Keycode::Slash,
            Keycode::Escape,
            Keycode::F1,
            Keycode::F1,
            Keycode::F2,
            Keycode::Right,
            Keycode::F5,
            Keycode::Right,
            Keycode::F6,
        ] {
            press(k)
        }
        let mut rec = key(Keycode::R);
        if let Event::KeyDown { keymod, .. } = &mut rec {
            *keymod = sdl2::keyboard::Mod::LSHIFTMOD;
        }
        sender.push_event(rec).unwrap();
        std::thread::sleep(Duration::from_millis(2700));
        for k in [Keycode::F3, Keycode::Z, Keycode::Y] {
            press(k);
        }
        let mut aux = key(Keycode::F11);
        if let Event::KeyDown { keymod, .. } = &mut aux {
            *keymod = sdl2::keyboard::Mod::LSHIFTMOD;
        }
        sender.push_event(aux).unwrap();
        press(Keycode::W);
        press(Keycode::Space);
        std::thread::sleep(Duration::from_millis(250));
        let mut point = key(Keycode::Down);
        if let Event::KeyDown { keymod, .. } = &mut point {
            *keymod = sdl2::keyboard::Mod::LCTRLMOD;
        }
        sender.push_event(point).unwrap();
        for k in [Keycode::Space, Keycode::S, Keycode::Escape] {
            press(k)
        }
    });
    stream::tracks::run(punch_path, m, &[])?;
    controller.join().unwrap();
    let punch = Mix::read(Path::new("punch-001.json"))?;
    assert_eq!(punch.nodes.len(), 3);
    assert_eq!(punch.nodes[0].trim.last().unwrap().value, 0.95);
    // Punch returns to the In mark before transport resumes.
    assert!(punch.nodes[0].trim.last().unwrap().frame > 48000);
    assert!(punch.nodes[0].sends[0].pre);
    assert_eq!(punch.nodes[0].sends[0].to, punch.nodes[2].id);
    assert!(punch.nodes[0].arrangement.frozen.is_none());
    let take = punch.nodes[1].clips(punch_path)?[0];
    assert_eq!((take.start, take.frames), (48000, 48000));
    let spans = punch.nodes[0].clips(punch_path)?;
    assert_eq!(spans.len(), 3);
    assert_eq!(spans[1].asset, Some(punch.nodes[1].asset()?));
    assert_eq!((spans[2].start, spans[2].offset), (96000, 96000));
    let lanes = Path::new("lanes.json");
    let mut song = Mix::disk_session(lanes, &["keys-001.wav", "keys-001.wav"])?;
    song.add_lane(lanes, 0, 1)?;
    let base = Mix::read(lanes)?;
    base.save_copy(lanes, Path::new("fixed.json"), &song)?;
    let sender = events.event_sender();
    let ctl = std::thread::spawn(move || {
        let send = |event| {
            std::thread::sleep(Duration::from_millis(145));
            sender.push_event(event).unwrap();
        };
        let ctrl = |k| {
            let mut e = key(k);
            if let Event::KeyDown { keymod, .. } = &mut e {
                *keymod = sdl2::keyboard::Mod::LCTRLMOD;
            }
            e
        };
        let up = |x| Event::MouseButtonUp {
            timestamp: 0,
            window_id: 1,
            which: 0,
            mouse_btn: MouseButton::Left,
            clicks: 1,
            x,
            y: 295,
        };
        let motion = |x| Event::MouseMotion {
            timestamp: 0,
            window_id: 1,
            which: 0,
            mousestate: sdl2::mouse::MouseState::from_sdl_state(1),
            x,
            y: 295,
            xrel: 0,
            yrel: 0,
        };
        send(key(Keycode::O));
        send(Event::MouseButtonDown {
            timestamp: 0,
            window_id: 1,
            which: 0,
            mouse_btn: MouseButton::Left,
            clicks: 1,
            x: 307,
            y: 295,
        });
        send(motion(505));
        send(up(505));
        send(key(Keycode::O));
        send(key(Keycode::Space));
        send(ctrl(Keycode::T));
        send(motion(406));
        send(motion(604));
        send(up(604));
        std::thread::sleep(Duration::from_millis(400));
        send(ctrl(Keycode::L));
        send(motion(802));
        send(up(802));
        send(key(Keycode::Space));
        send(key(Keycode::Z));
        send(key(Keycode::Y));
        send(key(Keycode::S));
        send(key(Keycode::Escape));
        send(key(Keycode::Escape));
    });
    stream::tracks::run(Path::new("fixed.json"), song, &[])?;
    ctl.join().unwrap();
    let saved = Mix::read(Path::new("fixed-001.json"))?;
    assert_eq!(saved.nodes[0].clips(lanes)?.len(), 3);
    assert_eq!(saved.nodes[0].arrangement.lanes.len(), 2);
    for gain in [0.5, 1.5] {
        assert!(
            saved.nodes[0].trim.iter().any(|p| p.value == gain),
            "trim {gain}: {:?}",
            saved.nodes[0].trim
        );
    }
    Ok(())
}

fn check_proposal_history(sdl: &sdl2::Sdl) -> Result<()> {
    let src = Path::new("exercise.json");
    let mut m = Mix::empty();
    m.import_midi(Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/examples/tempo.musicxml"
    )))?;
    m.publish_new(src)?;
    let original = m.document()?;
    crate::study::run(
        "score-preview",
        src,
        "Keys",
        1,
        1,
        Path::new("proposal"),
        &["set", "1", "0", "1920", "60", "60"],
    )?;
    let file = Path::new("proposal/patch.json");
    crate::study::apply(src, file, Path::new("applied.json"), false)?;
    let expected = Mix::read(Path::new("applied.json"))?.document()?;
    let mut player = Player::new(&m, m.render(src, &[])?);
    let mut panel = super::panel(&m, &player);
    panel.timeline = arrange::Timeline::load(&m, src)?;
    let (graph, owners, seek) = engine::Engine::prepare(&m, src, &[])?;
    let mut engine = engine::Engine::default();
    engine.active = owners;
    engine.seek = Some(seek);
    player.graph = Some(graph);
    let mut audio = player.open(sdl)?;
    let mut history = arrange::History::default();
    let import = || arrange::Edit::Import(file.to_str().unwrap().into());
    for (edit, valid, doc) in [
        (import(), true, &expected),
        (import(), false, &expected),
        (arrange::Edit::Undo, true, &original),
        (arrange::Edit::Redo, true, &expected),
    ] {
        let result = history.apply(
            edit,
            &mut panel,
            &mut m,
            (src, &[]),
            &mut audio,
            &mut engine,
        );
        assert_eq!(result.is_ok(), valid, "{result:?}");
        assert_eq!(m.document()?, *doc);
    }
    engine.finish(&mut audio.close_and_get_callback());
    Ok(())
}

#[test]
#[ignore = "requires SDL dummy drivers"]
fn installed_first_run_uses_private_copy_and_keeps_existing_work() -> Result<()> {
    if std::env::var_os("SMIDJA_WELCOME_CHILD").is_none() {
        let dir = tempfile::tempdir()?;
        let status=std::process::Command::new(std::env::current_exe()?)
            .args(["--ignored","--exact","desktop::input_test::installed_first_run_uses_private_copy_and_keeps_existing_work","--nocapture"])
            .current_dir(dir.path())
            .env("HOME",dir.path()).env("SMIDJA_WELCOME_CHILD","1")
            .env("SDL_AUDIODRIVER","dummy").env("SDL_VIDEODRIVER","dummy")
            .status()?;
        assert!(status.success());
        return Ok(());
    }
    let root = std::env::current_dir()?.join("Music/SMIDJA");
    std::fs::create_dir_all(root.join("Session-001"))?;
    std::fs::write(root.join("Session-001/mix.json"), b"existing work")?;
    let sdl = sdl2::init().map_err(Error::msg)?;
    let events = sdl.event().map_err(Error::msg)?;
    let sender = events.event_sender();
    let controls = std::thread::spawn(move || {
        for k in [
            Keycode::F8,
            Keycode::D,
            Keycode::Space,
            Keycode::S,
            Keycode::E,
            Keycode::Escape,
            Keycode::Escape,
        ] {
            std::thread::sleep(Duration::from_millis(320));
            sender.push_event(key(k)).unwrap();
        }
    });
    capture::home(&[])?;
    controls.join().unwrap();
    assert_eq!(
        std::fs::read(root.join("Session-001/mix.json"))?,
        b"existing work"
    );
    assert!(root.join("SMIDJA-report-001.md").is_file());
    let demo = root.join("Session-002");
    assert_eq!(
        Mix::read(&demo.join("mix.json"))?.document()?,
        Mix::read(&demo.join("mix-001.json"))?.document()?
    );
    let wav = hound::WavReader::open(demo.join("mix-001.wav"))?;
    assert_eq!(wav.duration(), 240000);
    assert!(wav.into_samples::<f32>().any(|v| v.unwrap().abs() > 0.001));
    let path = demo.join("mix.json");
    let mut changed = Mix::read(&path)?;
    // The first launcher sends an extra Escape for the unsaved-edit dialog.
    events.flush_event(sdl2::event::EventType::KeyDown);
    changed.nodes[0].level = 0.5;
    std::thread::sleep(Duration::from_millis(40));
    recovery::Recovery::open(&path)?.write(&changed)?;
    let sender = events.event_sender();
    let controls = std::thread::spawn(move || {
        for k in [
            Keycode::F2,
            Keycode::Down,
            Keycode::Home,
            Keycode::Return,
            Keycode::Escape,
            Keycode::Escape,
        ] {
            std::thread::sleep(Duration::from_millis(190));
            sender.push_event(key(k)).unwrap();
        }
    });
    let picked = capture::welcome()?.unwrap();
    controls.join().unwrap();
    assert_eq!(picked.file_name().unwrap(), "Recovered-001.json");
    assert_eq!(Mix::read(&picked)?.document()?, changed.document()?);
    assert!(recovery::Recovery::open(&path)?.load()?.is_some());
    Ok(())
}
