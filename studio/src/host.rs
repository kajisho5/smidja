//! Offline host for the VOLUND Plain Gain and First Blade examples. Never load a path from a project.
use anyhow::{Context, Result, ensure};
use clack_extensions::{
    audio_ports::{AudioPortInfoBuffer, PluginAudioPorts},
    params::{ParamInfoBuffer, PluginParams},
    render::{PluginRender, RenderMode},
    state::PluginState,
};
use clack_host::{events::event_types::ParamValueEvent, prelude::*, utils::ClapId};
use std::path::Path;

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
                [PRODUCT, BLADE]
                    .into_iter()
                    .find(|s| s.as_bytes() == id.to_bytes())
            })
            .context("expected VOLUND Plain Gain or First Blade")?;
        let plugin_id = std::ffi::CString::new(id)?;
        let mut plugin =
            PluginInstance::<Offline>::new(|_| Offline, |_| (), &entry, &plugin_id, &info)?;
        let handle = plugin.plugin_handle();
        let ports = handle
            .get_extension::<PluginAudioPorts>()
            .context("missing audio ports")?;
        for input in [true, false] {
            let mut buf = AudioPortInfoBuffer::new();
            ensure!(
                ports.count(&handle, input) == 1
                    && ports
                        .get(&handle, 0, input, &mut buf)
                        .is_some_and(|p| p.channel_count == 2),
                "expected a single stereo port"
            );
        }
        let params = handle
            .get_extension::<PluginParams>()
            .context("missing CLAP parameters")?;
        ensure!(
            params.count(&handle) == if id == PRODUCT { 2 } else { 6 },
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
    pub fn process(&mut self, audio: &mut [[f32; 2]], block: usize) -> Result<()> {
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
        let mut processor = stopped
            .start_processing()
            .map_err(|_| anyhow::anyhow!("start processing failed"))?;
        let mut ports_in = AudioPorts::with_capacity(2, 1);
        let mut ports_out = AudioPorts::with_capacity(2, 1);
        let mut input = [[0f32; BLOCK]; 2];
        let mut output = [[0f32; BLOCK]; 2];
        let result: Result<()> = (|| {
            for (index, chunk) in audio.chunks_mut(block).enumerate() {
                let n = chunk.len();
                for (i, frame) in chunk.iter().enumerate() {
                    input[0][i] = frame[0];
                    input[1][i] = frame[1];
                }
                output.fill([0.; BLOCK]);
                let buffers = ports_in.with_input_buffers([AudioPortBuffer {
                    latency: 0,
                    channels: AudioPortBufferType::f32_input_only(
                        input
                            .iter_mut()
                            .map(|x| InputChannel::variable(&mut x[..n])),
                    ),
                }]);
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
            Ok(())
        })();
        self.0.deactivate(processor.stop_processing());
        result
    }
}
