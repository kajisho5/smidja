//! Compile routing into ordered blocks. SDL graphs use preloaded inputs only.
//! File access and dynamic MIDI lists are confined to the disk DSP worker.
use super::{Mix, Source};
use crate::{
    audio::{self, Frame},
    host::{self, BLOCK, Effect, Stream},
    project,
};
use anyhow::{Context, Result, ensure};
use clack_extensions::render::RenderMode;
use std::{collections::BTreeMap, path::Path, sync::Arc};

type Block = [Frame; BLOCK];
type Edges = Vec<(usize, f32)>;
type ProcessResult = std::result::Result<(), &'static str>;

struct Unit {
    #[cfg_attr(not(feature = "desktop"), allow(dead_code))]
    slot: usize,
    stream: Box<Stream>,
    // In the chain's input clock. A processor receives no upstream
    // latency padding and stops exactly at its own tail boundary.
    begin: usize,
    end: usize,
}
struct Track {
    #[cfg_attr(not(feature = "desktop"), allow(dead_code))]
    owner: usize,
    history: Option<usize>,
    units: Vec<Unit>,
    input: Arc<Vec<Frame>>,
    media: Option<super::multitrack::Media>,
    start: usize,
    latency: usize,
    key: Option<usize>,
}
struct Stage {
    track: Option<Track>,
    inputs: Vec<(usize, f32, bool)>,
    // A pre-fader tap shares its source lag. Allocate only for used, unmuted taps.
    prefader: Vec<Frame>,
    tap: bool,
    end: usize,
    warm_from: usize,
    trim: crate::automation::Lane,
    balance: [f32; 2],
    #[cfg(feature = "desktop")]
    touch: Arc<std::sync::atomic::AtomicU32>,
    #[cfg(feature = "desktop")]
    fader: Arc<std::sync::atomic::AtomicU32>,
    level: f32,
    target: f32,
    ramp: usize,
    peak: f32,
    signal: Block,
    upstream: usize,
    lag: usize,
    window: Vec<Frame>,
}
pub struct Graph {
    stages: Vec<Stage>,
    master: Edges,
    // Display order and processing order are independent.
    display: Vec<usize>,
    master_peak: f32,
    meter: bool,
    pub frames: usize,
    position: usize,
    edited: bool,
    delay: usize,
}

