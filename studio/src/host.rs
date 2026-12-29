//! CLAP host for the VOLUND examples and SMIDJA test fixtures. Never load a path from a project.
use anyhow::{Context, Result, ensure};
use clack_extensions::{
    audio_ports::{AudioPortInfoBuffer, PluginAudioPorts},
    latency::PluginLatency,
    params::{ParamInfoBuffer, PluginParams},
    render::{PluginRender, RenderMode},
    state::PluginState,
    tail::{PluginTail, TailLength},
};
use clack_host::{events::event_types::ParamValueEvent, prelude::*, utils::ClapId};
use std::path::Path;

pub const COMP: &str = "org.smidja.compressor";
pub const EQ: &str = "org.smidja.eq";
pub fn accepts_key(id: &str) -> bool {
    matches!(id, DUCK | COMP)
}
pub const DUCK: &str = "org.smidja.duck";
pub const LATE: &str = "org.smidja.late";
#[derive(Debug, serde::Serialize)]
pub struct Timing {
    pub latency_frames: usize,
    pub tail_frames: usize,
}
impl Timing {
    fn new(delay: u32, reported: TailLength) -> Result<Self> {
        let TailLength::Finite(frames) = reported else {
            anyhow::bail!("infinite tail requires an explicit cutoff")
        };
        ensure!(delay <= RATE * 10, "latency exceeds ten seconds");
        // VOLUND includes latency in the reported tail. Flush it only once.
        let tail_frames = frames.saturating_sub(delay) as usize;
        ensure!(
            tail_frames <= crate::audio::MAX_TAIL,
            "tail exceeds twenty seconds"
        );
        Ok(Self {
            latency_frames: delay as usize,
            tail_frames,
        })
    }
}
pub const BLADE: &str = "com.example.first-blade";
pub const PRODUCT: &str = "com.example.plain-gain";
pub const RATE: u32 = 48000;
pub const BLOCK: usize = 512;
const GAIN: ClapId = ClapId::new(2);

