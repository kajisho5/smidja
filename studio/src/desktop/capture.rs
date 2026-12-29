//! Mono default-input takes. The audio callback only copies into reserved memory.
use super::*;
use crate::audio::MAX_FRAMES;
use anyhow::ensure;
use sdl2::audio::{AudioCallback, AudioDevice, AudioSpecDesired};
use std::path::PathBuf;

struct Capture {
    mirror: Option<std::sync::mpsc::SyncSender<partial::Packet>>,
    samples: Vec<f32>,
    limit: usize,
    skip: usize,
}
impl AudioCallback for Capture {
    type Channel = f32;
    fn callback(&mut self, input: &mut [f32]) {
        let skip = self.skip.min(input.len());
        self.skip -= skip;
        let input = &input[skip..];
        let count = (self.limit - self.samples.len()).min(input.len());
        self.samples.extend_from_slice(&input[..count]);
        // Keep recording in RAM even if the backup device stalls. Stop
        // mirroring after the first missed packet so timing never jumps.
        if let Some(tx) = &self.mirror {
            for part in input[..count].chunks(partial::PACKET) {
                let mut packet = [0.; partial::PACKET];
                packet[..part.len()].copy_from_slice(part);
                if !part.iter().all(|s| s.is_finite()) || tx.try_send((packet, part.len())).is_err()
                {
                    self.mirror = None;
                    break;
                }
            }
        }
    }
}
pub struct Recording {
    backup: std::thread::JoinHandle<Result<partial::Partial>>,
    device: AudioDevice<Capture>,
    pub start: usize,
    pub delay: usize,
}
impl Recording {
    pub fn open(
        sdl: &sdl2::Sdl,
        playback: Option<&mut AudioDevice<Player>>,
        path: &Path,
    ) -> Result<Self> {
        let limit = MAX_FRAMES;
        let spec = AudioSpecDesired {
            freq: Some(RATE as i32),
            channels: Some(1),
            samples: Some(512),
        };
        let mut device = sdl
            .audio()
            .map_err(Error::msg)?
            .open_capture(None, &spec, move |_| Capture {
                mirror: None,
                samples: Vec::with_capacity(limit),
                skip: 0,
                limit,
            })
            .map_err(Error::msg)?;
        ensure!(
            device.spec().freq == RATE as i32 && device.spec().channels == 1,
            "need 48 kHz mono input"
        );
        // Never read the calibration file while holding the playback lock.
        let delay = if playback.is_some() {
            let audio = sdl.audio().map_err(Error::msg)?;
            latency::offset(&audio, device.spec().samples)?
        } else {
            0
        };
        let (tx, rx) = std::sync::mpsc::sync_channel(256);
        let backup = partial::writer(path, rx, Ok)?;
        device.lock().mirror = Some(tx);
        let mut player = playback.map(|p| p.lock());
        let start = player.as_ref().map_or(0, |p| p.cursor.frame);
        ensure!(start < MAX_FRAMES, "Record before 15:00");
        device.lock().limit = MAX_FRAMES - start;
        if let Some(p) = player.as_mut() {
            device.lock().skip = p.monitor.begin_take(start) + delay;
            p.cursor.playing = p.graph.as_ref().is_some_and(|g| start < g.frames);
        }
        device.resume();
        Ok(Self {
            backup,
            device,
            start,
            delay,
        })
    }
    pub fn frames(&mut self) -> usize {
        self.device.lock().samples.len()
    }
    pub fn backup_stopped(&mut self) -> bool {
        self.device.lock().mirror.is_none()
    }
    pub fn finish(mut self) -> Result<(Vec<Frame>, Option<partial::Partial>)> {
        if self.delay > 0 {
            let target = (self.frames() + self.delay).min(MAX_FRAMES - self.start);
            let now = std::time::Instant::now();
            while self.frames() < target {
                ensure!(
                    now.elapsed() < Duration::from_secs(2),
                    "capture stalled after stop"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            let mut capture = self.device.lock();
            capture.limit = target;
            capture.samples.truncate(target);
        }
        let data = self.device.close_and_get_callback().samples;
        let backup = match self.backup.join() {
            Ok(Ok(part)) => Some(part),
            other => {
                eprintln!(
                    "Mic checkpoint unavailable, keeping memory take: {}",
                    match other {
                        Ok(Err(e)) => e.to_string(),
                        _ => "writer stopped".into(),
                    }
                );
                None
            }
        };
        ensure!(
            !data.is_empty() && data.iter().all(|s| s.is_finite()),
            "empty or invalid take"
        );
        Ok((data.into_iter().map(|s| [s, s]).collect(), backup))
    }
}
pub fn toggle(event: &Event) -> bool {
    matches!(
        event,
        Event::KeyDown {
            keycode: Some(Keycode::R),
            repeat: false,
            ..
        } | Event::MouseButtonDown {
            mouse_btn: MouseButton::Left,
            x: 115..=199,
            y: 10..=70,
            ..
        }
    )
}
pub fn quit(event: &Event) -> bool {
    matches!(
        event,
        Event::Quit { .. }
            | Event::KeyDown {
                keycode: Some(Keycode::Escape),
                ..
            }
    )
}

pub(super) fn new_path() -> Result<PathBuf> {
    for i in 1..=9999 {
        let dir = std::env::current_dir()?.join(format!("Session-{i:03}"));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir.join("mix.json")),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    anyhow::bail!("no free session directory")
}
fn open_file(file: &str) -> Result<PathBuf> {
    let p = Path::new(file);
    if p.is_dir() {
        return Ok(p.to_owned());
    }
    if p.file_name().is_some_and(|v| v == "recording.json")
        && p.with_file_name("part-000001").is_dir()
    {
        return Ok(p.canonicalize()?.parent().unwrap().to_owned());
    }
    if p.extension().is_some_and(|v| v.eq_ignore_ascii_case("wav"))
        && p.is_file()
        && hound::WavReader::open(p).is_ok_and(|r| r.duration() as usize > MAX_FRAMES)
    {
        return Ok(p.to_owned());
    }
    if p.extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("json"))
    {
        return Ok(p.to_owned());
    }
    if crate::midi::is_midi(p) {
        let mut m = Mix::empty();
        m.import_midi(p)?;
        let path = new_path()?;
        m.publish_new(&path)?;
        return Ok(path);
    }
    let pcm = crate::media::import(p)?;
    let path = new_path()?;
    let mut m = Mix::empty();
    m.add_audio(
        &path,
        p.file_stem().and_then(|s| s.to_str()).unwrap_or("Audio"),
        &pcm,
        0,
    )?;
    m.publish_new(&path)?;
    Ok(path)
}
pub fn launch(file: Option<&str>, plugins: &[&str]) -> Result<()> {
    if let Some(file) = file {
        return start(&open_file(file)?, plugins);
    }
    loop {
        let Some(path) = welcome()? else {
            return Ok(());
        };
        match start(&path, plugins) {
            Ok(()) => return Ok(()),
            Err(e) => {
                eprintln!("open: {e:#}");
                sdl2::messagebox::show_simple_message_box(
                    sdl2::messagebox::MessageBoxFlag::ERROR,
                    "Cannot open session",
                    &e.to_string(),
                    None,
                )
                .ok();
            }
        }
    }
}
pub fn disk(path: &Path, plugins: &[&str]) -> Result<()> {
    if let Some(path) = stream::run(path)? {
        start(&path, plugins)?
    }
    Ok(())
}
fn start(path: &Path, plugins: &[&str]) -> Result<()> {
    if path.is_dir()
        || path
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("wav"))
    {
        return disk(path, plugins);
    }
    let m = Mix::read(path)?;
    if m.on_disk() {
        return stream::tracks::run(path, m, plugins);
    }
    let result = m.render(path, plugins)?;
    println!("session {}", path.display());
    run(&m, Player::new(&m, result), Some((path, plugins)))
}
pub fn home(plugins: &[&str]) -> Result<()> {
    let folder = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| anyhow::anyhow!("need an absolute HOME directory"))?
        .join("Music/SMIDJA");
    std::fs::create_dir_all(&folder)?;
    // Resolve explicitly supplied CLAPs before leaving the launch directory.
    let paths = plugins
        .iter()
        .map(|path| {
            std::fs::canonicalize(path)?
                .into_os_string()
                .into_string()
                .map_err(|_| anyhow::anyhow!("invalid plugin path"))
        })
        .collect::<Result<Vec<_>>>()?;
    std::env::set_current_dir(folder)?;
    launch(None, &paths.iter().map(String::as_str).collect::<Vec<_>>())
}

