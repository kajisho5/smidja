//! Main-thread CLAP owners are paired with their processors until the SDL
//! callback has stopped using them. No plugin lifecycle calls in the callback.
use crate::{
    host::Effect,
    mix::{Mix, graph::Graph},
    playback::Player,
};
use anyhow::{Result, bail};
use sdl2::audio::AudioDevice;
use std::{path::Path, time::Duration};

#[derive(Default)]
pub struct Engine {
    pub active: Vec<Effect>,
    retiring: Vec<Effect>,
}

impl Engine {
    pub fn collect(&mut self, device: &mut AudioDevice<Player>) {
        if self.retiring.is_empty() {
            return;
        }
        let old = device.lock().take_retired(false);
        if let Some(old) = old {
            old.finish(std::mem::take(&mut self.retiring));
        }
    }
    pub fn replace(
        &mut self,
        mix: &Mix,
        path: &Path,
        plugins: &[&str],
        device: &mut AudioDevice<Player>,
    ) -> Result<usize> {
        let (mut next, owners) = Graph::prepare(mix, path, plugins)?;
        let len = next.frames;
        // Catch up outside the device lock, then commit only on an exact
        // callback boundary. Never rewind playback to the sampled position.
        for _ in 0..32 {
            self.collect(device);
            if !self.retiring.is_empty() {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
            let cursor = device.lock().cursor;
            if cursor.playing && cursor.frame >= len {
                next.finish(owners);
                bail!("New chain ends before playhead")
            }
            let pos = cursor.frame.min(len);
            if let Err(err) = next.seek(pos) {
                next.finish(owners);
                bail!(err)
            }
            let mut p = device.lock();
            if p.cursor.frame != cursor.frame {
                continue;
            }
            p.install(next, pos);
            drop(p);
            self.retiring = std::mem::replace(&mut self.active, owners);
            self.collect(device);
            return Ok(len);
        }
        next.finish(owners);
        bail!("Could not catch playback")
    }
    pub fn finish(self, p: &mut Player) {
        if let Some(old) = p.take_retired(true) {
            old.finish(self.retiring);
        }
        if let Some(graph) = p.graph.take() {
            graph.finish(self.active);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{audio, project::Project};
    use sdl2::audio::AudioCallback;
    pub(super) fn setup(dir: &Path) -> Result<(Mix, &'static str)> {
        let eq = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/plugins/eq/build/SMIDJA EQ.clap"
        );
        let wav = dir.join("input.wav");
        audio::encode(std::fs::File::create(&wav)?, &vec![[0.25, -0.25]; 96000])?;
        Project::create(&dir.join("voice"), Path::new(eq), &[&wav])?;
        let path = dir.join("mix.json");
        Mix::create(&path, &["voice"])?;
        Ok((Mix::read(&path)?, eq))
    }

    #[test]
    #[ignore = "requires forged EQ and compressor"]
    fn playing_swap_blends_across_short_callbacks_and_retires_on_main_thread() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let (m, eq) = setup(tmp.path())?;
        let path = tmp.path().join("mix.json");
        let mut p = Player::new(&m, m.render(&path, &[eq])?);
        let (g, first) = Graph::prepare(&m, &path, &[eq])?;
        p.graph = Some(g);
        p.cursor.playing = true;
        p.callback(&mut [0.; 1024]);
        let comp = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/plugins/compressor/build/SMIDJA Compressor.clap"
        );
        let mut copy = m.clone();
        let mut ins = crate::insert::Insert::from_path(Path::new(comp))?;
        ins.values.insert("makeup".into(), -6.);
        copy.nodes[0].after.push(ins);
        let expected = copy.render(&path, &[eq, comp])?.master;
        let (mut next, owners) = Graph::prepare(&copy, &path, &[eq, comp])?;
        next.seek(512).map_err(anyhow::Error::msg)?;
        p.install(next, 512);
        let mut out = [0.; 512];
        p.callback(&mut out[..62]);
        assert!(p.take_retired(false).is_none());
        p.callback(&mut out[62..]);
        assert!(p.cursor.playing && p.cursor.frame == 768 && p.fault.is_none());
        for (i, frame) in out.as_chunks::<2>().0.iter().enumerate() {
            let alpha = ((i + 1) as f32 / 128.).min(1.);
            for ch in 0..2 {
                let old = p.signals[0][512 + i][ch];
                let new = expected[512 + i][ch];
                assert_eq!(frame[ch], old * (1. - alpha) + new * alpha);
            }
        }
        p.take_retired(false).unwrap().finish(first);
        p.graph.take().unwrap().finish(owners);
        Ok(())
    }
}
