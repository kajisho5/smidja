//! An opt-in second output. The microphone clock drives the cue, without
//! waiting for backing audio, PipeWire or disk in the capture callback.
use super::*;
use std::{
    io::Write,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
};
const N: usize = 512;
type Chunk = ([Frame; N], usize);

pub(super) struct Feed {
    audio: SyncSender<Chunk>,
    child: Child,
    pub failed: Arc<AtomicBool>,
}
pub(super) struct Return {
    backing: Receiver<Chunk>,
    send: SyncSender<Chunk>,
    current: Chunk,
    index: usize,
    voice: f32,
    music: f32,
    failed: Arc<AtomicBool>,
}
impl Drop for Feed {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Feed {
    pub fn push(&self, pcm: &[Frame]) {
        for samples in pcm.chunks(N) {
            let mut block = [[0.; 2]; N];
            block[..samples.len()].copy_from_slice(samples);
            if self.audio.try_send((block, samples.len())).is_err() {
                self.failed.store(true, Ordering::Relaxed);
            }
        }
    }
    pub fn open() -> Result<Option<(Self, Return)>> {
        let Ok(target) = std::env::var("SMIDJA_CUE_TARGET") else {
            return Ok(None);
        };
        ensure!(
            !target.is_empty()
                && target.len() <= 200
                && !target.starts_with('-')
                && target
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b)),
            "use a PipeWire headphone target"
        );
        let gain = |key: &str, default: f32| -> Result<f32> {
            let g = std::env::var(key).map_or(Ok(default), |s| s.parse::<f32>())?;
            ensure!((0.0..=1.).contains(&g), "monitor gain must be 0..1");
            Ok(g)
        };
        let voice = gain("SMIDJA_CUE_MIC", 0.2)?;
        let music = gain("SMIDJA_CUE_MIX", 0.5)?;
        let name = format!("smidja-cue-{}", std::process::id());
        let props = format!(
            "{{ node.name = {name} node.dont-fallback = true node.dont-reconnect = true adapter.auto-port-config = {{ mode = dsp monitor = false position = preserve }} }}"
        );
        let mut child = Command::new("pw-play")
            .args([
                "--raw",
                "--target",
                &target,
                "--latency",
                "11ms",
                "--format",
                "f32",
                "--rate",
                "48000",
                "--channels",
                "2",
                "--channel-map",
                "stereo",
                "-P",
                &props,
                "-",
            ])
            .stdin(Stdio::piped())
            .spawn()?;
        let mut pipe = child.stdin.take().unwrap();
        let (audio, backing) = mpsc::sync_channel(48);
        let (send, rx) = mpsc::sync_channel::<Chunk>(24);
        let failed = Arc::new(AtomicBool::new(false));
        let feed = Self {
            audio,
            child,
            failed: failed.clone(),
        };
        let flag = failed.clone();
        thread::Builder::new()
            .name("smidja-cue".into())
            .spawn(move || {
                let mut bytes = [0; N * 8];
                for (data, n) in rx {
                    for (out, v) in bytes
                        .as_chunks_mut::<4>()
                        .0
                        .iter_mut()
                        .zip(data[..n].as_flattened())
                    {
                        out.copy_from_slice(&v.to_ne_bytes());
                    }
                    if pipe.write_all(&bytes[..n * 8]).is_err() {
                        flag.store(true, Ordering::Relaxed);
                        break;
                    }
                }
            })?;
        eprintln!("Headphone monitor {name} > {target}");
        Ok(Some((
            feed,
            Return {
                backing,
                send,
                current: ([[0.; 2]; N], 0),
                index: 0,
                voice,
                music,
                failed,
            },
        )))
    }
}
impl Return {
    pub fn monitor(&mut self, data: &[Frame]) {
        for samples in data.chunks(N) {
            let mut output = [[0.; 2]; N];
            for (out, sample) in output.iter_mut().zip(samples) {
                if self.index == self.current.1
                    && let Ok(block) = self.backing.try_recv()
                {
                    self.current = block;
                    self.index = 0;
                }
                let pair = if self.index < self.current.1 {
                    self.index += 1;
                    self.current.0[self.index - 1]
                } else {
                    [0.; 2]
                };
                for ((o, v), sample) in out.iter_mut().zip(pair).zip(sample) {
                    let sum = v * self.music + sample * self.voice;
                    *o = if sum.is_finite() {
                        sum.clamp(-1., 1.)
                    } else {
                        0.
                    };
                }
            }
            if self.send.try_send((output, samples.len())).is_err() {
                self.failed.store(true, Ordering::Relaxed);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cue_uses_its_own_gains_and_never_writes_to_input() {
        let (b, backing) = mpsc::sync_channel(2);
        let (send, rx) = mpsc::sync_channel(1);
        let mut r = Return {
            backing,
            send,
            current: ([[0.; 2]; N], 0),
            index: 0,
            voice: 0.5,
            music: 0.25,
            failed: Arc::new(AtomicBool::new(false)),
        };
        b.send(([[1., -1.]; N], 2)).unwrap();
        let input = [[0.5, -0.5], [0.5, 0.5], [0.75, 0.75]];
        r.monitor(&input);
        r.monitor(&[[0.; 2]; N]);
        assert!(r.failed.load(Ordering::Relaxed));
        assert_eq!(
            rx.recv().unwrap().0[..3],
            [[0.5, -0.5], [0.5, 0.], [0.375, 0.375]]
        );
        assert_eq!(input[0], [0.5, -0.5]);
    }
}
