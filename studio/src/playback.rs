//! Playback of prepared signals or a live graph. No disk or UI calls in the callback.
use crate::{
    audio::Frame,
    host::{BLOCK, RATE},
    mix::{Mix, Render, graph::Graph},
};
use anyhow::{Error, Result, ensure};
use sdl2::audio::{AudioCallback, AudioDevice, AudioSpecDesired};

#[derive(Default, Debug, Clone, Copy)]
pub struct Cursor {
    pub frame: usize,
    pub playing: bool,
    pub solo: usize,
}
impl Cursor {
    pub fn stop(&mut self) {
        self.playing = false;
        self.frame = 0;
    }
    pub fn toggle(&mut self, len: usize) {
        if self.frame >= len {
            self.frame = 0;
        }
        self.playing = !self.playing;
    }
    pub fn seek(&mut self, pos: usize, len: usize) {
        self.frame = pos.min(len);
    }
}
const FADE: usize = 128;
pub struct Transition {
    old: Graph,
    done: usize,
}
pub struct Player {
    pub monitor: crate::monitor::Monitor,
    pub transition: Option<Transition>,
    pub cursor: Cursor,
    pub graph: Option<crate::mix::graph::Graph>,
    pub fault: Option<&'static str>,
    pub signals: Vec<Vec<Frame>>,
}
impl Player {
    pub fn install(&mut self, next: Graph, pos: usize) {
        debug_assert!(self.transition.is_none());
        let old = self.graph.replace(next).unwrap();
        self.cursor.frame = pos;
        self.transition = Some(Transition {
            old,
            done: if self.cursor.playing { 0 } else { FADE },
        });
    }
    pub fn take_retired(&mut self, force: bool) -> Option<Graph> {
        if self
            .transition
            .as_ref()
            .is_some_and(|t| force || t.done == FADE || !self.cursor.playing)
        {
            self.transition.take().map(|t| t.old)
        } else {
            None
        }
    }
    pub fn end_fade(&mut self) {
        if let Some(t) = &mut self.transition {
            t.done = FADE;
        }
    }