struct Host;
impl SharedHandler<'_> for Host {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}
impl HostHandlers for Host {
    type Shared<'a> = Host;
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

#[derive(Default, Clone)]
struct Schedule {
    initial: [Option<f64>; 6],
    changes: Vec<(usize, usize, f64)>,
}
pub struct Effect(PluginInstance<Host>, pub &'static str, Schedule);

impl Effect {
    /// The caller supplies the trusted local binary explicitly on each invocation.
    pub fn open(path: &Path) -> Result<Self> {
        let info = HostInfo::new(
            "SMIDJA",
            "SMIDJA",
            "https://github.com/kajisho5/smidja",
            env!("CARGO_PKG_VERSION"),
        )?;
        // SAFETY: Only the operator-selected, trusted native CLAP is allowed here.
        // Its entry point and callbacks must obey CLAP's ABI and lifetime contract.
        let entry = unsafe { PluginEntry::load(path.canonicalize()?) }?;
        let factory = entry.get_plugin_factory().context("missing CLAP factory")?;
        let id = factory
            .plugin_descriptors()
            .find_map(|d| {
                let id = d.id()?;
                [PRODUCT, BLADE, LATE, DUCK, COMP, EQ]
                    .into_iter()
                    .find(|s| s.as_bytes() == id.to_bytes())
            })
            .context("unsupported CLAP product")?;
        let plugin_id = std::ffi::CString::new(id)?;
        let mut plugin = PluginInstance::<Host>::new(|_| Host, |_| (), &entry, &plugin_id, &info)?;
        let handle = plugin.plugin_handle();
        let ports = handle
            .get_extension::<PluginAudioPorts>()
            .context("missing audio ports")?;
        for input in [true, false] {
            let mut buf = AudioPortInfoBuffer::new();
            let count = if input && accepts_key(id) { 2 } else { 1 };
            ensure!(
                ports.count(&handle, input) == count,
                "unexpected port count"
            );
            for i in 0..count {
                ensure!(
                    ports
                        .get(&handle, i, input, &mut buf)
                        .is_some_and(|p| p.channel_count == 2),
                    "expected stereo"
                );
            }
        }
        let params = handle
            .get_extension::<PluginParams>()
            .context("missing CLAP parameters")?;
        ensure!(
            params.count(&handle)
                == match id {
                    PRODUCT => 2,
                    BLADE | EQ => 6,
                    COMP => 7,
                    _ => 1,
                },
            "unexpected parameter count"
        );
        Ok(Self(plugin, id, Schedule::default()))
    }

    pub fn has_automation(&self) -> bool {
        !self.2.changes.is_empty()
    }
    // Parse units and normalize on the main thread before activation.
    pub fn automate(&mut self, i: &crate::insert::Insert, start: usize) -> Result<()> {
        let mut plan = Schedule::default();
        for (k, c) in crate::insert::controls(&i.product)?.iter().enumerate() {
            let Some(points) = i.automation.get(c.key) else {
                continue;
            };
            let id = k as u32 + 2;
            let split = points.partition_point(|p| p.frame <= start);
            let base = points[..split].last().map_or(i.values[c.key], |p| p.value);
            let text = format!("{} {}", base, c.unit);
            self.set(id, text.trim_end())?;
            plan.initial[k] = Some(self.normalized(id, text.trim_end())?);
            for p in &points[split..] {
                let text = format!("{} {}", p.value, c.unit);
                plan.changes
                    .push((p.frame - start, k, self.normalized(id, text.trim_end())?));
            }
        }
        plan.changes.sort_by_key(|e| (e.0, e.1));
        self.2 = plan;
        Ok(())
    }
    pub fn normalized(&mut self, id: u32, value: &str) -> Result<f64> {
        let h = self.0.plugin_handle();
        h.get_extension::<PluginParams>()
            .context("missing CLAP parameters")?
            .text_to_value(&h, ClapId::new(id), &std::ffi::CString::new(value)?)
            .context("invalid parameter")
    }
    pub fn set(&mut self, id: u32, value: &str) -> Result<()> {
        let v = self.normalized(id, value)?;
        let id = ClapId::new(id);
        let params = self
            .0
            .plugin_handle()
            .get_extension::<PluginParams>()
            .context("missing CLAP parameters")?;
        let event = [ParamValueEvent::new(0, id, Pckn::match_all(), v)];
        params.flush(
            &mut self.0.inactive_plugin_handle().context("active")?,
            &InputEvents::from_buffer(&event),
            &mut OutputEvents::void(),
        );
        let actual = params
            .get_value(&self.0.plugin_handle(), id)
            .context("missing parameter")?;
        ensure!((actual - v).abs() < 1e-8, "parameter change refused");
        Ok(())
    }

    fn verify(&mut self, state: &smidja_core::State) -> Result<()> {
        let h = self.0.plugin_handle();
        let params = h
            .get_extension::<PluginParams>()
            .context("missing CLAP parameters")?;
        let mut buf = ParamInfoBuffer::new();
        for i in 0..params.count(&h) {
            let p = params
                .get_info(&h, i, &mut buf)
                .context("missing parameter info")?;
            let value = params.get_value(&h, p.id).context("missing parameter")?;
            let expected = if self.1 == PRODUCT && p.id == GAIN {
                (f64::from(state.gain_mdb) / 1000. + 60.) / 72.
            } else if let Some(text) = state.parameters.get(&p.id.get()) {
                params
                    .text_to_value(&h, p.id, &std::ffi::CString::new(text.as_str())?)
                    .context("bad parameter in history")?
            } else {
                p.default_value
            };
            ensure!(
                (value - expected).abs() < 1e-8,
                "CLAP parameter {} disagrees with history: {value} vs {expected}",
                p.id.get()
            );
        }
        Ok(())
    }
    pub fn save(&mut self) -> Result<Vec<u8>> {
        let h = self.0.plugin_handle();
        let mut bytes = Vec::new();
        h.get_extension::<PluginState>()
            .context("missing CLAP state")?
            .save(&h, &mut bytes)?;
        ensure!(!bytes.is_empty(), "empty state");
        Ok(bytes)
    }
    pub fn load(&mut self, mut bytes: &[u8], state: &smidja_core::State) -> Result<()> {
        let h = self.0.plugin_handle();
        h.get_extension::<PluginState>()
            .context("missing CLAP state")?
            .load(&h, &mut bytes)?;
        ensure!(bytes.is_empty(), "trailing state bytes");
        self.verify(state)
    }
    pub fn process(&mut self, audio: &mut Vec<[f32; 2]>, block: usize) -> Result<Timing> {
        self.process_keyed(audio, block, None)
    }
    pub fn process_keyed(
        &mut self,
        audio: &mut Vec<[f32; 2]>,
        block: usize,
        side: Option<&[crate::audio::Frame]>,
    ) -> Result<Timing> {
        ensure!(
            side.is_none() || accepts_key(self.1),
            "no sidechain input on {}",
            self.1
        );
        let (mut stream, timing) = self.start(RenderMode::Offline, block)?;
        audio.resize(
            audio.len() + timing.latency_frames + timing.tail_frames,
            [0.; 2],
        );
        let result = audio
            .chunks_mut(block)
            .enumerate()
            .try_for_each(|(i, chunk)| {
                stream.run(
                    chunk,
                    i * block,
                    side.map(|s| s.get(i * block..).unwrap_or_default()),
                )
            });
        self.finish(stream);
        result.map_err(anyhow::Error::msg)?;
        audio.drain(..timing.latency_frames);
        Ok(timing)
    }
    pub fn start(&mut self, mode: RenderMode, block: usize) -> Result<(Stream, Timing)> {
        ensure!((1..=BLOCK).contains(&block), "block must be 1..512 frames");
        let h = self.0.plugin_handle();
        if let Some(render) = h.get_extension::<PluginRender>() {
            render.set(&h, mode)?;
        }
        let stopped = self.0.activate(
            |_, _| (),
            PluginAudioConfiguration {
                sample_rate: RATE.into(),
                min_frames_count: 1,
                max_frames_count: block as u32,
            },
        )?;
        let h = self.0.plugin_handle();
        let latency = h
            .get_extension::<PluginLatency>()
            .map_or(0, |ext| ext.get(&h));
        let mut processor = stopped
            .start_processing()
            .map_err(|_| anyhow::anyhow!("start processing failed"))?;

        let h = processor.plugin_handle();
        let tail = h
            .get_extension::<PluginTail>()
            .map_or(TailLength::Finite(0), |ext| ext.get(&h));
        let timing = match Timing::new(latency, tail) {
            Ok(t) => t,
            Err(e) => {
                self.0.deactivate(processor.stop_processing());
                return Err(e);
            }
        };
        Ok((
            Stream {
                processor,
                keyed: accepts_key(self.1),
                use_main: self.1 == COMP,
                pending: [None; 6],
                schedule: self.2.clone(),
                ports_in: AudioPorts::with_capacity(4, 2),
                ports_out: AudioPorts::with_capacity(2, 1),
                input: [[0.; BLOCK]; 2],
                key: [[0.; BLOCK]; 2],
                output: [[0.; BLOCK]; 2],
            },
            timing,
        ))
    }
    pub fn finish(&mut self, stream: Stream) {
        self.0.deactivate(stream.processor.stop_processing());
    }
}

// All buffers and channel descriptors are allocated before the first audio block.
pub struct Stream {
    processor: StartedPluginAudioProcessor<Host>,
    keyed: bool,
    use_main: bool,
    pending: [Option<f64>; 6],
    schedule: Schedule,
    ports_in: AudioPorts,
    ports_out: AudioPorts,
    input: [[f32; BLOCK]; 2],
    key: [[f32; BLOCK]; 2],
    output: [[f32; BLOCK]; 2],
}
impl Stream {
    #[cfg(feature = "desktop")]
    pub fn set(&mut self, index: usize, value: f64) {
        self.pending[index] = Some(value);
    }

    pub fn reset(&mut self) -> std::result::Result<(), &'static str> {
        // Settle edits queued while paused before resetting the DSP's history.
        for (v, base) in self.pending.iter_mut().zip(self.schedule.initial) {
            if base.is_some() {
                *v = base;
            }
        }
        if self.pending.iter().any(Option::is_some) {
            self.part(&mut [[0.; 2]; 32], 0, None)?;
        }
        self.processor.reset();
        Ok(())
    }
    pub fn run(
        &mut self,
        chunk: &mut [crate::audio::Frame],
        offset: usize,
        side: Option<&[crate::audio::Frame]>,
    ) -> std::result::Result<(), &'static str> {
        if self.schedule.changes.is_empty() {
            return self.part(chunk, offset, side);
        }
        let mut k = self.schedule.changes.partition_point(|e| e.0 < offset);
        let mut pos = 0;
        while pos < chunk.len() {
            while let Some(&(at, index, value)) = self.schedule.changes.get(k)
                && at == offset + pos
            {
                self.pending[index] = Some(value);
                k += 1;
            }
            let end = self
                .schedule
                .changes
                .get(k)
                .map_or(chunk.len(), |e| (e.0 - offset).min(chunk.len()));
            self.part(
                &mut chunk[pos..end],
                offset + pos,
                side.map(|s| s.get(pos..).unwrap_or_default()),
            )?;
            pos = end;
        }
        Ok(())
    }
    pub fn unscheduled(&self) -> bool {
        self.schedule.changes.is_empty()
    }