const CHOICES: [(Keycode, &str, &str, &str); 6] = [
    (
        Keycode::D,
        "D",
        "Open demo",
        "Copy the included score into a new session. Space to play.",
    ),
    (
        Keycode::N,
        "N",
        "New MIDI track",
        "Start with an empty piano roll.",
    ),
    (
        Keycode::R,
        "R",
        "Record audio",
        "Use the default microphone. Press R again to finish.",
    ),
    (
        Keycode::F2,
        "F2",
        "Open sessions",
        "Browse saved edits, autosaves and partial recordings.",
    ),
    (
        Keycode::F1,
        "F1",
        "Quick guide",
        "Playback, editing, saving and WAV export.",
    ),
    (
        Keycode::F8,
        "F8",
        "Draft a bug report",
        "Local Markdown only. No project data or automatic upload.",
    ),
];
const FIRST: i32 = 210;
const STEP: i32 = 53;

pub(super) fn draw_welcome(to: &mut Sheet, p: &Panel) {
    use volund::view::sheet::ALARM;
    to.text(
        concat!("v", env!("CARGO_PKG_VERSION")),
        at(998., 38.),
        NAME,
        SOFT,
        Side::Right,
    );
    to.line(at(24., 78.), at(1000., 78.), 1., HINT);
    to.text(
        "Drop a file or recording folder here",
        at(106., 141.),
        TITLE,
        INK,
        Side::Left,
    );
    to.text(
        "WAV   /   FLAC   /   MP3   /   OGG   /   MIDI   /   MusicXML   /   JSON",
        at(106., 173.),
        NAME,
        SOFT,
        Side::Left,
    );
    for (i, &(_, key, label, hint)) in CHOICES.iter().enumerate() {
        let y = (FIRST + i as i32 * STEP) as f32;
        let active = !p.recording || key == "R";
        to.line(at(106., y), at(918., y), 1., HINT);
        to.text(
            key,
            at(111., y + 37.),
            NAME,
            if active { ALARM } else { HINT },
            Side::Left,
        );
        to.text(
            if p.recording && key == "R" {
                "Stop recording"
            } else {
                label
            },
            at(170., y + 37.),
            NAME,
            if active { INK } else { HINT },
            Side::Left,
        );
        to.text(
            hint,
            at(387., y + 37.),
            NAME,
            if active { SOFT } else { HINT },
            Side::Left,
        );
    }
    to.line(at(106., 528.), at(918., 528.), 1., HINT);
    let location = std::env::current_dir()
        .ok()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    to.text(
        &short(&format!("New sessions and reports    /    {location}"), 100),
        at(106., 573.),
        UNIT,
        SOFT,
        Side::Left,
    );
    to.text(&short(&p.notice, 90), at(106., 614.), NAME, INK, Side::Left);
}

