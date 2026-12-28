//! Offline host for the VOLUND examples and SMIDJA test fixtures. Never load a path from a project.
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

struct Offline;
impl SharedHandler<'_> for Offline {
    fn request_restart(&self) {}
    fn request_process(&self) {}
    fn request_callback(&self) {}
}
impl HostHandlers for Offline {
    type Shared<'a> = Offline;
    type MainThread<'a> = ();
    type AudioProcessor<'a> = ();
}

pub struct Effect(PluginInstance<Offline>, pub &'static str);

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
                [PRODUCT, BLADE, LATE, DUCK]
                    .into_iter()
                    .find(|s| s.as_bytes() == id.to_bytes())
            })
            .context("expected Plain Gain, First Blade or the SMIDJA test fixture")?;
        let plugin_id = std::ffi::CString::new(id)?;
        let mut plugin =
            PluginInstance::<Offline>::new(|_| Offline, |_| (), &entry, &plugin_id, &info)?;
        let handle = plugin.plugin_handle();
        let ports = handle
            .get_extension::<PluginAudioPorts>()
            .context("missing audio ports")?;
        for input in [true, false] {
            let mut buf = AudioPortInfoBuffer::new();
            let count = if input && id == DUCK { 2 } else { 1 };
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
                    BLADE => 6,
                    _ => 1,
                },
            "unexpected parameter count"
        );
        Ok(Self(plugin, id))
    }

    pub fn set(&mut self, id: u32, value: &str) -> Result<()> {
        let id = ClapId::new(id);
        let params = self
            .0
            .plugin_handle()
            .get_extension::<PluginParams>()
            .context("missing CLAP parameters")?;
        let v = params
            .text_to_value(&self.0.plugin_handle(), id, &std::ffi::CString::new(value)?)
            .context("invalid parameter")?;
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
        let keyed = self.1 == DUCK;
        ensure!(side.is_none() || keyed, "no sidechain input on {}", self.1);
        ensure!((1..=BLOCK).contains(&block), "block must be 1..512 frames");
        let h = self.0.plugin_handle();
        if let Some(render) = h.get_extension::<PluginRender>() {
            render.set(&h, RenderMode::Offline)?;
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
        let mut ports_in = AudioPorts::with_capacity(4, 2);
        let mut key = [[0f32; BLOCK]; 2];
        let mut ports_out = AudioPorts::with_capacity(2, 1);
        let mut input = [[0f32; BLOCK]; 2];
        let mut output = [[0f32; BLOCK]; 2];
        let result: Result<Timing> = (|| {
            let h = processor.plugin_handle();
            let tail = h
                .get_extension::<PluginTail>()
                .map_or(TailLength::Finite(0), |ext| ext.get(&h));
            let timing = Timing::new(latency, tail)?;
            let total = audio
                .len()
                .checked_add(timing.tail_frames + timing.latency_frames)
                .context("render too long")?;
            audio.resize(total, [0.; 2]);
            for (index, chunk) in audio.chunks_mut(block).enumerate() {
                let n = chunk.len();
                for (i, frame) in chunk.iter().enumerate() {
                    input[0][i] = frame[0];
                    input[1][i] = frame[1];
                }
                output.fill([0.; BLOCK]);
                if keyed {
                    for i in 0..n {
                        let [l, r] = side
                            .and_then(|x| x.get(index * block + i))
                            .copied()
                            .unwrap_or_default();
                        key[0][i] = l;
                        key[1][i] = r;
                    }
                }
                let buffers = ports_in.with_input_buffers(
                    [&mut input, &mut key]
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
                    channels: AudioPortBufferType::f32_output_only(
                        output.iter_mut().map(|x| &mut x[..n]),
                    ),
                }]);
                processor.process(
                    &buffers,
                    &mut out,
                    &InputEvents::empty(),
                    &mut OutputEvents::void(),
                    Some((index * block) as u64),
                    None,
                )?;
                for (i, frame) in chunk.iter_mut().enumerate() {
                    *frame = [output[0][i], output[1][i]];
                    ensure!(
                        frame.iter().all(|v| v.is_finite()),
                        "nonfinite plugin output"
                    );
                }
            }
            audio.drain(..timing.latency_frames);
            Ok(timing)
        })();
        self.0.deactivate(processor.stop_processing());
        result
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
