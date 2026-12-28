//! Main-thread CLAP owners are paired with their processors until the SDL
//! callback has stopped using them. No plugin lifecycle calls in the callback.
use super::seek::Seek;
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
    retiring: Option<Vec<Effect>>,
    pub seek: Option<Seek>,
}

impl Engine {
    pub fn prepare(mix: &Mix, path: &Path, plugins: &[&str]) -> Result<(Graph, Vec<Effect>, Seek)> {
        let (graph, owners) = Graph::prepare(mix, path, plugins)?;
        match graph.standby(mix, path, plugins) {
            Ok(pair) => Ok((graph, owners, Seek::new(pair))),
            Err(err) => {
                graph.finish(owners);
                Err(err)
            }
        }
    }

    pub fn collect(&mut self, device: &mut AudioDevice<Player>) {
        if self.retiring.is_none() {
            return;
        }
        let old = device.lock().take_retired(false);
        if let Some(old) = old {
            old.finish(self.retiring.take().unwrap());
        }
    }
    pub fn replace(
        &mut self,
        mix: &Mix,
        path: &Path,
        plugins: &[&str],
        device: &mut AudioDevice<Player>,
    ) -> Result<usize> {
        let (mut next, owners, mut seek) = Self::prepare(mix, path, plugins)?;
        if let Some((pos, playing)) = self.seek.as_ref().and_then(Seek::target) {
            seek.request(pos.min(next.frames), playing);
        }
        let len = next.frames;
        // Catch up outside the device lock, then commit only on an exact
        // callback boundary. Never rewind playback to the sampled position.
        for _ in 0..32 {
            self.collect(device);
            if self.retiring.is_some() {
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
            self.seek = Some(seek);
            self.retiring = Some(std::mem::replace(&mut self.active, owners));
            self.collect(device);
            return Ok(len);
        }
        next.finish(owners);
        bail!("Could not catch playback")
    }
    pub fn finish(self, p: &mut Player) {
        if let Some(old) = p.take_retired(true) {
            old.finish(self.retiring.unwrap());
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

    fn wait_ready(seek: &mut Seek) -> Result<()> {
        let limit = std::time::Instant::now() + Duration::from_secs(3);
        while !seek.poll()? {
            assert!(std::time::Instant::now() < limit);
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }
    #[test]
    #[ignore = "requires forged EQ"]
    fn seek_supersedes_old_work_and_follows_live_edits_without_moving_active_graph() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let (mut m, eq) = setup(tmp.path())?;
        let path = tmp.path().join("mix.json");
        m.nodes[0]
            .after
            .push(crate::insert::Insert::from_path(Path::new(eq))?);
        let mut p = Player::new(&m, m.render(&path, &[eq])?);
        let (g, mut owners, mut s) = Engine::prepare(&m, &path, &[eq])?;
        p.graph = Some(g);
        p.cursor.playing = true;
        p.cursor.solo = 1;
        s.request(94117, true);
        assert!(!s.poll()?);
        let mut out = [0.; 1024];
        p.callback(&mut out);
        assert_eq!(p.cursor.frame, 512);
        assert!(out[0] > 0.);
        for to in [50001, 9001, 77777, 2152, 40971] {
            s.request(to, true);
        }
        assert_eq!(s.cursor(p.cursor).frame, 40971);
        assert!(!s.poll()?);
        let g = p.graph.as_mut().unwrap();
        g.parameter(&mut owners, 0, 1, 0, "-5 dB")?;
        g.set_level(0, 0.25, true);
        s.parameter(0, 1, 0, "-5 dB");
        s.level(0, 0.25);
        m.nodes[0].after[0].values.insert("low".into(), -5.);
        m.nodes[0].level = 0.25;
        let reference = m.render(&path, &[eq])?;
        wait_ready(&mut s)?;
        assert_eq!(p.cursor.frame, 512);
        s.commit(&mut p, &mut owners);
        assert_eq!(p.cursor.frame, 40971);
        assert_eq!(p.cursor.solo, 1);
        for pos in [40971, 713, 61512, 0] {
            if pos != 40971 {
                s.request(pos, false);
                wait_ready(&mut s)?;
                s.commit(&mut p, &mut owners);
                assert!(!p.cursor.playing);
                p.cursor.playing = true;
            }
            p.callback(&mut out);
            assert_eq!(p.cursor.frame, pos + 512);
            assert!(out.as_chunks::<2>().0 == &reference.master[pos..pos + 512]);
        }
        s.request(80000, true);
        assert!(!s.poll()?);
        drop(s);
        p.graph.take().unwrap().finish(owners);
        Ok(())
    }
    #[test]
    #[ignore = "requires forged EQ"]
    fn cancelled_partial_prewarm_never_publishes_its_history() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let (mut m, eq) = setup(tmp.path())?;
        let path = tmp.path().join("mix.json");
        let mut insert = crate::insert::Insert::from_path(Path::new(eq))?;
        insert.values.insert("low".into(), 9.);
        m.nodes[0].insert = Some(insert);
        let reference = m.render(&path, &[eq])?;
        let (mut graph, owners) = Graph::prepare(&m, &path, &[eq])?;
        let count = std::cell::Cell::new(0);
        assert_eq!(
            graph.seek_until(90000, || {
                count.set(count.get() + 1);
                count.get() == 4
            }),
            Err("seek cancelled")
        );
        assert_eq!(count.get(), 4);
        graph.seek(5913).map_err(anyhow::Error::msg)?;
        let mut out = [[0.; 2]; 512];
        graph.run(5913, &mut out).map_err(anyhow::Error::msg)?;
        graph.finish(owners);
        assert_eq!(out, reference.master[5913..6425]);
        Ok(())
    }

    #[test]
    #[ignore = "requires forged EQ"]
    fn automated_insert_and_bus_trim_survive_repeated_backward_seeks() -> Result<()> {
        use crate::automation::Point;
        let tmp = tempfile::tempdir()?;
        let (mut m, eq) = setup(tmp.path())?;
        let path = tmp.path().join("mix.json");
        let mut fx = crate::insert::Insert::from_path(Path::new(eq))?;
        fx.automation.insert(
            "low".into(),
            vec![
                Point {
                    frame: 777,
                    value: 6.,
                },
                Point {
                    frame: 17113,
                    value: -9.,
                },
                Point {
                    frame: 44991,
                    value: 12.,
                },
            ],
        );
        let mut bus = m.nodes[0].clone();
        bus.id = "fx".into();
        bus.source = crate::mix::Source::Bus;
        bus.trim = vec![
            Point {
                frame: 0,
                value: 0.,
            },
            Point {
                frame: 10001,
                value: 1.,
            },
            Point {
                frame: 90000,
                value: 0.5,
            },
        ];
        bus.insert = Some(fx);
        m.nodes[0].output = Some("fx".into());
        m.nodes.push(bus);
        let reference = m.render(&path, &[eq])?;
        assert_eq!(reference.master[0], [0.; 2]);
        assert!(reference.master[10240][0] > 0.45 && reference.master[24000][0] < 0.11);
        let (mut graph, owners) = Graph::prepare(&m, &path, &[eq])?;
        for pos in [65003, 3, 17112, 1, 44988, 70000, 854, 0] {
            graph.seek(pos).map_err(anyhow::Error::msg)?;
            let mut block = [[0.; 2]; 512];
            graph.run(pos, &mut block).map_err(anyhow::Error::msg)?;
            if let Some(i) = block
                .iter()
                .zip(&reference.master[pos..])
                .position(|(a, b)| a != b)
            {
                panic!(
                    "seek {pos} differs at {i} {:?} {:?}",
                    block[i],
                    reference.master[pos + i]
                );
            }
        }
        graph.finish(owners);
        Ok(())
    }
}
