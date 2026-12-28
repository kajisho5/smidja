//! Single tracks and routed mixes process CLAPs on the SDL audio thread.
//! Input storage is reused in place for the optional pre-monitor comparison WAV.
use crate::{
    audio::{self, Frame},
    host::{BLOCK, Effect, RATE, Stream, Timing},
    mix::{Mix, graph::Graph},
    project,
};
use anyhow::{Context, Error, Result, ensure};
use clack_extensions::render::RenderMode;
use sdl2::audio::{AudioCallback, AudioSpecDesired};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

enum Processor {
    Single(Box<Stream>),
    Mix(Graph),
}
struct Session {
    audio: Vec<Frame>,
    processor: Processor,
    effects: Vec<Effect>,
    timing: Option<Timing>,
}
struct Playback {
    audio: Vec<Frame>,
    stream: Option<Processor>,
    cursor: usize,
    drained: u8,
    done: Arc<AtomicBool>,
    error: Option<&'static str>,
    calls: usize,
}
impl AudioCallback for Playback {
    type Channel = f32;
    fn callback(&mut self, out: &mut [f32]) {
        out.fill(0.);
        if self.error.is_some() {
            return;
        }
        if self.cursor == self.audio.len() {
            // Leave two callbacks of silence for playback buffers to drain.
            self.drained = self.drained.saturating_add(1);
            if self.drained >= 2 {
                self.done.store(true, Ordering::Release);
            }
            return;
        }
        let Some(stream) = self.stream.as_mut() else {
            return;
        };
        for dst in out.chunks_mut(BLOCK * 2) {
            let frames = (self.audio.len() - self.cursor).min(dst.len() / 2);
            if frames == 0 {
                break;
            }
            let signal = &mut self.audio[self.cursor..self.cursor + frames];
            let result = match stream {
                Processor::Single(s) => s.run(signal, self.cursor, None),
                Processor::Mix(graph) => graph.run(self.cursor, signal),
            };
            if let Err(msg) = result {
                self.error = Some(msg);
                self.done.store(true, Ordering::Release);
                return;
            }
            for (v, &sample) in dst.iter_mut().zip(signal.iter().flatten()) {
                *v = sample.clamp(-1., 1.);
            }
            self.cursor += frames;
            self.calls += 1;
        }
    }
}

pub fn play(input: Vec<Frame>, mut effect: Effect, capture: Option<&Path>) -> Result<()> {
    execute(capture, move || {
        let (stream, timing) = effect.start(RenderMode::Realtime, BLOCK)?;
        let mut audio = input;
        audio.resize(
            audio.len() + timing.latency_frames + timing.tail_frames,
            [0.; 2],
        );
        Ok(Session {
            audio,
            processor: Processor::Single(Box::new(stream)),
            effects: vec![effect],
            timing: Some(timing),
        })
    })
}
pub fn play_mix(path: &Path, plugins: &[&str], capture: Option<&Path>) -> Result<()> {
    let m = Mix::read(path)?;
    execute(capture, || {
        let (graph, effects) = Graph::prepare(&m, path, plugins)?;
        Ok(Session {
            audio: vec![[0.; 2]; graph.frames],
            processor: Processor::Mix(graph),
            effects,
            timing: None,
        })
    })
}
fn execute(capture: Option<&Path>, prepare: impl FnOnce() -> Result<Session>) -> Result<()> {
    if let Some(path) = capture {
        ensure!(!path.try_exists()?, "capture already exists");
    }
    let sdl = sdl2::init().map_err(Error::msg)?;
    let audio = sdl.audio().map_err(Error::msg)?;
    let done = Arc::new(AtomicBool::new(false));
    let spec = AudioSpecDesired {
        freq: Some(RATE as i32),
        channels: Some(2),
        samples: Some(BLOCK as u16),
    };
    let mut device = audio
        .open_playback(None, &spec, |_| Playback {
            audio: vec![],
            stream: None,
            cursor: 0,
            drained: 0,
            done: Arc::clone(&done),
            error: None,
            calls: 0,
        })
        .map_err(Error::msg)?;
    ensure!(
        device.spec().freq == RATE as i32 && device.spec().channels == 2,
        "need 48 kHz stereo"
    );
    let Session {
        audio,
        processor,
        mut effects,
        timing,
    } = prepare()?;
    let total = audio.len();
    {
        let mut cb = device.lock();
        cb.audio = audio;
        cb.stream = Some(processor);
    }
    let timeout = Duration::from_secs(5 + (total as u64 * 2 / RATE as u64));
    let start = Instant::now();
    device.resume();
    while !done.load(Ordering::Acquire) && start.elapsed() < timeout {
        std::thread::sleep(Duration::from_millis(5));
    }
    device.pause();
    let mut cb = device.close_and_get_callback();
    match cb.stream.take().context("missing live processor")? {
        Processor::Single(s) => effects[0].finish(*s),
        Processor::Mix(graph) => graph.finish(effects),
    }
    if let Some(msg) = cb.error {
        anyhow::bail!("{msg}");
    }
    ensure!(
        cb.cursor == total && cb.drained >= 2,
        "playback stalled or device disconnected"
    );
    let signal = &cb.audio[timing.as_ref().map_or(0, |t| t.latency_frames)..];
    if let Some(out) = capture {
        project::publish(out, false, |f| audio::encode(f, signal))?;
    }
    println!(
        "{}",
        serde_json::json!({"frames":signal.len(),"blocks":cb.calls,"timing":timing})
    );
    Ok(())
}