fn choice(e: &Event) -> Option<Keycode> {
    match *e {
        Event::KeyDown {
            keycode,
            repeat: false,
            ..
        } => keycode,
        Event::MouseButtonDown {
            mouse_btn: MouseButton::Left,
            x: 106..=918,
            y,
            ..
        } if y >= FIRST => CHOICES
            .get(((y - FIRST) / STEP) as usize)
            .map(|item| item.0),
        _ => None,
    }
}
fn demo() -> Result<PathBuf> {
    let path = new_path()?;
    let score = path.with_file_name("tempo.musicxml");
    crate::project::publish(&score, false, |f| {
        use std::io::Write;
        Ok(f.write_all(include_bytes!("../../examples/tempo.musicxml"))?)
    })?;
    Mix::disk_session(
        &path,
        &[score
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("invalid project path"))?],
    )?;
    Ok(path)
}
fn draft() -> Result<String> {
    for i in 1..=9999 {
        let file = format!("SMIDJA-report-{i:03}.md");
        if !Path::new(&file).try_exists()? {
            crate::release::report(Path::new(&file))?;
            return Ok(format!("Saved   {file}    /    Review it before sharing."));
        }
    }
    anyhow::bail!("no free report name")
}
pub(super) fn welcome() -> Result<Option<PathBuf>> {
    let sdl = sdl2::init().map_err(Error::msg)?;
    let video = video_output(&sdl)?;
    let window = video
        .window("SMIDJA   /   New session", W as u32, H as u32)
        .position_centered()
        .build()?;
    let mut canvas = window.into_canvas().software().build()?;
    let creator = canvas.texture_creator();
    let mut texture =
        creator.create_texture_streaming(PixelFormatEnum::ABGR8888, W as u32, H as u32)?;
    let mut pump = sdl.event_pump().map_err(Error::msg)?;
    let mut rec: Option<Recording> = None;
    let mut p = Panel::default();
    let mut prev = None;
    loop {
        let seconds = rec.as_mut().map(|r| r.frames() / RATE as usize);
        if prev != Some(seconds) {
            if let Some(t) = seconds {
                p.notice = if rec.as_mut().is_some_and(Recording::backup_stopped) {
                    format!("REC {t}s / backup stopped / R to finish")
                } else {
                    format!("REC  {t}s  /  R to finish")
                };
            }
            p.recording = rec.is_some();
            texture.update(None, &p.pixels(), W * 4)?;
            prev = Some(seconds);
            canvas.copy(&texture, None, None).map_err(Error::msg)?;
            canvas.present();
        }
        let event = if seconds == Some(MAX_FRAMES / RATE as usize) {
            Event::Quit { timestamp: 0 }
        } else if let Some(e) = pump.wait_event_timeout(100) {
            e
        } else {
            continue;
        };
        if invalidates_view(&event) {
            prev = None;
        }
        if p.browser.is_some() {
            match event {
                Event::Quit { .. } => return Ok(None),
                Event::KeyDown {
                    keycode: Some(Keycode::Escape | Keycode::F2),
                    ..
                }
                | Event::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    x: 822..=950,
                    y: 85..=148,
                    ..
                } => {
                    p.browser = None;
                    p.notice.clear();
                }
                _ => {
                    let list = p.browser.as_mut().unwrap();
                    if matches!(event, Event::KeyDown { .. } | Event::MouseButtonDown { .. }) {
                        p.notice.clear();
                    }
                    match list.handle(&event) {
                        Ok(Some(path)) => return Ok(Some(path)),
                        Ok(None) => {}
                        Err(e) => p.notice = e.to_string(),
                    }
                }
            }
            prev = None;
            continue;
        }
        let result = (|| -> Result<Option<PathBuf>> {
            let action = choice(&event);
            if rec.is_none() {
                match action {
                    Some(Keycode::D) => return demo().map(Some),
                    Some(Keycode::F2) => {
                        p.browser = Some(browser::Browser::scan()?);
                        p.notice.clear();
                        prev = None;
                    }
                    Some(Keycode::F1) => {
                        sdl2::messagebox::show_simple_message_box(
                            sdl2::messagebox::MessageBoxFlag::INFORMATION,
                            "SMIDJA / First session",
                            "F2 opens sessions and recovery.\nD opens a fresh copy of the demo. Press Space to play or pause.\nP opens the piano roll. T returns to the tracks.\nZ undoes an edit. Y redoes it.\nS saves a new session file. E exports a WAV beside the session.\nPress Esc to close. See Manual.md for more shortcuts.",
                            Some(canvas.window()),
                        )?;
                    }
                    Some(Keycode::F8) => {
                        p.notice = draft()?;
                        prev = None;
                    }
                    _ => {}
                }
            }
            if rec.is_none() && action == Some(Keycode::N) {
                let path = new_path()?;
                let mut m = Mix::empty();
                m.grid.snap = 2;
                m.midi_track("MIDI")?;
                m.publish_new(&path)?;
                return Ok(Some(path));
            }
            if action == Some(Keycode::R) || toggle(&event) || quit(&event) {
                if let Some(r) = rec.take() {
                    let (pcm, backup) = r.finish()?;
                    let path = new_path()?;
                    let mut m = Mix::empty();
                    m.add_audio(&path, "Take", &pcm, 0)?;
                    m.publish_new(&path)?;
                    if let Some(temp) = backup
                        && let Err(e) = temp.discard()
                    {
                        eprintln!("Mic checkpoint: {e}");
                    }
                    return Ok(Some(path));
                }
                if !quit(&event) {
                    rec = Some(Recording::open(&sdl, None, Path::new("mix.json"))?);
                }
            } else if rec.is_none()
                && let Event::DropFile { ref filename, .. } = event
            {
                return open_file(filename).map(Some);
            }
            Ok(None)
        })();
        match result {
            Ok(Some(path)) => return Ok(Some(path)),
            Ok(None) if quit(&event) => return Ok(None),
            Ok(None) => {}
            Err(e) => {
                eprintln!("{e:#}");
                p.notice = e.to_string();
                prev = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn count_in_is_excluded_even_across_input_boundaries() {
        let mut c = Capture {
            mirror: None,
            samples: Vec::with_capacity(4),
            limit: 4,
            skip: 5,
        };
        c.callback(&mut [1.; 3]);
        c.callback(&mut [1., 1., 0.2, 0.3, 0.4]);
        c.callback(&mut [0.5, 0.6, 0.7]);
        assert_eq!(c.samples, [0.2, 0.3, 0.4, 0.5]);
    }
}