    pub fn new(mix: &Mix, mut result: Render) -> Self {
        let mut signals = vec![result.master];
        for n in &mix.nodes {
            signals.push(result.stems.remove(&n.id).unwrap());
        }
        Self {
            monitor: crate::monitor::Monitor {
                grid: mix.grid,
                ..Default::default()
            },
            cursor: Cursor::default(),
            graph: None,
            transition: None,
            fault: None,
            signals,
        }
    }
    pub fn open(self, sdl: &sdl2::Sdl) -> Result<AudioDevice<Self>> {
        let audio = sdl.audio().map_err(Error::msg)?;
        let spec = AudioSpecDesired {
            freq: Some(RATE as i32),
            channels: Some(2),
            samples: Some(BLOCK as u16),
        };
        let device = audio
            .open_playback(None, &spec, move |_| self)
            .map_err(Error::msg)?;
        ensure!(
            device.spec().freq == RATE as i32 && device.spec().channels == 2,
            "need 48 kHz stereo"
        );
        Ok(device)
    }
}
impl AudioCallback for Player {
    type Channel = f32;
    fn callback(&mut self, output: &mut [f32]) {
        output.fill(0.);
        if self.monitor.audition(output) {
            return;
        }
        let lead = self.monitor.lead(output);
        let output = &mut output[2 * lead..];
        if output.is_empty() {
            return;
        }
        let c = &mut self.cursor;
        if !c.playing {
            self.monitor.overlay(c.frame, 0, output);
            return;
        }
        let len = self
            .graph
            .as_ref()
            .map_or_else(|| self.signals[0].len(), |g| g.frames);
        let frames = (output.len() / 2).min(len - c.frame);
        if let Some(graph) = &mut self.graph {
            for (i, chunk) in output[..2 * frames]
                .as_chunks_mut::<2>()
                .0
                .chunks_mut(BLOCK)
                .enumerate()
            {
                if let Err(err) = graph.run(c.frame + i * BLOCK, chunk) {
                    self.fault = Some(err);
                    c.playing = false;
                    output.fill(0.);
                    return;
                }
                graph.listen(c.solo, chunk);
                if let Some(t) = &mut self.transition
                    && t.done < FADE
                {
                    let offset = c.frame + i * BLOCK;
                    let n = chunk
                        .len()
                        .min(FADE - t.done)
                        .min(t.old.frames.saturating_sub(offset));
                    let mut prev = [[0.; 2]; FADE];
                    if n == 0 || t.old.run(offset, &mut prev[..n]).is_err() {
                        t.done = FADE;
                        continue;
                    }
                    t.old.listen(c.solo, &mut prev[..n]);
                    for (dst, src) in chunk.iter_mut().zip(&prev[..n]) {
                        t.done += 1;
                        let a = t.done as f32 / FADE as f32;
                        for ch in 0..2 {
                            dst[ch] = src[ch] * (1. - a) + dst[ch] * a;
                        }
                    }
                }
            }
            for v in output.iter_mut() {
                *v = v.clamp(-1., 1.);
            }
        } else {
            let source = &self.signals[c.solo];
            if c.frame < source.len() {
                let end = (c.frame + frames).min(source.len());
                for (out, &v) in output.iter_mut().zip(source[c.frame..end].iter().flatten()) {
                    *out = v.clamp(-1., 1.);
                }
            }
        }
        self.monitor.overlay(c.frame, frames, output);
        c.frame += frames;
        if c.frame == len {
            c.playing = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transport_boundaries_and_solo() {
        let mut player = Player {
            monitor: Default::default(),
            cursor: Cursor::default(),
            graph: None,
            transition: None,
            fault: None,
            signals: vec![vec![[0.2, -0.2], [2., -2.], [0.5, 0.7]], vec![[0.3, 0.3]]],
        };
        let mut out = [1.; 4];
        player.callback(&mut out);
        assert_eq!(out, [0.; 4]);
        player.cursor.toggle(3);
        player.callback(&mut out);
        assert_eq!(out, [0.2, -0.2, 1., -1.]);
        player.cursor.toggle(3);
        player.callback(&mut out);
        assert_eq!(player.cursor.frame, 2);
        player.cursor.toggle(3);
        player.callback(&mut out);
        assert_eq!(out, [0.5, 0.7, 0., 0.]);
        assert!(!player.cursor.playing);
        player.cursor.solo = 1;
        player.cursor.toggle(3);
        player.callback(&mut out);
        assert_eq!(out, [0.3, 0.3, 0., 0.]);
        player.cursor.seek(800, 3);
        assert_eq!(player.cursor.frame, 3);
        player.cursor.stop();
        assert_eq!(player.cursor.frame, 0);
        assert!(!player.cursor.playing);
    }
    #[test]
    fn monitor_loop_wraps_multiple_times_and_count_starts_mid_block() {
        let mut p = Player {
            cursor: Cursor::default(),
            monitor: Default::default(),
            graph: None,
            transition: None,
            fault: None,
            signals: vec![vec![[0.25, -0.25]; 20]],
        };
        p.cursor.frame = 7;
        p.monitor.audition = Some(crate::monitor::Audition {
            audio: vec![[0.1; 2], [0.2; 2], [0.3; 2]],
            start: 3,
            offset: 0,
            playing: true,
        });
        let mut block = [0.; 16];
        p.callback(&mut block);
        assert_eq!(
            block,
            [
                0.1, 0.1, 0.2, 0.2, 0.3, 0.3, 0.1, 0.1, 0.2, 0.2, 0.3, 0.3, 0.1, 0.1, 0.2, 0.2
            ]
        );
        assert_eq!(p.cursor.frame, 7);
        p.monitor.audition = None;
        p.monitor.count_in = true;
        assert_eq!(p.monitor.begin_take(7), 96000);
        p.cursor.playing = true;
        let mut lead = vec![0.; 95997 * 2];
        p.callback(&mut lead);
        assert_eq!(lead[0], 0.27);
        assert_eq!(p.cursor.frame, 7);
        p.callback(&mut block);
        assert_eq!(&block[..6], &[0.; 6]);
        assert_eq!(&block[6..], &[0.25, -0.25].repeat(5));
        assert_eq!(p.cursor.frame, 12);
        p.monitor.finish_take();
        p.monitor.click = true;
        p.cursor.frame = 0;
        p.callback(&mut block);
        assert_eq!(block[0], 0.25 + 0.27);
        assert_eq!(p.signals[0][0], [0.25, -0.25]);
    }
}
