//! A row names a post-fader tap and optionally a project region.
//! Keep the entire routing graph active, including sidechain sources.
use super::{Mix, graph::Graph, multitrack};
use crate::{
    audio::Frame,
    host::{BLOCK, RATE},
    project,
};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{collections::BTreeSet, fs, io::BufWriter, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Job {
    node: String,
    region: Option<u32>,
}
struct Output {
    row: usize,
    start: usize,
    end: usize,
    writer: hound::WavWriter<BufWriter<fs::File>>,
}
impl Output {
    fn submit(&mut self, at: usize, pcm: &[Frame]) -> Result<()> {
        if at >= self.end || at + pcm.len() <= self.start {
            return Ok(());
        }
        let first = self.start.saturating_sub(at);
        let last = (self.end - at).min(pcm.len());
        for &[l, r] in &pcm[first..last] {
            self.writer.write_sample(l)?;
            self.writer.write_sample(r)?;
        }
        Ok(())
    }
}

impl Mix {
    pub fn regions(&self, path: &Path, dir: &Path, plugins: &[&str]) -> Result<()> {
        let jobs = self
            .cues
            .iter()
            .filter(|c| c.end.is_some())
            .map(|c| Job {
                node: "master".into(),
                region: Some(c.id),
            })
            .collect();
        self.batch(path, dir, plugins, jobs, "regions.json")
    }
    pub fn stems(&self, path: &Path, dir: &Path, plugins: &[&str]) -> Result<()> {
        let jobs = std::iter::once("master")
            .chain(self.nodes.iter().map(|n| n.id.as_str()))
            .map(|id| Job {
                node: id.into(),
                region: None,
            })
            .collect();
        self.batch(path, dir, plugins, jobs, "stems.json")
    }
    pub fn matrix(&self, path: &Path, dir: &Path, jobs: &Path, plugins: &[&str]) -> Result<()> {
        let jobs = serde_json::from_slice(&project::read_file(jobs, 65536)?)?;
        self.batch(path, dir, plugins, jobs, "matrix.json")
    }
    fn batch(
        &self,
        path: &Path,
        dir: &Path,
        plugins: &[&str],
        jobs: Vec<Job>,
        manifest: &str,
    ) -> Result<()> {
        use rustix::fs::{CWD, RenameFlags, renameat_with};
        ensure!(!dir.try_exists()?, "choose a new output directory");
        let max_outputs = super::MAX_NODES + 1; // Include the master.
        ensure!(
            (1..=max_outputs).contains(&jobs.len()),
            "expected 1..{max_outputs} outputs"
        );
        self.check(path)?;
        let parent = dir
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let stage = tempfile::tempdir_in(parent)?;
        let mut outputs = Vec::new();
        let mut index = Vec::new();
        let mut seen = BTreeSet::new();
        for j in &jobs {
            let row = if j.node == "master" {
                0
            } else {
                1 + self
                    .nodes
                    .iter()
                    .position(|n| n.id == j.node)
                    .context("unknown track or bus")?
            };
            ensure!(seen.insert((j.region, row)), "duplicate output");
            let cue = j
                .region
                .map(|id| {
                    self.cues
                        .iter()
                        .find(|c| c.id == id && c.end.is_some())
                        .context("unknown region")
                })
                .transpose()?;
            let start = cue.map_or(0, |c| c.at);
            let end = cue.and_then(|c| c.end).unwrap_or(0);
            // Labels are metadata, never paths.
            let mut name = if row == 0 {
                "master".into()
            } else {
                format!("stem-{row:03}")
            };
            if let Some(id) = j.region {
                name = if row == 0 {
                    format!("region-{id:03}")
                } else {
                    format!("region-{id:03}-{name}")
                };
            }
            name.push_str(".wav");
            index.push(serde_json::json!({"node":j.node,"cue":cue,"file":name,"start":start}));
            let file = fs::File::create_new(stage.path().join(name))?;
            let writer = hound::WavWriter::new(
                BufWriter::new(file),
                hound::WavSpec {
                    channels: 2,
                    sample_rate: RATE,
                    bits_per_sample: 32,
                    sample_format: hound::SampleFormat::Float,
                },
            )?;
            outputs.push(Output {
                row,
                start,
                end,
                writer,
            });
        }
        let prepare = |outputs: &mut [Output], len: usize| -> Result<usize> {
            let mut total = 0u64;
            let mut end = 0;
            for out in outputs {
                if out.end == 0 {
                    out.end = len;
                }
                ensure!(
                    out.end <= len && out.end <= multitrack::LIMIT && out.end > out.start,
                    "outside mix or WAV length limit"
                );
                total += (out.end - out.start) as u64;
                end = end.max(out.end);
            }
            ensure!(
                total <= multitrack::LIMIT as u64 * 16,
                "output exceeds 48 cumulative hours"
            );
            Ok(end)
        };
        let mut buf = [[0.; 2]; BLOCK];
        if self.on_disk() {
            let (mut graph, owners) = Graph::compile(self, path, plugins, true)?;
            let result = (|| -> Result<()> {
                let end = prepare(&mut outputs, graph.frames)?;
                // Keep the same final DSP block size as a complete render.
                for at in (0..end).step_by(BLOCK) {
                    let n = BLOCK.min(graph.frames - at);
                    let mut master = [[0.; 2]; BLOCK];
                    graph
                        .run(at, &mut master[..n])
                        .map_err(anyhow::Error::msg)?;
                    for out in &mut outputs {
                        if out.row == 0 {
                            out.submit(at, &master[..n])?
                        } else if at < out.end && at + n > out.start {
                            graph.listen(out.row, &mut buf[..n]);
                            out.submit(at, &buf[..n])?;
                        }
                    }
                }
                Ok(())
            })();
            graph.finish(owners);
            result?;
        } else {
            let render = self.render(path, plugins)?;
            prepare(&mut outputs, render.master.len())?;
            for (job, out) in jobs.iter().zip(&mut outputs) {
                let pcm = if out.row == 0 {
                    &render.master
                } else {
                    &render.stems[&job.node]
                };
                out.submit(0, pcm)?;
                // Every file has the same timeline origin, even shorter stems.
                for at in (pcm.len().max(out.start)..out.end).step_by(BLOCK) {
                    out.submit(at, &buf)?;
                }
            }
        }
        for (out, info) in outputs.into_iter().zip(&mut index) {
            ensure!(
                out.writer.duration() as usize == out.end - out.start,
                "incomplete render"
            );
            info["frames"] = (out.end - out.start).into();
            out.writer.finalize()?;
        }
        fs::write(
            stage.path().join(manifest),
            serde_json::to_vec_pretty(&index)?,
        )?;
        renameat_with(CWD, stage.path(), CWD, dir, RenameFlags::NOREPLACE)?;
        Ok(())
    }
}
