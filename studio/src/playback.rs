//! Playback of prepared signals or a live graph. No disk or UI calls in the callback.
use crate::{
    audio::Frame,
    host::{BLOCK, RATE},
    mix::{Mix, Render},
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
pub struct Player {
    pub cursor: Cursor,
    pub graph: Option<crate::mix::graph::Graph>,
    pub fault: Option<&'static str>,
    pub signals: Vec<Vec<Frame>>,
}
impl Player {
    pub fn new(mix: &Mix, mut result: Render) -> Self {
        let mut signals = vec![result.master];
        for n in &mix.nodes {
            signals.push(result.stems.remove(&n.id).unwrap());
        }
        Self {
            cursor: Cursor::default(),
            graph: None,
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
        let c = &mut self.cursor;
        if !c.playing {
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
            cursor: Cursor::default(),
            graph: None,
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
}
