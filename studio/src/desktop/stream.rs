//! SDL owns a short queue. Read-ahead happens on one worker, never under
//! the audio lock. Replacing the receiver cancels all old blocks on seek.
pub mod tracks;
use super::*;
use crate::disk::Source;
use anyhow::{bail, ensure};
use sdl2::audio::{AudioQueue, AudioSpecDesired};
use std::{
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread,
};

const CHUNK: usize = 4096;
type Block = Result<Vec<Frame>>;
struct Request {
    start: usize,
    end: usize,
    send: SyncSender<Block>,
    chunk: usize,
}
struct ReadAhead {
    generation: Option<Arc<std::sync::atomic::AtomicUsize>>,
    requests: mpsc::Sender<Request>,
    blocks: Receiver<Block>,
}
impl ReadAhead {
    fn new(mut src: Source) -> Result<Self> {
        let generation = match &src {
            Source::Tracks(m) => Some(m.generation.clone()),
            _ => None,
        };
        let (requests, rx) = mpsc::channel::<Request>();
        thread::Builder::new()
            .name("smidja-read".into())
            .spawn(move || {
                while let Ok(request) = rx.recv() {
                    // Skip obsolete seeks before opening the next recording segment.
                    let Request {
                        mut start,
                        end,
                        send,
                        chunk,
                    } = rx.try_iter().last().unwrap_or(request);
                    while start < end {
                        let n = chunk.min(end - start);
                        // While recording MIDI the cursor can pass the final clip.
                        let block = if start >= src.len() {
                            Ok(vec![[0.; 2]; n])
                        } else {
                            src.read(start, n.min(src.len() - start)).map(|mut data| {
                                data.resize(n, [0.; 2]);
                                data
                            })
                        };
                        let failed = block.is_err();
                        if send.send(block).is_err() || failed {
                            break;
                        }
                        start += n;
                    }
                }
            })?;
        Ok(Self {
            generation,
            requests,
            blocks: mpsc::channel().1,
        })
    }
    fn request(&mut self, start: usize, end: usize, chunk: usize) -> Result<()> {
        let (send, blocks) = mpsc::sync_channel(4);
        if let Some(g) = &self.generation {
            g.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        self.blocks = blocks;
        self.requests
            .send(Request {
                start,
                end,
                send,
                chunk,
            })
            .map_err(|_| anyhow::anyhow!("disk reader stopped"))
    }
}
impl Drop for ReadAhead {
    fn drop(&mut self) {
        if let Some(g) = &self.generation {
            g.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}
struct Stream {
    reader: ReadAhead,
    queue: AudioQueue<f32>,
    start: usize,
    next: usize,
    end: usize,
    playing: bool,
    running: bool,
    refills: usize,
    preview: Option<usize>,
    keyboard: Option<Box<crate::midi::input::Keyboard>>,
}
impl Stream {
    fn new(src: Source, sdl: &sdl2::Sdl, start: usize, end: usize) -> Result<Self> {
        ensure!(start < end && end <= src.len(), "invalid playback range");
        let spec = AudioSpecDesired {
            freq: Some(RATE as i32),
            channels: Some(2),
            samples: Some(512),
        };
        let queue = sdl
            .audio()
            .map_err(Error::msg)?
            .open_queue::<f32, _>(None, &spec)
            .map_err(Error::msg)?;
        ensure!(
            queue.spec().freq == RATE as i32 && queue.spec().channels == 2,
            "need 48 kHz stereo"
        );
        let mut reader = ReadAhead::new(src)?;
        reader.request(start, end, CHUNK)?;
        Ok(Self {
            reader,
            queue,
            start,
            next: start,
            end,
            playing: false,
            running: false,
            refills: 0,
            preview: None,
            keyboard: None,
        })
    }
    fn chunk(&self) -> usize {
        if self.keyboard.is_some() { 512 } else { CHUNK }
    }
    fn buffered(&self) -> usize {
        self.queue.size() as usize / size_of::<Frame>()
    }
    fn pos(&self) -> usize {
        self.preview.unwrap_or_else(|| self.next - self.buffered())
    }
    fn audition(&mut self, pcm: Vec<Frame>) -> Result<()> {
        if !self.playing {
            self.preview = Some(self.pos());
            self.queue.clear();
            self.queue
                .queue_audio(pcm.as_flattened())
                .map_err(Error::msg)?;
            self.queue.resume();
        }
        Ok(())
    }
    fn seek(&mut self, pos: usize) -> Result<()> {
        self.queue.pause();
        self.running = false;
        self.queue.clear();
        self.preview = None;
        self.next = pos.clamp(self.start, self.end);
        self.reader.request(self.next, self.end, self.chunk())
    }
    fn toggle(&mut self) -> Result<()> {
        if let Some(pos) = self.preview {
            self.seek(pos)?;
        }
        if self.playing {
            self.queue.pause();
            self.running = false;
        } else if self.pos() == self.end {
            self.seek(self.start)?;
        }
        self.playing = !self.playing;
        Ok(())
    }
    fn pump(&mut self) -> Result<()> {
        if let Some(pos) = self.preview {
            if self.buffered() > 0 {
                return Ok(());
            }
            self.seek(pos)?;
        }
        if self.running && self.buffered() == 0 && self.next < self.end {
            self.queue.pause();
            self.running = false;
            self.refills += 1;
        }
        while self.buffered() < self.chunk() * 3 && self.next < self.end {
            let mut data = match self.reader.blocks.try_recv() {
                Ok(result) => result?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => bail!("disk stream interrupted"),
            };
            let n = data.len();
            if let Some(keyboard) = &mut self.keyboard {
                keyboard.mix(data.as_flattened_mut());
            }
            for v in data.as_flattened_mut() {
                *v = v.clamp(-1., 1.)
            }
            self.queue
                .queue_audio(data.as_flattened())
                .map_err(Error::msg)?;
            self.next += n;
        }
        let buffered = self.buffered();
        if buffered == 0 && self.next == self.end {
            self.playing = false;
            self.running = false;
        } else if self.playing
            && !self.running
            && (buffered >= 2 * self.chunk() || self.next == self.end)
        {
            self.queue.resume();
            self.running = true;
        }
        Ok(())
    }
}
pub fn play(path: &Path, start: usize, end: Option<usize>, plugins: &[&str]) -> Result<()> {
    let src = Source::open_with(path, plugins)?;
    let end = end.unwrap_or(src.len());
    let sdl = sdl2::init().map_err(Error::msg)?;
    let mut stream = Stream::new(src, &sdl, start, end)?;
    stream.toggle()?;
    while stream.playing {
        stream.pump()?;
        thread::sleep(Duration::from_millis(3))
    }
    // size() counts unsubmitted samples, not the device's last hardware block.
    thread::sleep(Duration::from_secs_f64(
        stream.queue.spec().samples as f64 / RATE as f64,
    ));
    println!(
        "{}",
        serde_json::json!({"start":start,"end":end,"frames":stream.pos()-start,"refills":stream.refills})
    );
    Ok(())
}

use crate::audio::MAX_FRAMES;
use std::path::PathBuf;
use volund::view::sheet::{ALARM, VALUE};
const WIDTH: usize = 920;
const HEIGHT: usize = 356;
const SECOND: usize = RATE as usize;
#[derive(Clone)]
struct Deck {
    name: String,
    len: usize,
    pos: usize,
    playing: bool,
    first: usize,
    last: usize,
    refills: usize,
}
fn clock(frames: usize) -> String {
    let s = frames / SECOND;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        s / 3600,
        s / 60 % 60,
        s % 60,
        frames % SECOND / 48
    )
}
impl Deck {
    fn new(path: &Path, len: usize) -> Self {
        Self {
            name: short(&path.file_name().unwrap_or_default().to_string_lossy(), 45),
            len,
            pos: 0,
            playing: false,
            first: 0,
            last: len.min(MAX_FRAMES),
            refills: 0,
        }
    }
    fn mark_in(&mut self) {
        self.first = self.pos.min(self.len - 1);
        if self.last <= self.first || self.last - self.first > MAX_FRAMES {
            self.last = (self.first + MAX_FRAMES).min(self.len);
        }
    }
    fn mark_out(&mut self) {
        self.last = self.pos.max(1);
        if self.first >= self.last || self.last - self.first > MAX_FRAMES {
            self.first = self.last.saturating_sub(MAX_FRAMES);
        }
    }
    fn pixels(&self) -> Vec<u8> {
        let mut stage = Stage::new(Box::new(self.clone()), DARK, 1.);
        let mut pixels = vec![0; WIDTH * HEIGHT];
        stage.paint(&mut pixels);
        pixels.into_iter().flat_map(u32::to_ne_bytes).collect()
    }
}
impl Piece for Deck {
    fn size(&self) -> (f32, f32) {
        (WIDTH as f32, HEIGHT as f32)
    }
    fn draw(&self, to: &mut Sheet) {
        let x = |frame: usize| 32. + 856. * (frame as f64 / self.len as f64) as f32;
        to.text("SMIDJA", at(32., 38.), TITLE, INK, Side::Left);
        to.text(
            "DISK PLAYER   /   48 kHz",
            at(126., 38.),
            UNIT,
            SOFT,
            Side::Left,
        );
        to.text(&self.name, at(888., 38.), NAME, INK, Side::Right);
        to.line(at(0., 61.), at(920., 61.), 1., HINT);
        to.text(&clock(self.pos), at(32., 112.), VALUE, INK, Side::Left);
        to.text(
            &format!("/   {}", clock(self.len)),
            at(206., 112.),
            NAME,
            SOFT,
            Side::Left,
        );
        to.text(
            if self.playing {
                "Pause    Space"
            } else {
                "Play    Space"
            },
            at(888., 109.),
            TITLE,
            INK,
            Side::Right,
        );
        for n in 0..=80 {
            let x = 32. + 856. * n as f32 / 80.;
            to.line(
                at(x, if n % 10 == 0 { 143. } else { 153. }),
                at(x, 159.),
                1.,
                if n % 10 == 0 { SOFT } else { HINT },
            );
        }
        to.line(at(32., 170.), at(888., 170.), 3., HINT);
        to.line(at(x(self.first), 170.), at(x(self.last), 170.), 4., INK);
        to.line(at(x(self.pos), 138.), at(x(self.pos), 185.), 3., ALARM);
        to.text(
            "Seek on ruler    /    Left, Right  5 s    /    Shift  0.1 s    /    Home, End",
            at(32., 208.),
            UNIT,
            SOFT,
            Side::Left,
        );
        to.text(
            &format!("Refills   {}", self.refills),
            at(888., 208.),
            UNIT,
            if self.refills > 0 { ALARM } else { SOFT },
            Side::Right,
        );
        to.line(at(0., 232.), at(920., 232.), 1., HINT);
        for (label, val, x) in [
            ("IN    I", self.first, 32.),
            ("OUT    O", self.last, 201.),
            ("SELECTION", self.last - self.first, 371.),
        ] {
            to.text(label, at(x, 265.), UNIT, SOFT, Side::Left);
            to.text(&clock(val), at(x, 291.), TITLE, INK, Side::Left);
        }
        to.text(
            "Edit selection    Enter",
            at(888., 288.),
            TITLE,
            INK,
            Side::Right,
        );
        to.text("M   Edit entire source in Disk Timeline (up to 3 hours)       Enter   Copy selection to Studio (up to 15 minutes)",at(32.,330.),UNIT,SOFT,Side::Left);
    }
}

pub fn snapshot(path: &Path, out: &Path) -> Result<()> {
    let deck = Deck::new(path, Source::open(path)?.len());
    super::png_file(out, deck.pixels(), WIDTH, HEIGHT)
}
pub(super) fn run(path: &Path) -> Result<Option<PathBuf>> {
    let src = Source::open(path)?;
    let len = src.len();
    let mut deck = Deck::new(path, len);
    let sdl = sdl2::init().map_err(Error::msg)?;
    let mut stream = Stream::new(src, &sdl, 0, len)?;
    let window = sdl
        .video()
        .map_err(Error::msg)?
        .window("SMIDJA   /   Disk player", WIDTH as u32, HEIGHT as u32)
        .position_centered()
        .build()?;
    let mut canvas = window.into_canvas().software().build()?;
    let creator = canvas.texture_creator();
    let mut texture =
        creator.create_texture_streaming(PixelFormatEnum::ABGR8888, WIDTH as u32, HEIGHT as u32)?;
    let mut events = sdl.event_pump().map_err(Error::msg)?;
    let mut previous = None;
    loop {
        stream.pump()?;
        deck.pos = stream.pos();
        deck.playing = stream.playing;
        deck.refills = stream.refills;
        let state = (
            deck.pos / (SECOND / 10),
            deck.playing,
            deck.first,
            deck.last,
            deck.refills,
        );
        if previous != Some(state) {
            texture.update(None, &deck.pixels(), WIDTH * 4)?;
            previous = Some(state);
        }
        canvas.copy(&texture, None, None).map_err(Error::msg)?;
        canvas.present();
        for event in events.poll_iter() {
            if capture::quit(&event) {
                return Ok(None);
            }
            let mut step = 5 * SECOND;
            let key = match event {
                Event::KeyDown {
                    keycode: Some(k),
                    keymod,
                    repeat,
                    ..
                } => {
                    if repeat && !matches!(k, Keycode::Left | Keycode::Right) {
                        continue;
                    }
                    if keymod
                        .intersects(sdl2::keyboard::Mod::LSHIFTMOD | sdl2::keyboard::Mod::RSHIFTMOD)
                    {
                        step = SECOND / 10;
                    }
                    k
                }
                Event::MouseButtonDown {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    ..
                } => match (x, y) {
                    (720..=914, 72..=127) => Keycode::Space,
                    (24..=897, 128..=191) => {
                        stream.seek((x.clamp(32, 888) - 32) as usize * len / 856)?;
                        previous = None;
                        continue;
                    }
                    (16..=179, 240..=305) => Keycode::I,
                    (180..=350, 240..=305) => Keycode::O,
                    (646..=914, 240..=305) => Keycode::Return,
                    _ => continue,
                },
                _ => continue,
            };
            deck.pos = stream.pos();
            match key {
                Keycode::Space => stream.toggle()?,
                Keycode::Home => stream.seek(0)?,
                Keycode::End => stream.seek(len)?,
                Keycode::Left => stream.seek(deck.pos.saturating_sub(step))?,
                Keycode::Right => stream.seek(deck.pos + step)?,
                Keycode::I => deck.mark_in(),
                Keycode::O => deck.mark_out(),
                Keycode::M => {
                    drop(stream);
                    let dest = capture::new_path()?;
                    Mix::disk_session(
                        &dest,
                        &[path
                            .to_str()
                            .ok_or_else(|| anyhow::anyhow!("invalid source name"))?],
                    )?;
                    return Ok(Some(dest));
                }
                Keycode::Return => {
                    drop(stream);
                    let pcm = Source::open(path)?.read(deck.first, deck.last - deck.first)?;
                    let dest = capture::new_path()?;
                    let mut m = Mix::empty();
                    m.add_audio(&dest, "Excerpt", &pcm, 0)?;
                    m.publish_new(&dest)?;
                    return Ok(Some(dest));
                }
                _ => continue,
            }
            previous = None;
        }
        thread::sleep(Duration::from_millis(8));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readahead_discards_old_queue_even_after_eof() -> Result<()> {
        let d = tempfile::tempdir()?;
        let path = d.path().join("test.wav");
        let audio = (0..CHUNK * 20 + 31)
            .map(|i| [i as f32, -(i as f32)])
            .collect::<Vec<_>>();
        crate::audio::encode(std::fs::File::create(&path)?, &audio)?;
        let mut reader = ReadAhead::new(Source::open(&path)?)?;
        for pos in [0, 500, 1, CHUNK * 19, 2, CHUNK * 7] {
            reader.request(pos, audio.len(), CHUNK)?;
        }
        let mut got = vec![];
        for b in &reader.blocks {
            got.extend(b?)
        }
        assert_eq!(got, audio[CHUNK * 7..]);
        reader.request(53, 125, CHUNK)?;
        assert_eq!(reader.blocks.recv()??, audio[53..125]);
        Ok(())
    }
    #[test]
    fn selection_always_fits_the_editor() {
        let mut deck = Deck::new(Path::new("source"), MAX_FRAMES * 4);
        deck.pos = deck.len;
        deck.mark_out();
        assert_eq!((deck.first, deck.last), (deck.len - MAX_FRAMES, deck.len));
        deck.mark_in();
        assert_eq!((deck.first, deck.last), (deck.len - 1, deck.len));
        deck.pos = 100;
        deck.mark_in();
        assert_eq!((deck.first, deck.last), (100, 100 + MAX_FRAMES));
        deck.pos = 0;
        deck.mark_out();
        assert_eq!((deck.first, deck.last), (0, 1));
    }
}
