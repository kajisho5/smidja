//! Compile the offline routing plan into allocation-free, topologically ordered blocks.
use super::{Mix, Source, folder, track};
use crate::{
    audio::{self, Frame},
    host::{BLOCK, Effect, Stream},
    project,
};
use anyhow::{Context, Result, ensure};
use clack_extensions::render::RenderMode;
use std::{collections::BTreeMap, path::Path};

type Block = [Frame; BLOCK];
type Edges = Vec<(usize, f32)>;
type ProcessResult = std::result::Result<(), &'static str>;

struct Track {
    owner: usize,
    stream: Box<Stream>,
    input: Vec<Frame>,
    start: usize,
    latency: usize,
    key: Option<usize>,
}
struct Stage {
    track: Option<Track>,
    inputs: Edges,
    end: usize,
    level: f32,
    target: f32,
    ramp: usize,
    peak: f32,
    signal: Block,
}
pub struct Graph {
    stages: Vec<Stage>,
    master: Edges,
    // Display order and processing order are independent.
    display: Vec<usize>,
    master_peak: f32,
    pub frames: usize,
}

impl Track {
    // Feed the fixed delay once, before the device starts requesting samples.
    fn prime(&mut self) -> ProcessResult {
        let mut block = [[0.; 2]; BLOCK];
        for (i, chunk) in self.input[..self.latency].chunks(BLOCK).enumerate() {
            block[..chunk.len()].copy_from_slice(chunk);
            self.stream
                .run(&mut block[..chunk.len()], i * BLOCK, None)?;
        }
        Ok(())
    }
    fn process(
        &mut self,
        prior: &[Stage],
        offset: usize,
        end: usize,
        out: &mut [Frame],
    ) -> ProcessResult {
        let first = offset.max(self.start);
        let last = (offset + out.len()).min(end);
        if first >= last {
            return Ok(());
        }
        let at = first - self.start + self.latency;
        let chunk = &mut out[first - offset..last - offset];
        chunk.copy_from_slice(&self.input[at..at + last - first]);
        let side = self
            .key
            .map(|idx| &prior[idx].signal[first - offset..last - offset]);
        self.stream.run(chunk, at, side)
    }
}

fn sum(inputs: &Edges, stages: &[Stage], offset: usize, out: &mut [Frame]) -> ProcessResult {
    for &(index, level) in inputs {
        let src = &stages[index];
        let n = out.len().min(src.end.saturating_sub(offset));
        for (dst, v) in out[..n]
            .iter_mut()
            .flatten()
            .zip(src.signal.iter().flatten())
        {
            *dst += *v * level;
            if !dst.is_finite() {
                return Err("sum overflow");
            }
        }
    }
    Ok(())
}

