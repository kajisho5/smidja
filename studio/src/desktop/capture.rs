//! Mono default-input takes. The audio callback only copies into reserved memory.
use super::*;
use crate::audio::MAX_FRAMES;
use anyhow::ensure;
use sdl2::audio::{AudioCallback, AudioDevice, AudioSpecDesired};
use std::path::PathBuf;

struct Capture {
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
    }
}
pub struct Recording {
    device: AudioDevice<Capture>,
    pub start: usize,
    pub delay: usize,
}
impl Recording {
    pub fn open(sdl: &sdl2::Sdl, playback: Option<&mut AudioDevice<Player>>) -> Result<Self> {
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
            device,
            start,
            delay,
        })
    }
    pub fn frames(&mut self) -> usize {
        self.device.lock().samples.len()
    }
    pub fn finish(mut self) -> Result<Vec<Frame>> {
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
        ensure!(
            !data.is_empty() && data.iter().all(|s| s.is_finite()),
            "empty or invalid take"
        );
        Ok(data.into_iter().map(|s| [s, s]).collect())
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
fn welcome() -> Result<Option<PathBuf>> {
    let sdl = sdl2::init().map_err(Error::msg)?;
    let video = sdl.video().map_err(Error::msg)?;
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
                p.notice = format!("REC  {t}s  /  R to finish");
            }
            p.recording = rec.is_some();
            texture.update(None, &p.pixels(), W * 4)?;
            prev = Some(seconds);
        }
        canvas.copy(&texture, None, None).map_err(Error::msg)?;
        canvas.present();
        let event = if seconds == Some(MAX_FRAMES / RATE as usize) {
            Event::Quit { timestamp: 0 }
        } else if let Some(e) = pump.wait_event_timeout(100) {
            e
        } else {
            continue;
        };
        let result = (|| -> Result<Option<PathBuf>> {
            if rec.is_none()
                && matches!(
                    event,
                    Event::KeyDown {
                        keycode: Some(Keycode::N),
                        repeat: false,
                        ..
                    } | Event::MouseButtonDown {
                        mouse_btn: MouseButton::Left,
                        x: 190..=560,
                        y: 150..=195,
                        ..
                    }
                )
            {
                let path = new_path()?;
                let mut m = Mix::empty();
                m.grid.snap = 2;
                m.midi_track("MIDI")?;
                m.publish_new(&path)?;
                return Ok(Some(path));
            }
            if toggle(&event) || quit(&event) {
                if let Some(r) = rec.take() {
                    let pcm = r.finish()?;
                    let path = new_path()?;
                    let mut m = Mix::empty();
                    m.add_audio(&path, "Take", &pcm, 0)?;
                    m.publish_new(&path)?;
                    return Ok(Some(path));
                }
                if !quit(&event) {
                    rec = Some(Recording::open(&sdl, None)?);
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
