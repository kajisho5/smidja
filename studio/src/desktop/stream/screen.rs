//! Capture only played PCM and the editor surface. Video never holds up
//! audio. Missing screen updates hold the last picture at export.
use super::*;
use anyhow::Context;
use std::{
    collections::VecDeque,
    fs::File,
    io::{BufWriter, Write},
};
const STEP: usize = 1600;
type Picture = (usize, Arc<Vec<u8>>, i32);
type Worker = thread::JoinHandle<Result<usize>>;

struct Recorder {
    dir: PathBuf,
    sound: SyncSender<Vec<Frame>>,
    picture: SyncSender<Picture>,
    audio: Worker,
    video: Worker,
    next: usize,
    sent: usize,
    lost: bool,
}
fn sound(dir: PathBuf, rx: Receiver<Vec<Frame>>) -> Result<usize> {
    let file = File::create_new(dir.join("playback.wav"))?;
    let mut w = hound::WavWriter::new(
        BufWriter::new(file),
        hound::WavSpec {
            channels: 2,
            sample_rate: RATE,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )?;
    let mut total = 0;
    for buf in rx {
        for &s in buf.as_flattened() {
            w.write_sample(s)?;
        }
        total += buf.len();
        if total % SECOND < buf.len() {
            w.flush()?;
        }
    }
    w.finalize()?;
    Ok(total)
}
fn pictures(dir: PathBuf, rx: Receiver<Picture>) -> Result<usize> {
    let mut log = BufWriter::new(File::create_new(dir.join("screen.jsonl"))?);
    let mut previous = Arc::new(Vec::new());
    let mut id = 0;
    let mut count = 0;
    for (frame, rgba, x) in rx {
        if !Arc::ptr_eq(&previous, &rgba) {
            id += 1;
            png_file(&dir.join(format!("{id}.png")), rgba.as_ref().clone(), W, H)?;
            previous = rgba;
        }
        writeln!(log, "[{frame},{id},{x}]")?;
        count += 1;
    }
    log.flush()?;
    Ok(count)
}
#[derive(Default)]
pub(super) struct Screen {
    // Mirror only the bounded, not-yet-played SDL output. A seek discards
    // exactly this suffix, not the PCM already heard.
    queue: VecDeque<Frame>,
    rec: Option<Recorder>,
    view: Option<(Arc<Vec<u8>>, transport::Scale, bool)>,
}
impl Screen {
    pub fn view(&mut self, pixels: Arc<Vec<u8>>, scale: transport::Scale, rack: bool) {
        self.view = Some((pixels, scale, rack));
    }
    pub fn active(&self) -> bool {
        self.rec.is_some()
    }
    pub fn begin(&mut self, path: &Path) -> Result<()> {
        let mut target = None;
        for i in 1..=9999 {
            let d = path.with_file_name(format!("Screen-{i:03}"));
            match std::fs::create_dir(&d) {
                Ok(()) => {
                    target = Some(d);
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
        let dir = target.context("no free screen directory")?;
        let (audio_tx, a) = mpsc::sync_channel(256);
        let (video_tx, v) = mpsc::sync_channel(8);
        let audio_dir = dir.clone();
        let video_dir = dir.clone();
        self.rec = Some(Recorder {
            dir,
            sound: audio_tx,
            picture: video_tx,
            audio: thread::Builder::new().spawn(move || sound(audio_dir, a))?,
            video: thread::Builder::new().spawn(move || pictures(video_dir, v))?,
            next: 0,
            sent: 0,
            lost: false,
        });
        Ok(())
    }
    pub fn finish(&mut self) -> Result<String> {
        let r = self.rec.take().context("No screen recording")?;
        drop((r.sound, r.picture));
        let audio = r.audio.join().ok().context("audio writer stopped")??;
        let video = r.video.join().ok().context("screen writer stopped")??;
        ensure!(audio > 0, "No playback captured");
        let name = r.dir.file_name().unwrap().to_string_lossy();
        Ok(format!(
            "{name} / {} / {} held frames{}",
            clock(audio),
            audio.div_ceil(STEP) - video,
            if r.lost { " / partial" } else { "" }
        ))
    }
    pub fn stopped(&self) -> bool {
        self.rec
            .as_ref()
            .is_some_and(|r| r.lost || r.sent >= crate::mix::multitrack::LIMIT)
    }
    pub fn sync(&mut self, buffered: usize, next: usize, cycle: Option<Cycle>) {
        let len = self.queue.len().saturating_sub(buffered);
        if len == 0 {
            return;
        }
        let at = next - self.queue.len();
        let drain = self.queue.drain(..len);
        let Some(r) = &mut self.rec else { return };
        if r.lost {
            return;
        }
        let len = len.min(crate::mix::multitrack::LIMIT - r.sent);
        if len == 0 {
            return;
        }
        if r.sound.try_send(drain.take(len).collect()).is_err() {
            r.lost = true;
            return;
        }
        while r.next < r.sent + len {
            let t = at + (r.next - r.sent);
            if let Some((pixels, scale, rack)) = &self.view {
                let x = if *rack {
                    -1
                } else {
                    scale.pixel(cycle.map_or(t, |c| c.map(t)))
                };
                let _ = r.picture.try_send((r.next / STEP, pixels.clone(), x));
            }
            r.next += STEP;
        }
        r.sent += len;
    }
    pub fn clear(&mut self) {
        self.queue.clear()
    }
    pub fn push(&mut self, data: &[Frame]) {
        self.queue.extend(data);
    }
}
pub fn render(dir: &Path, out: &Path) -> Result<()> {
    use crate::project;
    use std::process::{Command, Stdio};
    ensure!(!out.try_exists()?, "choose a new screen video");
    let wav = dir.join("playback.wav");
    ensure!(wav.symlink_metadata()?.is_file(), "expected local audio");
    let len = Source::media(&wav)?.len();
    ensure!(
        len <= crate::mix::multitrack::LIMIT,
        "screen recording exceeds three hours"
    );
    let bytes = project::read_file(&dir.join("screen.jsonl"), 12 * 1024 * 1024)?;
    let mut frames = std::str::from_utf8(&bytes)?
        .lines()
        .map(serde_json::from_str::<(usize, usize, i32)>)
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .peekable();
    ensure!(
        frames.peek().is_some_and(|f| f.0 == 0),
        "Missing first screen frame, playback.wav preserved"
    );
    let mut id = 0;
    let mut image = vec![0; W * H * 3];
    let mut x = -1;
    let tmp = tempfile::tempdir_in(
        out.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new(".")),
    )?;
    let dest = tmp.path().join("screen.mkv");
    let mut proc = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-n",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgb24",
            "-s",
            "1024x680",
            "-framerate",
            "30",
            "-i",
            "pipe:0",
            "-f",
            "wav",
            "-i",
        ])
        .arg(wav.canonicalize()?)
        .args([
            "-map", "0:v", "-map", "1:a", "-c:a", "copy", "-c:v", "libx264", "-pix_fmt", "yuv420p",
            "-crf", "17", "-preset", "veryfast",
        ])
        .arg(std::path::absolute(&dest)?)
        .stdin(Stdio::piped())
        .spawn()?;
    let mut pipe = proc.stdin.take().unwrap();
    let result = (|| -> Result<()> {
        for n in 0..len.div_ceil(STEP) {
            if let Some((_, page, head)) = frames.next_if(|f| f.0 == n) {
                if id != page {
                    let data =
                        project::read_file(&dir.join(format!("{page}.png")), 4 * 1024 * 1024)?;
                    let mut png = png::Decoder::new(std::io::Cursor::new(data)).read_info()?;
                    let info = png.info();
                    ensure!(
                        info.width == W as u32
                            && info.height == H as u32
                            && info.color_type == png::ColorType::Rgb
                            && info.bit_depth == png::BitDepth::Eight,
                        "invalid editor image"
                    );
                    png.next_frame(&mut image)?;
                    id = page;
                }
                x = head;
            }
            if (X as i32..=1000).contains(&x) {
                let mut buf = image.clone();
                for row in 109..572 {
                    let i = (row * W + x as usize) * 3;
                    buf[i..i + 6].copy_from_slice(&[255, 100, 65, 255, 100, 65]);
                }
                pipe.write_all(&buf)?;
            } else {
                pipe.write_all(&image)?;
            }
        }
        ensure!(frames.next().is_none(), "screen index out of sequence");
        Ok(())
    })();
    drop(pipe);
    let status = proc.wait()?;
    result?;
    ensure!(status.success(), "screen video export failed");
    std::fs::hard_link(dest, out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn half_hour_clock_survives_seeks_and_suspended_video() -> Result<()> {
        let mut s = Screen::default();
        let scale = transport::Scale {
            start: 0,
            span: SECOND * 2,
            grid: Default::default(),
        };
        s.view(Arc::default(), scale, false);
        let (sound, a) = mpsc::sync_channel(2);
        let (picture, v) = mpsc::sync_channel(1);
        s.rec = Some(Recorder {
            dir: PathBuf::new(),
            sound,
            picture,
            audio: thread::spawn(|| Ok(0)),
            video: thread::spawn(|| Ok(0)),
            next: 0,
            sent: 0,
            lost: false,
        });
        let cycle = Cycle {
            first: 123,
            last: 81023,
        };
        let mut head = cycle.first;
        let mut held = 0;
        for n in 0..54000 {
            if n % 61 == 0 {
                head = cycle.first + n;
            }
            let data = [[n as f32; 2]; STEP];
            s.push(&data);
            s.push(&[[0.; 2]; 32]);
            s.sync(32, head + STEP + 32, Some(cycle));
            s.clear();
            assert_eq!(a.try_recv()?.as_slice(), data);
            if (15000..16000).contains(&n) {
                held += 1;
            } else {
                let (i, _, x) = v.try_recv()?;
                if n == 16000 {
                    assert_eq!(i, 15000);
                } else {
                    assert_eq!(i, n);
                    assert_eq!(x, scale.pixel(cycle.map(head)));
                }
            }
            head += STEP;
        }
        assert_eq!(held, 1000);
        assert_eq!(s.rec.as_ref().unwrap().sent, 1800 * SECOND);
        assert!(!s.stopped());
        Ok(())
    }
}

#[cfg(test)]
#[test]
#[ignore = "writes a 691 MB temporary stereo WAV"]
fn thirty_minutes_to_disk_with_interrupted_picture() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut screen = Screen::default();
    let cycle = Cycle {
        first: 4800,
        last: 79011,
    };
    let scale = transport::Scale {
        start: 0,
        span: 96000,
        grid: Default::default(),
    };
    let page = Arc::new(vec![0; 4 * W * H]);
    screen.view(page.clone(), scale, false);
    screen.begin(&dir.path().join("session.json"))?;
    let mut head = cycle.first;
    let mut expected = Vec::new();
    for group in 0..13500 {
        if group % 351 == 0 {
            head = cycle.first + group;
        }
        if group == 6500 {
            screen.view = None;
        }
        if group == 6750 {
            screen.view(page.clone(), scale, false);
        }
        let mut block = vec![[0.; 2]; STEP * 4];
        for (i, chunk) in block.chunks_mut(STEP).enumerate() {
            let value = cycle.map(head + i * STEP);
            chunk[0] = [value as f32 / 131072.; 2];
            expected.push((scale.pixel(value), chunk[0]));
        }
        screen.push(&block);
        screen.push(&[[1.; 2]; 16]);
        head += block.len();
        screen.sync(16, head + 16, Some(cycle));
        screen.clear();
        assert!(!screen.stopped());
        // Accelerated producer, bounded by disk throughput rather than wall time.
        thread::sleep(Duration::from_micros(400));
    }
    let result = screen.finish()?;
    let folder = dir.path().join("Screen-001");
    let mut wav = Source::media(&folder.join("playback.wav"))?;
    assert_eq!(wav.len(), 1800 * SECOND);
    for (i, (_, frame)) in expected.iter().enumerate() {
        let data = wav.read(i * STEP, STEP)?;
        assert_eq!(data[0], *frame);
        assert!(data[1..].iter().all(|s| s == &[0.; 2]));
    }
    let mut last = 0;
    let mut count = 0;
    for line in std::fs::read_to_string(folder.join("screen.jsonl"))?.lines() {
        let (i, page, x): (usize, usize, i32) = serde_json::from_str(line)?;
        assert!(i == 0 && count == 0 || i > last);
        assert!(!(26000..27000).contains(&i));
        assert_eq!(page, 1);
        assert_eq!(x, expected[i].0);
        last = i;
        count += 1;
    }
    assert!(count > 50000);
    eprintln!("{result}, {count} checked");
    Ok(())
}