impl Graph {
    // Main-thread CLAP instances stay with the caller. Only processors enter SDL.
    pub fn prepare(mix: &Mix, path: &Path, plugins: &[&str]) -> Result<(Self, Vec<Effect>)> {
        let (order, inputs) = mix.plan(path)?;
        let mut binaries = BTreeMap::new();
        for path in plugins.iter().map(Path::new) {
            binaries.insert(project::plugin_hash(path)?, path);
        }
        let mut effects = vec![];
        let mut graph = Self {
            stages: Vec::with_capacity(order.len()),
            master: vec![],
            display: vec![],
            master_peak: 0.,
            frames: 0,
        };
        let build = (|| -> Result<()> {
            let mut ids = BTreeMap::new();
            let mut budget = 4 * (audio::MAX_FRAMES + audio::MAX_TAIL);
            for n in order {
                let mut stage = Stage {
                    track: None,
                    inputs: vec![],
                    end: 0,
                    level: n.level,
                    target: n.level,
                    ramp: 0,
                    peak: 0.,
                    signal: [[0.; 2]; BLOCK],
                };
                match n.source {
                    Source::Bus => {
                        for &(name, gain) in &inputs[n.id.as_str()] {
                            let idx: usize = ids[name];
                            stage.inputs.push((idx, gain));
                            stage.end = stage.end.max(graph.stages[idx].end);
                        }
                    }
                    Source::Track {
                        project,
                        revision,
                        start,
                    } => {
                        let dir = folder(path, &n.id)?;
                        let p = track(&dir)?;
                        ensure!(p.id() == project, "project changed: {}", n.id);
                        let plugin = binaries
                            .get(
                                n.insert
                                    .as_ref()
                                    .map_or(p.binary_digest(), |i| i.sha256.as_str()),
                            )
                            .with_context(|| format!("supply matching CLAP for {}", n.id))?;
                        let (mut input, mut effect) = p.live_input(
                            &dir,
                            plugin,
                            revision,
                            n.insert.as_ref(),
                            n.sidechain.is_some(),
                        )?;
                        let key = n.sidechain.as_ref().map(|id| ids[id.as_str()]);
                        let (stream, timing) = effect.start(RenderMode::Realtime, BLOCK)?;
                        effects.push(effect);
                        let latency = timing.latency_frames;
                        stage.end = start + input.len() + timing.tail_frames;
                        input.resize(input.len() + timing.tail_frames + latency, [0.; 2]);
                        stage.track = Some(Track {
                            owner: effects.len() - 1,
                            stream: Box::new(stream),
                            input,
                            start,
                            latency,
                            key,
                        });
                    }
                }
                ids.insert(n.id.as_str(), graph.stages.len());
                graph.stages.push(stage);
                let stage = graph.stages.last_mut().unwrap();
                ensure!(
                    stage.end <= audio::MAX_FRAMES + audio::MAX_TAIL,
                    "mix too long"
                );
                budget = budget
                    .checked_sub(stage.end)
                    .context("mix exceeds buffer budget")?;
                if let Some(track) = &mut stage.track {
                    ensure!(
                        track.key.is_none() || track.latency == 0,
                        "delayed key inputs unsupported"
                    );
                    track.prime().map_err(anyhow::Error::msg)?;
                }
            }
            graph.display = mix.nodes.iter().map(|n| ids[n.id.as_str()]).collect();
            for &(name, gain) in &inputs["master"] {
                let idx = ids[name];
                graph.master.push((idx, gain));
                graph.frames = graph.frames.max(graph.stages[idx].end);
            }
            Ok(())
        })();
        if let Err(e) = build {
            graph.finish(effects);
            return Err(e);
        }
        Ok((graph, effects))
    }
    pub fn run(&mut self, offset: usize, out: &mut [Frame]) -> ProcessResult {
        for i in 0..self.stages.len() {
            let (prior, rest) = self.stages.split_at_mut(i);
            let stage = &mut rest[0];
            let buf = &mut stage.signal[..out.len()];
            buf.fill([0.; 2]);
            if let Some(t) = &mut stage.track {
                t.process(prior, offset, stage.end, buf)?;
            } else {
                sum(&stage.inputs, prior, offset, buf)?;
            }
            for frame in buf {
                if stage.ramp != 0 {
                    stage.level += (stage.target - stage.level) / stage.ramp as f32;
                    stage.ramp -= 1;
                    if stage.ramp == 0 {
                        stage.level = stage.target;
                    }
                }
                for v in frame {
                    *v *= stage.level;
                    if !v.is_finite() {
                        return Err("gain overflow");
                    }
                    stage.peak = stage.peak.max(v.abs());
                }
            }
        }
        out.fill([0.; 2]);
        sum(&self.master, &self.stages, offset, out)?;
        for v in out.iter().flatten() {
            self.master_peak = self.master_peak.max(v.abs());
        }
        Ok(())
    }
    pub fn listen(&self, row: usize, buf: &mut [Frame]) {
        if row != 0 {
            buf.copy_from_slice(&self.stages[self.display[row - 1]].signal[..buf.len()]);
        }
    }
    pub fn peaks(&mut self, out: &mut [f32]) {
        out[0] = std::mem::take(&mut self.master_peak);
        for (dst, &i) in out[1..].iter_mut().zip(&self.display) {
            *dst = std::mem::take(&mut self.stages[i].peak);
        }
    }
    pub fn parameter(
        &mut self,
        effects: &mut [Effect],
        row: usize,
        index: usize,
        text: &str,
    ) -> Result<()> {
        let track = self.stages[self.display[row]]
            .track
            .as_mut()
            .context("not a track")?;
        ensure!(index < 6, "unexpected parameter");
        let value = effects[track.owner].normalized(index as u32 + 2, text)?;
        track.stream.set(index, value);
        Ok(())
    }
    pub fn set_level(&mut self, index: usize, gain: f32, playing: bool) {
        let s = &mut self.stages[self.display[index]];
        s.target = gain;
        s.ramp = if playing { 128 } else { 0 };
        if !playing {
            s.level = gain;
        }
    }
    // Run only while the device callback is excluded. Rebuild effect history
    // from the start, including delay lines, instead of jumping the DSP clock.
    pub fn seek(&mut self, to: usize) -> ProcessResult {
        for s in &mut self.stages {
            s.level = s.target;
            s.ramp = 0;
            if let Some(track) = &mut s.track {
                track.stream.reset();
                track.prime()?;
            }
        }
        let mut block = [[0.; 2]; BLOCK];
        for offset in (0..to).step_by(BLOCK) {
            self.run(offset, &mut block[..BLOCK.min(to - offset)])?;
        }
        self.master_peak = 0.;
        for s in &mut self.stages {
            s.peak = 0.;
        }
        Ok(())
    }
    pub fn finish(self, effects: Vec<Effect>) {
        for (t, mut effect) in self.stages.into_iter().filter_map(|s| s.track).zip(effects) {
            effect.finish(*t.stream);
        }
    }
}