    // Adjacent full-block inserts can lend their planar output to the next
    // processor. Keep all CLAP ports distinct, including the detector port.
    pub fn cascade<'a>(
        mut chain: impl Iterator<Item = (&'a mut Self, usize)>,
        chunk: &mut [crate::audio::Frame],
        side: Option<&[crate::audio::Frame]>,
    ) -> std::result::Result<(), &'static str> {
        let Some((mut last, offset)) = chain.next() else {
            return Ok(());
        };
        let n = chunk.len();
        for (i, frame) in chunk.iter().enumerate() {
            last.input[0][i] = frame[0];
            last.input[1][i] = frame[1];
        }
        last.planar(n, offset, side, None)?;
        for (next, offset) in chain {
            next.planar(n, offset, None, Some(&mut last.output))?;
            last = next;
        }
        for (i, frame) in chunk.iter_mut().enumerate() {
            *frame = [last.output[0][i], last.output[1][i]];
        }
        Ok(())
    }

    fn part(
        &mut self,
        chunk: &mut [crate::audio::Frame],
        offset: usize,
        side: Option<&[crate::audio::Frame]>,
    ) -> std::result::Result<(), &'static str> {
        Self::cascade(std::iter::once((self, offset)), chunk, side)
    }
    fn planar(
        &mut self,
        n: usize,
        offset: usize,
        side: Option<&[crate::audio::Frame]>,
        previous: Option<&mut [[f32; BLOCK]; 2]>,
    ) -> std::result::Result<(), &'static str> {
        let Self {
            processor,
            ports_in,
            ports_out,
            input,
            key,
            output,
            ..
        } = self;
        let keyed = self.keyed;
        let input = previous.unwrap_or(input);
        for channel in output.iter_mut() {
            channel[..n].fill(0.);
        }
        if keyed {
            if self.use_main && side.is_none() {
                for (dst, src) in key.iter_mut().zip(input.iter()) {
                    dst[..n].copy_from_slice(&src[..n]);
                }
            } else {
                let src = side.unwrap_or_default();
                let count = n.min(src.len());
                for (i, &[l, r]) in src[..count].iter().enumerate() {
                    key[0][i] = l;
                    key[1][i] = r;
                }
                for channel in key.iter_mut() {
                    channel[count..n].fill(0.);
                }
            }
        }
        let buffers = ports_in.with_input_buffers(
            [input, key]
                .into_iter()
                .take(if keyed { 2 } else { 1 })
                .map(|port| AudioPortBuffer {
                    latency: 0,
                    channels: AudioPortBufferType::f32_input_only(
                        port.iter_mut().map(|x| InputChannel::variable(&mut x[..n])),
                    ),
                }),
        );
        let mut out = ports_out.with_output_buffers([AudioPortBuffer {
            latency: 0,
            channels: AudioPortBufferType::f32_output_only(output.iter_mut().map(|x| &mut x[..n])),
        }]);
        // Coalesce mouse motion to one event per parameter per audio block.
        let mut events = [ParamValueEvent::new(0, ClapId::new(2), Pckn::match_all(), 0.); 6];
        let mut count = 0;
        for (i, value) in self.pending.iter_mut().enumerate() {
            if let Some(v) = value.take() {
                events[count] =
                    ParamValueEvent::new(0, ClapId::new(i as u32 + 2), Pckn::match_all(), v);
                count += 1;
            }
        }
        processor
            .process(
                &buffers,
                &mut out,
                &InputEvents::from_buffer(&&events[..count]),
                &mut OutputEvents::void(),
                Some(offset as u64),
                None,
            )
            .map_err(|_| "CLAP processing failed")?;
        for channel in output.iter() {
            if !channel[..n].iter().all(|v| v.is_finite()) {
                return Err("nonfinite plugin output");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_tail_is_not_silently_truncated() {
        assert!(Timing::new(0, TailLength::Infinite).is_err());
        assert!(Timing::new(0, TailLength::Finite(RATE * 21)).is_err());
        assert_eq!(
            Timing::new(137, TailLength::Finite(0)).unwrap().tail_frames,
            0
        );
    }
}