impl Track {
    fn feed(&mut self, at: usize, chunk: &mut [Frame], side: Option<&[Frame]>) -> ProcessResult {
        if let Some(media) = &mut self.media {
            media
                .fill(self.start + at, chunk)
                .map_err(|_| "disk source read failed")?;
        } else if !self.input.is_empty() {
            chunk.copy_from_slice(&self.input[at..at + chunk.len()]);
        }
        // Fall back at latency, tail and automation boundaries so every
        // processor still sees exactly its own span and sample clock.
        if self.units.len() > 1
            && self
                .units
                .iter()
                .all(|u| u.begin <= at && at + chunk.len() <= u.end && u.stream.unscheduled())
        {
            return Stream::cascade(
                self.units
                    .iter_mut()
                    .map(|u| (u.stream.as_mut(), at - u.begin)),
                chunk,
                side,
            );
        }
        for (slot, unit) in self.units.iter_mut().enumerate() {
            let a = unit.begin.saturating_sub(at).min(chunk.len());
            let b = unit.end.saturating_sub(at).min(chunk.len());
            if a < b {
                unit.stream.run(
                    &mut chunk[a..b],
                    at + a - unit.begin,
                    if slot == 0 { side } else { None },
                )?;
            }
            chunk[b..].fill([0.; 2]);
        }
        Ok(())
    }
    fn prime(&mut self) -> ProcessResult {
        let mut block = [[0.; 2]; BLOCK];
        for at in (0..self.latency).step_by(BLOCK) {
            self.feed(at, &mut block[..BLOCK.min(self.latency - at)], None)?;
        }
        Ok(())
    }
    fn process(
        &mut self,
        prior: &[Stage],
        offset: usize,
        end: usize,
        out: &mut [Frame],
        skip: usize,
    ) -> ProcessResult {
        let first = offset.max(self.start);
        let last = (offset + out.len()).min(end);
        if first >= last {
            return Ok(());
        }
        let at = first - self.start + self.latency;
        let chunk = &mut out[first - offset..last - offset];
        let side = self
            .key
            .map(|idx| &prior[idx].signal[skip + first - offset..skip + last - offset]);
        self.feed(at, chunk, side)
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
    #[cfg(feature = "desktop")]
    pub fn prepare(mix: &Mix, path: &Path, plugins: &[&str]) -> Result<(Self, Vec<Effect>)> {
        ensure!(!mix.on_disk(), "use the streaming mixer for disk sessions");
        Self::compile(mix, path, plugins, true)
    }
    pub(super) fn compile(
        mix: &Mix,
        path: &Path,
        plugins: &[&str],
        verify: bool,
    ) -> Result<(Self, Vec<Effect>)> {
        let (order, inputs) = mix.plan(path)?;
        let _banks = if mix.on_disk() {
            None
        } else {
            Some(crate::midi::soundfont::retain(mix)?)
        };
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
            meter: !mix.on_disk(),
            frames: 0,
            position: 0,
            edited: false,
            delay: 0,
        };
        let build = (|| -> Result<()> {
            let mut ids = BTreeMap::new();
            let mut budget = 4 * (audio::MAX_FRAMES + audio::MAX_TAIL);
            for n in order {
                let mut stage = Stage {
                    track: None,
                    inputs: vec![],
                    prefader: vec![],
                    tap: n.sends.iter().any(|s| s.pre) && !n.arrangement.mute,
                    end: 0,
                    warm_from: 0,
                    #[cfg(feature = "desktop")]
                    touch: Arc::new(std::sync::atomic::AtomicU32::new(f32::NAN.to_bits())),
                    #[cfg(feature = "desktop")]
                    fader: Arc::new(std::sync::atomic::AtomicU32::new(n.level.to_bits())),
                    level: n.level,
                    trim: n.trim.clone(),
                    balance: n.arrangement.balance(),
                    target: n.level,
                    ramp: 0,
                    peak: 0.,
                    signal: [[0.; 2]; BLOCK],
                    upstream: 0,
                    lag: 0,
                    window: vec![],
                };
                let mut chain = vec![];
                let mut input = vec![];
                let mut media = None;
                let mut key = None;
                let mut origin = 0;
                match n.source {
                    Source::Bus => {
                        for &(name, gain, pre) in &inputs[n.id.as_str()] {
                            let idx: usize = ids[name];
                            stage.inputs.push((idx, gain, pre));
                            stage.end = stage.end.max(graph.stages[idx].end);
                            stage.upstream = stage.upstream.max(graph.stages[idx].lag);
                        }
                        if let Some(i) = &n.insert
                            && !i.bypassed
                        {
                            let bin = binaries
                                .get(&i.sha256)
                                .with_context(|| format!("supply matching CLAP for {}", n.id))?;
                            chain.push((0, i.at(bin, origin)?));
                        }
                    }
                    Source::Track { .. } | Source::Audio { .. } | Source::Midi(_) => {
                        let effect = if mix.on_disk() {
                            let (src, start, end) =
                                super::multitrack::Media::open(path, n, mix.grid, verify)?;
                            media = Some(src);
                            origin = start;
                            stage.end = end;
                            let mut first = n.first_effect(&binaries)?;
                            if let (Some(e), Some(i)) = (&mut first, &n.insert) {
                                e.automate(i, origin)?;
                            }
                            first
                        } else {
                            let (source, effect, start) = n.material(path, &binaries, mix.grid)?;
                            input = source;
                            origin = start;
                            stage.end = start + input.len();
                            effect
                        };
                        if let Some(effect) = effect {
                            key = n.sidechain.as_ref().map(|id| ids[id.as_str()]);
                            if let Some(k) = key {
                                stage.upstream = graph.stages[k].lag;
                            }
                            chain.push((0, effect));
                        }
                    }
                }
                for (j, i) in n.after.iter().enumerate().filter(|(_, i)| !i.bypassed) {
                    let bin = binaries
                        .get(&i.sha256)
                        .with_context(|| format!("supply matching CLAP for {}", n.id))?;
                    chain.push((j + 1, i.at(bin, origin)?));
                }
                stage.lag = stage.upstream;
                if media.is_some() || !chain.is_empty() || !input.is_empty() {
                    stage.track = Some(Track {
                        owner: effects.len(),
                        // Sample tails, envelopes and controllers depend on the full prefix.
                        history: if matches!(media, Some(super::multitrack::Media::SoundFont(_))) {
                            None
                        } else {
                            Some(0)
                        },
                        units: vec![],
                        input: Arc::new(input),
                        media,
                        start: origin,
                        latency: 0,
                        key,
                    });
                    // Register ownership before any fallible activation. On
                    // failure finish() deactivates every started processor.
                    graph.stages.push(stage);
                    let current = graph.stages.last_mut().unwrap();
                    let t = current.track.as_mut().unwrap();
                    for (slot, mut effect) in chain {
                        let (stream, timing) = effect.start(RenderMode::Realtime, BLOCK)?;
                        let history = match effect.1 {
                            _ if effect.has_automation() => None,
                            host::PRODUCT | host::DUCK if timing.latency_frames == 0 => Some(0),
                            host::LATE
                                if timing.latency_frames == 137 && timing.tail_frames == 12000 =>
                            {
                                Some(12137)
                            }
                            _ => None,
                        };
                        t.history = t.history.zip(history).map(|(a, b)| a + b);
                        let begin = t.latency;
                        t.latency += timing.latency_frames;
                        current.end += timing.tail_frames;
                        t.units.push(Unit {
                            slot,
                            stream: Box::new(stream),
                            begin,
                            end: current.end - origin + t.latency,
                        });
                        effects.push(effect);
                    }
                    if current.inputs.is_empty() && t.media.is_none() {
                        Arc::make_mut(&mut t.input)
                            .resize(current.end - origin + t.latency, [0.; 2]);
                    } else if !current.inputs.is_empty() {
                        current.lag += t.latency;
                    }
                    stage = graph.stages.pop().unwrap();
                }
                graph.delay = graph.delay.max(stage.lag);
                ids.insert(n.id.as_str(), graph.stages.len());
                graph.stages.push(stage);
                let stage = graph.stages.last_mut().unwrap();
                if mix.on_disk() {
                    ensure!(
                        stage.end <= super::multitrack::LIMIT + audio::MAX_TAIL,
                        "disk mix too long"
                    );
                } else {
                    ensure!(
                        stage.end <= audio::MAX_FRAMES + audio::MAX_TAIL,
                        "mix too long"
                    );
                    budget = budget
                        .checked_sub(stage.end)
                        .context("mix exceeds buffer budget")?;
                }
                if let Some(track) = &mut stage.track {
                    ensure!(
                        track.key.is_none() || track.latency == 0,
                        "delayed key inputs unsupported"
                    );
                    if stage.inputs.is_empty() {
                        track.prime().map_err(anyhow::Error::msg)?;
                    }
                }
            }
            if graph.delay > 0 {
                ensure!(
                    graph.delay <= host::RATE as usize,
                    "cumulative bus latency exceeds one second"
                );
                for stage in &mut graph.stages {
                    stage
                        .window
                        .resize(graph.delay - stage.lag + BLOCK, [0.; 2]);
                }
            }
            for s in &mut graph.stages {
                if s.tap {
                    s.prefader.resize(graph.delay - s.lag + BLOCK, [0.; 2]);
                }
            }
            if graph.delay > 0 {
                graph.prime_buses().map_err(anyhow::Error::msg)?;
            }
            graph.display = mix.nodes.iter().map(|n| ids[n.id.as_str()]).collect();
            for &(name, gain, _) in &inputs["master"] {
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
    // Independent DSP state, shared immutable media. Verify that opening the
    // same mix a second time did not race an edit on disk.
    #[cfg(feature = "desktop")]
    pub fn standby(&self, mix: &Mix, path: &Path, plugins: &[&str]) -> Result<(Self, Vec<Effect>)> {
        let (mut other, owners) = Self::prepare(mix, path, plugins)?;
        let mut matches = self.frames == other.frames;
        for (a, b) in self.stages.iter().zip(&mut other.stages) {
            if let (Some(src), Some(dst)) = (&a.track, &mut b.track) {
                matches &= src.input == dst.input && a.end == b.end;
                dst.input = Arc::clone(&src.input);
            }
        }
        if !matches {
            other.finish(owners);
            anyhow::bail!("input changed preparing standby")
        }
        Ok((other, owners))
    }
    pub fn run(&mut self, offset: usize, out: &mut [Frame]) -> ProcessResult {
        self.process::<false>(offset, out)
    }
    fn prime_buses(&mut self) -> ProcessResult {
        for at in (0..self.delay).step_by(BLOCK) {
            self.tick::<false>(at, BLOCK.min(self.delay - at))?;
        }
        Ok(())
    }
    // At clock t a stage emits timeline frame t-lag. Each window retains
    // the additional samples needed by slower paths and aligned solo taps.
    fn tick<const WARM: bool>(&mut self, tick: usize, n: usize) -> ProcessResult {
        let delay = self.delay;
        for i in 0..self.stages.len() {
            let (prior, rest) = self.stages.split_at_mut(i);
            let stage = &mut rest[0];
            let buf = &mut stage.signal[..n];
            buf.fill([0.; 2]);
            if WARM && delay == 0 && (tick + n <= stage.warm_from || tick >= stage.end) {
                if stage.tap {
                    stage.prefader[..n].fill([0.; 2]);
                }
                continue;
            }
            let skip = stage.upstream.saturating_sub(tick).min(n);
            let at = tick.saturating_sub(stage.upstream);
            if stage.inputs.is_empty() {
                // A keyed track inherits its detector's lag exactly.
                if let Some(t) = &mut stage.track {
                    t.process(prior, at, stage.end, &mut buf[skip..], skip)?;
                }
            } else {
                for &(idx, gain, pre) in &stage.inputs {
                    let src = &prior[idx];
                    let data = if pre {
                        if !src.tap {
                            continue;
                        }
                        let begin = delay - stage.upstream;
                        &src.prefader[begin..begin + n]
                    } else if delay == 0 {
                        &src.signal[..n]
                    } else {
                        let begin = delay - stage.upstream;
                        &src.window[begin..begin + n]
                    };
                    for (dst, value) in buf.iter_mut().flatten().zip(data.iter().flatten()) {
                        *dst += value * gain;
                        if !dst.is_finite() {
                            return Err("sum overflow");
                        }
                    }
                }
                if let Some(t) = &mut stage.track {
                    t.feed(at, &mut buf[skip..], None)?;
                    let pad = stage.lag.saturating_sub(tick).min(n);
                    buf[..pad].fill([0.; 2]);
                }
            }
            if stage.tap {
                let start = delay - stage.lag;
                stage.prefader[start..start + n].copy_from_slice(buf);
            }
            #[cfg(feature = "desktop")]
            let touch = f32::from_bits(stage.touch.load(std::sync::atomic::Ordering::Relaxed));
            #[cfg(not(feature = "desktop"))]
            let touch = f32::NAN;
            #[cfg(feature = "desktop")]
            if !self.meter {
                let target = f32::from_bits(stage.fader.load(std::sync::atomic::Ordering::Relaxed));
                if target != stage.target {
                    stage.target = target;
                    stage.ramp = 128;
                }
            }
            let active = &mut buf[stage.lag.saturating_sub(tick).min(n)..];
            if stage.ramp == 0 && stage.trim.is_empty() && !touch.is_finite() {
                let [l, r] = stage.balance.map(|b| stage.level * b);
                // No interpolation or lane lookup for a stationary fader.
                if l != 1. || r != 1. {
                    for pair in active.iter_mut() {
                        pair[0] *= l;
                        pair[1] *= r;
                    }
                }
                if !active.iter().flatten().all(|x| x.is_finite()) {
                    return Err("gain overflow");
                }
            } else {
                for (j, frame) in active.iter_mut().enumerate() {
                    if stage.ramp != 0 {
                        stage.level += (stage.target - stage.level) / stage.ramp as f32;
                        stage.ramp -= 1;
                        if stage.ramp == 0 {
                            stage.level = stage.target;
                        }
                    }
                    let gain = stage.level
                        * if touch.is_finite() {
                            touch
                        } else {
                            crate::automation::gain(&stage.trim, tick.saturating_sub(stage.lag) + j)
                        };
                    for (v, b) in frame.iter_mut().zip(stage.balance) {
                        *v *= gain * b;
                        if !v.is_finite() {
                            return Err("gain overflow");
                        }
                    }
                }
            }
            if delay > 0 {
                let start = delay - stage.lag;
                stage.window[start..start + n].copy_from_slice(buf);
            }
        }
        for s in &mut self.stages {
            if delay > 0 {
                s.signal[..n].copy_from_slice(&s.window[..n]);
                s.window.copy_within(n..n + delay - s.lag, 0);
                if s.tap {
                    s.prefader.copy_within(n..n + delay - s.lag, 0);
                }
            }
            if self.meter && !WARM && tick >= delay {
                for v in s.signal[..n].iter().flatten() {
                    s.peak = s.peak.max(v.abs());
                }
            }
        }
        Ok(())
    }
    fn process<const WARM: bool>(&mut self, offset: usize, out: &mut [Frame]) -> ProcessResult {
        self.tick::<WARM>(offset + self.delay, out.len())?;
        self.position = offset + out.len();
        if WARM {
            return Ok(());
        }
        out.fill([0.; 2]);
        sum(&self.master, &self.stages, offset, out)?;
        if self.meter {
            for v in out.iter().flatten() {
                self.master_peak = self.master_peak.max(v.abs());
            }
        }
        Ok(())
    }
    // Monitor post-fader taps instead of summing the master a second time.
    // Keep a selected main bus only once, even when its inputs are selected.
    // Parallel sends are independent signal paths and remain audible.
    pub(super) fn monitor(&mut self, mix: &Mix, rows: &[usize]) {
        if rows.is_empty() {
            return;
        }
        let ids: BTreeMap<_, _> = mix
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id.as_str(), i))
            .collect();
        let mut chosen = vec![false; self.display.len()];
        for &i in rows {
            chosen[i] = true;
        }
        self.master.clear();
        for (i, &enabled) in chosen.iter().enumerate() {
            if !enabled {
                continue;
            }
            let mut cursor = i;
            // The routing plan is already checked for cycles.
            while let Some(&dest) = mix.nodes[cursor]
                .output
                .as_deref()
                .and_then(|id| ids.get(id))
            {
                cursor = dest;
                if chosen[cursor] {
                    break;
                }
            }
            if cursor == i || !chosen[cursor] {
                self.master.push((self.display[i], 1.));
            }
        }
    }
    pub fn listen(&self, row: usize, buf: &mut [Frame]) {
        if row > self.display.len() {
            buf.fill([0.; 2]);
        } else if row != 0 {
            buf.copy_from_slice(&self.stages[self.display[row - 1]].signal[..buf.len()]);
        }
    }
    #[cfg(feature = "desktop")]
    pub fn peaks(&mut self, out: &mut [f32]) {
        out[0] = std::mem::take(&mut self.master_peak);
        for (dst, &i) in out[1..].iter_mut().zip(&self.display) {
            *dst = std::mem::take(&mut self.stages[i].peak);
        }
    }
    #[cfg(feature = "desktop")]
    pub fn parameter(
        &mut self,
        effects: &mut [Effect],
        row: usize,
        slot: usize,
        index: usize,
        text: &str,
    ) -> Result<()> {
        let track = self.stages[self.display[row]]
            .track
            .as_mut()
            .context("not a track")?;
        ensure!(index < 6, "unexpected parameter");
        let (active, unit) = track
            .units
            .iter_mut()
            .enumerate()
            .find(|(_, u)| u.slot == slot)
            .context("inactive insert")?;
        let value = effects[track.owner + active].normalized(index as u32 + 2, text)?;
        unit.stream.set(index, value);
        self.edited = true;
        Ok(())
    }
    #[cfg(feature = "desktop")]
    pub fn set_level(&mut self, index: usize, gain: f32, playing: bool) {
        let s = &mut self.stages[self.display[index]];
        self.edited = true;
        s.target = gain;
        s.ramp = if playing { 128 } else { 0 };
        if !playing {
            s.level = gain;
        }
    }
    #[cfg(feature = "desktop")]
    pub(super) fn taps(&self) -> Vec<Arc<std::sync::atomic::AtomicU32>> {
        self.display
            .iter()
            .map(|&i| self.stages[i].touch.clone())
            .collect()
    }
    #[cfg(feature = "desktop")]
    pub(super) fn faders(&self) -> Vec<Arc<std::sync::atomic::AtomicU32>> {
        self.display
            .iter()
            .map(|&i| self.stages[i].fader.clone())
            .collect()
    }
    // Work backwards through the routing plan. A compressor may require its
    // key long before the destination, even after that source has ended.
    fn warm_start(&mut self, to: usize) -> usize {
        for s in &mut self.stages {
            s.warm_from = to;
        }
        if self.delay > 0 {
            return 0;
        }
        let mut first = to;
        for i in (0..self.stages.len()).rev() {
            let (prior, rest) = self.stages.split_at_mut(i);
            let s = &mut rest[0];
            if s.end <= s.warm_from {
                s.warm_from = to;
                continue;
            }
            if let Some(t) = &s.track {
                s.warm_from = match t.history {
                    Some(n) => s.warm_from.saturating_sub(n).max(t.start),
                    None => t.start,
                }
                .min(to);
                if let Some(k) = t.key {
                    prior[k].warm_from = prior[k].warm_from.min(s.warm_from);
                }
            }
            for &(k, ..) in &s.inputs {
                prior[k].warm_from = prior[k].warm_from.min(s.warm_from);
            }
            first = first.min(s.warm_from);
        }
        first
    }
    fn reset(&mut self) -> ProcessResult {
        for s in &mut self.stages {
            s.window.fill([0.; 2]);
            s.prefader.fill([0.; 2]);
            s.level = s.target;
            s.ramp = 0;
            if let Some(track) = &mut s.track {
                for unit in &mut track.units {
                    unit.stream.reset()?;
                }
                if s.inputs.is_empty() {
                    track.prime()?;
                }
            }
        }
        self.prime_buses()?;
        self.edited = false;
        Ok(())
    }
    // Run with the device callback excluded. Reuse an uninterrupted prefix
    // only when all controls and levels are still the ones that produced it.
    #[cfg(feature = "desktop")]
    pub fn seek(&mut self, to: usize) -> ProcessResult {
        self.seek_until(to, || false)
    }
    pub fn seek_until(&mut self, to: usize, cancel: impl Fn() -> bool) -> ProcessResult {
        if to > self.frames {
            return Err("seek past end");
        }
        let earliest = self.warm_start(to);
        let from = if !self.edited && (earliest..=to).contains(&self.position) {
            self.position
        } else {
            self.reset()?;
            earliest
        };
        let mut block = [[0.; 2]; BLOCK];
        for offset in (from..to).step_by(BLOCK) {
            if cancel() {
                // A partially warmed graph is never a reusable prefix.
                self.edited = true;
                return Err("seek cancelled");
            }
            self.process::<true>(offset, &mut block[..BLOCK.min(to - offset)])?;
        }
        self.position = to;
        self.master_peak = 0.;
        for s in &mut self.stages {
            s.peak = 0.;
        }
        Ok(())
    }
    pub fn finish(self, effects: Vec<Effect>) {
        for (u, mut effect) in self
            .stages
            .into_iter()
            .filter_map(|s| s.track)
            .flat_map(|t| t.units)
            .zip(effects)
        {
            effect.finish(*u.stream);
        }
    }
}

// Diagnostic for a cold seek. Include reset and priming on both paths, but
// exclude plugin loading and the full suffix comparison from the timings.
#[cfg(feature = "desktop")]
pub fn check_seek(path: &Path, to: usize, plugins: &[&str]) -> Result<()> {
    use std::time::Instant;
    let mix = Mix::read(path)?;
    let (mut slow, owners) = Graph::compile(&mix, path, plugins, true)?;
    let result = (|| -> Result<()> {
        ensure!(to < slow.frames, "select a frame before the end");
        let (mut fast, instances) = Graph::compile(&mix, path, plugins, true)?;
        let run = (|| -> Result<()> {
            let mut a = [[0.; 2]; BLOCK];
            let mut b = a;
            let first = fast.warm_start(to);
            let start = Instant::now();
            slow.reset().map_err(anyhow::Error::msg)?;
            for offset in (0..to).step_by(BLOCK) {
                slow.run(offset, &mut a[..BLOCK.min(to - offset)])
                    .map_err(anyhow::Error::msg)?;
            }
            let before = start.elapsed();
            let start = Instant::now();
            fast.seek(to).map_err(anyhow::Error::msg)?;
            let after = start.elapsed();
            for offset in (to..slow.frames).step_by(BLOCK) {
                let n = BLOCK.min(slow.frames - offset);
                slow.run(offset, &mut a[..n]).map_err(anyhow::Error::msg)?;
                fast.run(offset, &mut b[..n]).map_err(anyhow::Error::msg)?;
                let compare = |x: &Block, y: &Block, stage: usize| -> Result<()> {
                    if let Some(i) = x[..n]
                        .iter()
                        .zip(y)
                        .position(|(x, y)| x.map(f32::to_bits) != y.map(f32::to_bits))
                    {
                        anyhow::bail!("seek mismatch at frame {} stage {stage}", offset + i);
                    }
                    Ok(())
                };
                compare(&a, &b, 0)?;
                for (i, (x, y)) in slow.stages.iter().zip(&fast.stages).enumerate() {
                    compare(&x.signal, &y.signal, i + 1)?;
                }
            }
            println!(
                "seek {to} frames: full {} us, optimized {} us, replayed {} frames, bit-identical {} frames (master + {} stages)",
                before.as_micros(),
                after.as_micros(),
                to - first,
                slow.frames - to,
                slow.stages.len()
            );
            Ok(())
        })();
        fast.finish(instances);
        run
    })();
    slow.finish(owners);
    result
}
