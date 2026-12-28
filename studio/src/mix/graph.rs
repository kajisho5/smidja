//! Compile the offline routing plan into allocation-free, topologically ordered blocks.
use super::{Mix, Source, folder, track};
use crate::{
    audio::{self, Frame},
    host::{BLOCK, DUCK, Effect, Stream},
    project,
};
use anyhow::{Context, Result, ensure};
use clack_extensions::render::RenderMode;
use std::{collections::BTreeMap, path::Path};

type Block = [Frame; BLOCK];
type Edges = Vec<(usize, f32)>;
type ProcessResult = std::result::Result<(), &'static str>;

struct Track {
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
    signal: Block,
}
pub struct Graph {
    stages: Vec<Stage>,
    master: Edges,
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
                            .get(p.binary_digest())
                            .with_context(|| format!("supply matching CLAP for {}", n.id))?;
                        let (mut input, mut effect) = p.live_input(&dir, plugin, revision)?;
                        let key = n.sidechain.as_ref().map(|id| ids[id.as_str()]);
                        ensure!(
                            key.is_none() || effect.1 == DUCK,
                            "missing sidechain input on {}",
                            n.id
                        );
                        let (stream, timing) = effect.start(RenderMode::Realtime, BLOCK)?;
                        effects.push(effect);
                        let latency = timing.latency_frames;
                        stage.end = start + input.len() + timing.tail_frames;
                        input.resize(input.len() + timing.tail_frames + latency, [0.; 2]);
                        stage.track = Some(Track {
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
            for v in buf.iter_mut().flatten() {
                *v *= stage.level;
                if !v.is_finite() {
                    return Err("gain overflow");
                }
            }
        }
        out.fill([0.; 2]);
        sum(&self.master, &self.stages, offset, out)
    }
    pub fn finish(self, effects: Vec<Effect>) {
        for (t, mut effect) in self.stages.into_iter().filter_map(|s| s.track).zip(effects) {
            effect.finish(*t.stream);
        }
    }
}
