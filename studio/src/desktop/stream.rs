//! SDL owns a short queue. Read-ahead happens on one worker, never under
//! the audio lock. Replacing the receiver cancels all old blocks on seek.
mod headphones;
mod microphone;
mod write;
use crate::{mix::grid::Grid, monitor};
pub mod screen;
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
    cycle: Option<Cycle>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cycle {
    first: usize,
    last: usize,
}
impl Cycle {
    fn length(self) -> usize {
        self.last - self.first
    }
    fn map(self, at: usize) -> usize {
        self.first + at.saturating_sub(self.first) % self.length()
    }
}
// Transport time is monotone even across wraps. Only source reads and
// cursor drawing wrap. Each reader caches at most one minute of loop PCM.
fn render_chunk(
    src: &mut Source,
    mut at: usize,
    n: usize,
    cycle: Option<Cycle>,
    cache: &mut Vec<Frame>,
) -> Block {
    // Forward contiguous reads directly. Avoid a second allocation/copy for
    // every block of ordinary (non-looping) playback.
    if cycle.is_none() && at < src.len() && n <= src.len() - at {
        return src.read(at, n);
    }
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let left = n - out.len();
        let (pos, count) = match cycle {
            Some(c) => {
                let pos = c.map(at);
                let len = left.min(c.last - pos);
                let i = pos - c.first;
                if cache.len() >= i + len {
                    out.extend_from_slice(&cache[i..i + len]);
                    at += len;
                    continue;
                }
                (pos, len)
            }
            None => (at, left),
        };
        let before = out.len();
        if pos < src.len() {
            out.extend(src.read(pos, count.min(src.len() - pos))?);
        }
        out.resize(before + count, [0.; 2]);
        if let Some(c) = cycle
            && c.length() <= SECOND * 60
            && pos == c.first + cache.len()
        {
            cache.extend_from_slice(&out[before..]);
        }
        at += count;
    }
    Ok(out)
}
struct ReadAhead {
    revision: Arc<std::sync::atomic::AtomicUsize>,
    generation: Option<Arc<std::sync::atomic::AtomicUsize>>,
    requests: mpsc::Sender<Request>,
    blocks: Receiver<Block>,
}
impl ReadAhead {
    // Invalidate cached loop PCM without rewinding the running DSP graph.
    fn changed(&self) {
        self.revision
            .fetch_add(1, std::sync::atomic::Ordering::Release);
    }
    fn new(mut src: Source) -> Result<Self> {
        let generation = match &src {
            Source::Tracks(m) => Some(m.generation.clone()),
            _ => None,
        };
        let (requests, rx) = mpsc::channel::<Request>();
        let revision = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let edits = revision.clone();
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
                        cycle,
                    } = rx.try_iter().last().unwrap_or(request);
                    let mut cache = Vec::new();
                    let mut seen = 0;
                    while start < end {
                        if cycle.is_some() {
                            let now = edits.load(std::sync::atomic::Ordering::Acquire);
                            if now != seen {
                                cache.clear();
                                seen = now;
                            }
                        }
                        let n = chunk.min(end - start);
                        let block = render_chunk(&mut src, start, n, cycle, &mut cache);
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
            revision,
            requests,
            blocks: mpsc::channel().1,
        })
    }
    fn request(&mut self, start: usize, end: usize, chunk: usize) -> Result<()> {
        self.range(start, end, chunk, None)
    }
    fn range(
        &mut self,
        start: usize,
        end: usize,
        chunk: usize,
        cycle: Option<Cycle>,
    ) -> Result<()> {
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
                cycle,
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
struct Replacement {
    reader: ReadAhead,
    at: usize,
    end: usize,
}
fn dissolve(old: &[Frame], new: &mut [Frame]) {
    let n = 480.min(old.len()).min(new.len());
    for (i, (a, b)) in old.iter().zip(new).take(n).enumerate() {
        let t = (i + 1) as f32 / n as f32;
        for ch in 0..2 {
            b[ch] = a[ch] + (b[ch] - a[ch]) * t;
        }
    }
}
#[derive(Default)]
struct Cue {
    grid: Grid,
    click: bool,
    count: bool,
    lead_grid: Grid,
    start: usize,
    lead: usize,
    remaining: usize,
}
impl Cue {
    fn arm(&mut self, at: usize) -> usize {
        self.start = at;
        self.lead_grid = monitor::count_grid(self.grid, at);
        self.lead = if self.count {
            self.lead_grid.at(self.lead_grid.beats as usize, 1)
        } else {
            0
        };
        self.remaining = self.lead;
        self.lead
    }
    fn preroll(&mut self, chunk: usize) -> Vec<Frame> {
        let n = chunk.min(self.remaining);
        let mut data = vec![[0.; 2]; n];
        monitor::ticks(
            self.lead_grid,
            self.lead - self.remaining,
            data.as_flattened_mut(),
        );
        self.remaining -= n;
        data
    }
    fn overlay(&self, mut at: usize, cycle: Option<Cycle>, mut output: &mut [Frame]) {
        if !self.click {
            return;
        }
        while !output.is_empty() {
            let pos = cycle.map_or(at, |c| c.map(at));
            let n = cycle.map_or(output.len(), |c| output.len().min(c.last - pos));
            let (part, tail) = output.split_at_mut(n);
            monitor::ticks(self.grid, pos, part.as_flattened_mut());
            at += n;
            output = tail;
        }
    }
}
struct Stream {
    cue: Cue,
    screen: screen::Screen,
    cycle: Option<Cycle>,
    pending: Option<Replacement>,
    swap_error: Option<String>,
    swaps: usize,
    reader: ReadAhead,
    queue: AudioQueue<f32>,
    phones: Option<headphones::Feed>,
    automating: bool,
    start: usize,
    next: usize,
    end: usize,
    playing: bool,
    running: bool,
    refills: usize,
    preview: Option<usize>,
    keyboard: Option<Vec<crate::midi::input::Keyboard>>,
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
            screen: Default::default(),
            cue: Cue::default(),
            cycle: None,
            pending: None,
            swaps: 0,
            swap_error: None,
            queue,
            phones: None,
            automating: false,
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
        if self.keyboard.is_some() || self.automating {
            512
        } else {
            CHUNK
        }
    }
    fn buffered(&self) -> usize {
        self.queue.size() as usize / size_of::<Frame>()
    }
    fn elapsed(&self) -> usize {
        self.next
            .saturating_sub(self.buffered())
            .max(self.cue.start)
    }
    fn lead_left(&self) -> usize {
        self.cue.remaining + self.buffered().saturating_sub(self.next - self.cue.start)
    }
    fn pos(&self) -> usize {
        self.preview.unwrap_or_else(|| {
            let at = self.elapsed();
            self.cycle.map_or(at, |c| c.map(at))
        })
    }
    fn audition(&mut self, pcm: Vec<Frame>) -> Result<()> {
        if !self.playing {
            self.tap();
            self.screen.clear();
            self.preview = Some(self.pos());
            self.queue.clear();
            self.queue
                .queue_audio(pcm.as_flattened())
                .map_err(Error::msg)?;
            self.queue.resume();
        }
        Ok(())
    }
    fn replace(&mut self, mut reader: ReadAhead, end: usize, pos: usize) -> Result<()> {
        if self.playing && self.cycle.is_none() && self.next >= end.min(self.end) {
            // Never throw away audio SDL has already accepted. If the
            // replacement has a longer tail, continue from the queue edge.
            if self.next < end {
                reader.request(self.next, end, self.chunk())?;
                self.reader = reader;
                self.end = end;
                self.pending = None;
            } else {
                self.end = self.next;
                self.pending = Some(Replacement {
                    reader,
                    at: self.next,
                    end,
                });
            }
            return Ok(());
        }
        if self.playing {
            reader.range(
                self.next,
                if self.cycle.is_some() {
                    usize::MAX
                } else {
                    end
                },
                self.chunk(),
                self.cycle,
            )?;
            self.pending = Some(Replacement {
                reader,
                at: self.next,
                end,
            });
            return Ok(());
        }
        self.pending = None;
        self.reader = reader;
        self.end = end;
        self.seek(pos)
    }
    // Never wait for a replacement on the playback path. Discard any
    // obsolete prefix produced while its graph was warming up.
    fn swap(&mut self, data: &mut Vec<Frame>) -> Result<()> {
        let Some(p) = &mut self.pending else {
            return Ok(());
        };
        while p.at <= self.next {
            let mut new = match p.reader.blocks.try_recv() {
                Ok(v) => v?,
                Err(TryRecvError::Empty) => return Ok(()),
                Err(TryRecvError::Disconnected) => bail!("FX stream interrupted"),
            };
            if p.at == self.next {
                dissolve(data, &mut new);
                *data = new;
                let ready = self.pending.take().unwrap();
                self.reader = ready.reader;
                self.end = ready.end;
                self.swaps += 1;
                break;
            }
            p.at += new.len();
        }
        Ok(())
    }
    fn tap(&mut self) {
        self.screen.sync(self.buffered(), self.next, self.cycle);
    }
    fn activate(&mut self) {
        if let Some(p) = self.pending.take() {
            self.reader = p.reader;
            self.end = p.end;
        }
    }
    fn seek(&mut self, pos: usize) -> Result<()> {
        self.activate();
        self.queue.pause();
        self.tap();
        self.screen.clear();
        self.running = false;
        self.queue.clear();
        self.preview = None;
        self.next = match self.cycle {
            Some(c) if !(c.first..c.last).contains(&pos) => c.first,
            _ => pos.clamp(self.start, self.end),
        };
        self.cue.start = self.next;
        self.cue.remaining = 0;
        self.reader
            .range(self.next, self.horizon(), self.chunk(), self.cycle)
    }
    fn horizon(&self) -> usize {
        if self.cycle.is_some() {
            usize::MAX
        } else {
            self.end
        }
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
        self.tap();
        if let Some(pos) = self.preview {
            if self.buffered() > 0 {
                return Ok(());
            }
            self.seek(pos)?;
        }
        if self.running && self.buffered() == 0 && self.next < self.horizon() {
            self.queue.pause();
            self.running = false;
            self.refills += 1;
        }
        while self.buffered() < self.chunk() * 3 && self.next < self.horizon() {
            if self.cue.remaining > 0 {
                // Keep the count out of both the song clock and the screen mix.
                let lead = self.cue.preroll(self.chunk());
                if let Some(feed) = &self.phones {
                    feed.push(&lead);
                }
                self.queue
                    .queue_audio(lead.as_flattened())
                    .map_err(Error::msg)?;
                continue;
            }
            let mut data = match self.reader.blocks.try_recv() {
                Ok(result) => result?,
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => bail!("disk stream interrupted"),
            };
            if let Err(e) = self.swap(&mut data) {
                self.pending = None;
                self.swap_error = Some(e.to_string());
            }
            let n = data.len();
            if let Some(keyboard) = &mut self.keyboard {
                for port in keyboard {
                    port.mix(data.as_flattened_mut());
                }
            }
            for v in data.as_flattened_mut() {
                *v = v.clamp(-1., 1.)
            }
            self.screen.push(&data);
            self.cue.overlay(self.next, self.cycle, &mut data);
            if let Some(feed) = &self.phones {
                feed.push(&data);
            }
            self.queue
                .queue_audio(data.as_flattened())
                .map_err(Error::msg)?;
            self.next += n;
        }
        let buffered = self.buffered();
        if buffered == 0 && self.next == self.horizon() {
            self.playing = false;
            self.running = false;
            if self.pending.is_some() {
                self.seek(self.end)?;
            }
        } else if self.playing
            && !self.running
            && (buffered >= 2 * self.chunk() || self.next == self.horizon())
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
    let window = video_output(&sdl)?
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
            canvas.copy(&texture, None, None).map_err(Error::msg)?;
            canvas.present();
        }
        for event in events.poll_iter() {
            if invalidates_view(&event) {
                previous = None;
            }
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

#[cfg(test)]
mod cycle_tests {
    use super::*;
    #[test]
    fn wraps_within_and_across_blocks_without_drift() -> Result<()> {
        let d = tempfile::tempdir()?;
        let path = d.path().join("wrap.wav");
        let pcm = (0..8192).map(|i| [i as f32 / 8192.; 2]).collect::<Vec<_>>();
        crate::audio::encode(std::fs::File::create(&path)?, &pcm)?;
        let mut reader = ReadAhead::new(Source::open(&path)?)?;
        for cycle in [
            Cycle {
                first: 992,
                last: 1543,
            },
            Cycle {
                first: 3,
                last: 7535,
            },
        ] {
            let from = cycle.last - 123;
            let to = from + CHUNK * 40 + 31;
            reader.range(from, to, CHUNK, Some(cycle))?;
            let mut cursor = from;
            for block in &reader.blocks {
                for x in block? {
                    assert_eq!(x, pcm[cycle.map(cursor)]);
                    cursor += 1;
                }
            }
            assert_eq!(cursor, to);
        }
        Ok(())
    }
    #[test]
    fn crossfade_is_linear_and_ends_on_new_signal() {
        let mut new = vec![[1., -1.]; CHUNK];
        dissolve(&vec![[-1., 1.]; CHUNK], &mut new);
        assert!(new[0][0] < -0.99);
        assert_eq!(new[239], [0.; 2]);
        assert_eq!(new[479], [1., -1.]);
        assert_eq!(new[480], [1., -1.]);
    }
}
#[cfg(test)]
pub(super) fn check_live(sdl: &sdl2::Sdl, path: &Path, plugins: &[&str]) -> Result<()> {
    use crate::mix::multitrack::Mixer;
    let mut m = Mix::read(path)?;
    let mixer = Mixer::open(path, &m, true, plugins)?;
    let mut p = Stream::new(Source::Tracks(mixer), sdl, 0, SECOND)?;
    let c = Cycle {
        first: 1602,
        last: 8117,
    };
    p.cycle = Some(c);
    p.seek(c.first)?;
    p.toggle()?;
    let wait = |p: &mut Stream, target: usize| -> Result<()> {
        let start = std::time::Instant::now();
        while p.next < target {
            ensure!(start.elapsed() < Duration::from_secs(4), "timeout");
            p.pump()?;
            assert!(p.playing);
            assert!((c.first..c.last).contains(&p.pos()));
            thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    };
    wait(&mut p, CHUNK * 5)?;
    for i in 1..=6 {
        let node = m.nodes.iter_mut().find(|n| n.insert.is_some()).unwrap();
        if i <= 4 {
            node.insert.as_mut().unwrap().bypassed = i % 2 != 0;
        } else {
            node.insert = Some(crate::insert::Insert::from_path(Path::new(
                plugins[usize::from(i == 5)],
            ))?);
        }
        let mixer = Mixer::open(path, &m, false, plugins)?;
        let end = mixer.len;
        let next = p.next;
        p.replace(ReadAhead::new(Source::Tracks(mixer))?, end, p.pos())?;
        assert!(p.running && p.next == next);
        wait(&mut p, next + CHUNK * 4)?;
        assert_eq!(p.swaps, i);
        assert_eq!(p.refills, 0);
    }
    Ok(())
}

#[cfg(test)]
mod cue_tests {
    use super::*;
    #[test]
    fn count_uses_punch_meter_and_tempo_and_wraps_on_grid() -> Result<()> {
        let mut cue = Cue {
            click: true,
            count: true,
            ..Default::default()
        };
        cue.grid.set_meter(3840, 5, 8)?;
        cue.grid.set(3840, Some(80))?;
        cue.grid.set(4800, Some(100))?;
        let start = cue.grid.frame(3840);
        assert_eq!(cue.arm(start), 90000);
        let mut count = Vec::new();
        while cue.remaining > 0 {
            count.extend(cue.preroll(512));
        }
        assert_eq!(count.len(), 90000);
        assert_eq!(count[0][0], 0.27);
        assert_eq!(count[18000][0], 0.17);
        assert_eq!(count[72000][0], 0.17);
        let cycle = Cycle {
            first: start,
            last: cue.grid.frame(6240),
        };
        let mut beats = vec![[0.; 2]; cycle.length() * 2];
        cue.overlay(start, Some(cycle), &mut beats);
        assert_eq!(&beats[..cycle.length()], &beats[cycle.length()..]);
        let mut chunks = vec![[0.; 2]; beats.len()];
        for (i, block) in chunks.chunks_mut(513).enumerate() {
            cue.overlay(start + i * 513, Some(cycle), block);
        }
        assert_eq!(beats, chunks);
        cue.count = false;
        assert_eq!(cue.arm(start), 0);
        Ok(())
    }
}
