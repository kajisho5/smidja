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
    assert_eq!(part.notes.len(), 1);
    let n = part.notes[0];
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
            Keycode::Escape,
        ] {
            std::thread::sleep(Duration::from_millis(100));
            sender.push_event(key(k)).unwrap();
        }
    });
    let created = stream::run(Path::new("keys-001.wav"))?.unwrap();
    controller.join().unwrap();
    let slice = Mix::read(&created)?;
    assert_eq!(slice.render(&created, &[])?.master, pcm[..240000]);
    Ok(())
}
