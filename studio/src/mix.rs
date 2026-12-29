//! Each track pins a sibling project revision. Routing lives outside the editable songs.
/// Tracks and buses share the same routing graph and display order.
pub const MAX_NODES: usize = 256;
pub mod arrange;
mod batch;
pub mod cues;
mod freeze;
pub mod graph;
pub mod grid;
pub mod items;
pub mod lanes;
pub mod multitrack;
mod relink;
mod routing;
use crate::{
    audio::{self, Frame},
    host,
    insert::{Chain, Insert},
    project::{self, Project},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mix {
    version: u8,
    #[serde(default, skip_serializing_if = "grid::Grid::unchanged")]
    pub grid: grid::Grid,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cues: Vec<cues::Cue>,
    pub nodes: Vec<Node>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    pub source: Source,
    pub level: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trim: crate::automation::Lane,
    pub output: Option<String>,
    pub sends: Vec<Send>,
    pub sidechain: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insert: Option<Insert>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bypass_original: bool,
    #[serde(default, skip_serializing_if = "arrange::Arrangement::unchanged")]
    pub arrangement: arrange::Arrangement,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<Insert>,
}
impl Node {
    fn source_audio(
        &self,
        dir: &Path,
        p: &Project,
        revision: usize,
        binaries: &BTreeMap<String, &Path>,
    ) -> Result<(Vec<Frame>, Option<host::Effect>)> {
        if self
            .insert
            .as_ref()
            .map_or(self.bypass_original, |i| i.bypassed)
        {
            return Ok((p.dry_input(dir, revision)?, None));
        }
        let plugin = binaries
            .get(
                self.insert
                    .as_ref()
                    .map_or(p.binary_digest(), |i| i.sha256.as_str()),
            )
            .with_context(|| format!("supply matching CLAP for {}", self.id))?;
        let (data, effect) = p.live_input(
            dir,
            plugin,
            revision,
            self.insert.as_ref(),
            self.sidechain.is_some(),
        )?;
        Ok((data, Some(effect)))
    }
    pub fn chain(&self) -> Chain {
        Chain {
            bypass_original: self.bypass_original,
            trim: self.trim.clone(),
            cells: std::iter::once(self.insert.clone())
                .chain(self.after.iter().cloned().map(Some))
                .collect(),
        }
    }
    pub fn set_chain(&mut self, c: &Chain) {
        self.bypass_original = c.bypass_original;
        self.trim.clone_from(&c.trim);
        self.insert = c.cells[0].clone();
        self.after = c.cells[1..]
            .iter()
            .map(|v| v.clone().expect("validated insert"))
            .collect();
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
pub enum Source {
    Track {
        project: u64,
        revision: usize,
        start: usize,
    },
    Audio {
        sha256: String,
        frames: usize,
    },
    Midi(crate::midi::Part),
    Bus,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Send {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pre: bool,
    pub to: String,
    pub level: f32,
}

fn folder(path: &Path, id: &str) -> Result<PathBuf> {
    ensure!(
        !id.is_empty()
            && id.len() <= 80
            && id != "master"
            && id
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')),
        "invalid track or bus name"
    );
    Ok(path.parent().context("missing parent")?.join(id))
}
fn track(dir: &Path) -> Result<Project> {
    ensure!(
        dir.symlink_metadata()?.is_dir(),
        "expected local project directory"
    );
    Project::read(dir)
}
fn level(value: f32) -> Result<()> {
    ensure!((0.0..=4.0).contains(&value), "invalid linear gain");
    Ok(())
}
type Inputs<'a> = BTreeMap<&'a str, Vec<(&'a str, f32, bool)>>;
pub struct Render {
    pub master: Vec<Frame>,
    pub stems: BTreeMap<String, Vec<Frame>>,
}

impl Mix {
    pub fn create(path: &Path, names: &[&str]) -> Result<()> {
        let mut mix = Self {
            version: 1,
            cues: vec![],
            grid: Default::default(),
            nodes: vec![],
        };
        for &name in names {
            let p = track(&folder(path, name)?)?;
            mix.nodes.push(Node {
                id: name.into(),
                source: Source::Track {
                    project: p.id(),
                    revision: p.head(),
                    start: 0,
                },
                level: 1.,
                output: Some("master".into()),
                sends: vec![],
                sidechain: None,
                insert: None,
                bypass_original: false,
                arrangement: Default::default(),
                trim: vec![],
                after: vec![],
            });
        }
        mix.plan(path)?;
        project::publish(path, false, |f| Ok(serde_json::to_writer_pretty(f, &mix)?))
    }
    pub fn read(path: &Path) -> Result<Self> {
        let mix: Self = serde_json::from_slice(&project::read_file(path, 4 * 1024 * 1024)?)?;
        mix.grid.validate()?;
        cues::validate(&mix.cues)?;
        Ok(mix)
    }
    pub fn levels(&self) -> Vec<f32> {
        self.nodes.iter().map(|n| n.level).collect()
    }
    pub fn save_levels(&self, source: &Path, dest: &Path, levels: &[f32]) -> Result<()> {
        ensure!(self.nodes.len() == levels.len(), "wrong level count");
        let mut copy = self.clone();
        for (node, &gain) in copy.nodes.iter_mut().zip(levels) {
            node.level = gain;
        }
        self.save_copy(source, dest, &copy)
    }
    // Detailed wheel automation can exceed the pretty-printed size budget
    // even when the same document fits comfortably as compact JSON.
    pub(crate) fn document(&self) -> Result<Vec<u8>> {
        const MAX_BYTES: usize = 4 * 1024 * 1024;
        let mut data = serde_json::to_vec_pretty(self)?;
        if data.len() > MAX_BYTES {
            data = serde_json::to_vec(self)?;
        }
        ensure!(data.len() <= MAX_BYTES, "mix exceeds file limit");
        Ok(data)
    }
    pub fn save_copy(&self, source: &Path, dest: &Path, copy: &Mix) -> Result<()> {
        fn parent(path: &Path) -> Result<PathBuf> {
            Ok(path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
                .canonicalize()?)
        }
        ensure!(
            parent(source)? == parent(dest)?,
            "keep mix beside the same projects"
        );
        ensure!(
            serde_json::to_vec(&Self::read(source)?)? == serde_json::to_vec(self)?,
            "source mix changed"
        );
        copy.plan(dest)?;
        let data = copy.document()?;
        project::publish(dest, false, |f| {
            use std::io::Write;
            Ok(f.write_all(&data)?)
        })
    }
    pub fn edit_chain(&self, source: &Path, dest: &Path, id: &str, args: &[&str]) -> Result<()> {
        let mut copy = self.clone();
        let n = copy
            .nodes
            .iter_mut()
            .find(|n| n.id == id)
            .context("unknown track")?;
        if let Source::Track {
            project, revision, ..
        } = n.source
        {
            let song = track(&folder(source, id)?)?;
            ensure!(
                song.id() == project && revision <= song.head(),
                "wrong track or revision"
            );
        }
        let mut chain = n.chain();
        chain.edit(args, n.sidechain.is_some(), matches!(n.source, Source::Bus))?;
        n.set_chain(&chain);
        self.save_copy(source, dest, &copy)
    }
    // A fixed summation order makes display reordering inaudible.
    pub fn check(&self, path: &Path) -> Result<()> {
        self.plan(path).map(|_| ())
    }
    fn plan(&self, path: &Path) -> Result<(Vec<&Node>, Inputs<'_>)> {
        ensure!(
            matches!(self.version, 1 | 2) && (1..=MAX_NODES).contains(&self.nodes.len()),
            "invalid mix version or size"
        );
        self.grid.validate()?;
        cues::validate(&self.cues)?;
        let mut pending = BTreeMap::new();
        let mut inputs = Inputs::from([("master", vec![])]);
        for n in &self.nodes {
            folder(path, &n.id)?;
            level(n.level)?;
            n.check_frozen()?;
            n.arrangement.check(matches!(n.source, Source::Bus))?;
            if self.on_disk() {
                ensure!(
                    !matches!(n.source, Source::Track { .. }),
                    "disk tracks must use imported media"
                );
            }
            let limit = if self.on_disk() {
                multitrack::LIMIT
            } else {
                audio::MAX_FRAMES
            };
            n.check_layers(self.grid, limit)?;
            if let Some(clips) = &n.arrangement.clips {
                let mut assets = BTreeSet::new();
                for c in clips {
                    let frames = match (&n.source, c.asset) {
                        (Source::Audio { .. }, Some(asset)) => {
                            ensure!(
                                (1..=limit).contains(&asset.frames),
                                "invalid clip asset length"
                            );
                            assets.insert(asset);
                            asset.frames
                        }
                        (Source::Audio { frames, .. }, None) => *frames,
                        _ => {
                            ensure!(
                                c.asset.is_none() && c.gain.is_none() && !c.mute && !c.reverse,
                                "clip controls require audio"
                            );
                            limit
                        }
                    };
                    ensure!(
                        c.end() <= limit && c.offset + c.frames <= frames,
                        "clip exceeds source or timeline"
                    );
                }
                ensure!(assets.len() <= 255, "too many sources in one track");
            }
            crate::automation::validate(&n.trim, 0., 4.)?;
            let lanes = n
                .insert
                .iter()
                .chain(&n.after)
                .flat_map(|i| i.automation.values());
            ensure!(
                std::iter::once(&n.trim).chain(lanes).all(|lane| lane
                    .last()
                    .is_none_or(|p| p.frame < limit + audio::MAX_TAIL)),
                "automation exceeds session length"
            );

            ensure!(pending.insert(n.id.as_str(), n).is_none(), "duplicate name");
            ensure!(
                !n.bypass_original || (n.insert.is_none() && !matches!(n.source, Source::Bus)),
                "unexpected Original bypass"
            );
            if n.insert.is_some() || !n.after.is_empty() {
                ensure!(
                    !matches!(n.source, Source::Bus) || n.insert.is_some(),
                    "bus has no original insert"
                );
                n.chain().validate(n.sidechain.is_some())?;
            }
            match n.source {
                Source::Bus => {
                    ensure!(n.sidechain.is_none(), "bus has no key input");
                    inputs.insert(&n.id, vec![]);
                }
                Source::Midi(ref p) => {
                    ensure!(n.arrangement.clips.is_none(), "MIDI uses notes");
                    ensure!(
                        p.validate(self.grid)? <= limit,
                        "MIDI exceeds session length"
                    );
                }
                Source::Audio { frames, .. } => {
                    ensure!((1..=limit).contains(&frames), "invalid audio length")
                }
                Source::Track { start, .. } => ensure!(start < audio::MAX_FRAMES, "invalid offset"),
            }
        }
        for &n in pending.values() {
            if let Some(key) = &n.sidechain {
                ensure!(pending.contains_key(key.as_str()), "missing key {key}");
            }
            let mut targets = BTreeSet::new();
            for (to, gain, pre) in n
                .output
                .iter()
                .map(|id| (id, 1., false))
                .chain(n.sends.iter().map(|s| (&s.to, s.level, s.pre)))
            {
                level(gain)?;
                ensure!(!pre || to != "master", "pre-fader sends require a bus");
                ensure!(targets.insert(to), "duplicate route");
                inputs
                    .get_mut(to.as_str())
                    .with_context(|| format!("unknown bus {to}"))?
                    .push((&n.id, gain, pre));
            }
        }
        for (id, v) in &inputs {
            ensure!(!v.is_empty(), "no input to {id}");
        }
        let mut order = vec![];
        while !pending.is_empty() {
            let (&id, &node) = pending
                .iter()
                .find(|&(&id, n)| {
                    n.sidechain
                        .as_ref()
                        .is_none_or(|key| !pending.contains_key(key.as_str()))
                        && inputs
                            .get(id)
                            .is_none_or(|v| v.iter().all(|(src, ..)| !pending.contains_key(src)))
                })
                .context("routing cycle")?;
            pending.remove(id);
            order.push(node);
        }
        Ok((order, inputs))
    }
    pub fn export(&self, path: &Path, out: &Path, plugins: &[&str]) -> Result<()> {
        if self.on_disk() {
            return self.disk_export(path, out, plugins);
        }
        let result = self.render(path, plugins)?;
        project::publish(out, false, |f| audio::encode(f, &result.master))?;
        println!(
            "{} stems, {} frames",
            result.stems.len(),
            result.master.len()
        );
        Ok(())
    }
    pub fn render(&self, path: &Path, plugins: &[&str]) -> Result<Render> {
        ensure!(!self.on_disk(), "use the streaming mixer for disk sessions");
        let (order, inputs) = self.plan(path)?;
        let _banks = crate::midi::soundfont::retain(self)?;
        let mut binaries = BTreeMap::new();
        for path in plugins.iter().map(Path::new) {
            binaries.insert(project::plugin_hash(path)?, path);
        }
        let mut prefader = BTreeMap::new();
        let mut stems = BTreeMap::<String, Vec<Frame>>::new();
        let mut budget = 4 * (audio::MAX_FRAMES + audio::MAX_TAIL);
        for n in order {
            let mut signal = match n.source {
                Source::Bus => {
                    let mut data = sum(&inputs[n.id.as_str()], &stems, &prefader)?;
                    for i in n.insert.iter().chain(&n.after).filter(|i| !i.bypassed) {
                        let path = binaries
                            .get(&i.sha256)
                            .with_context(|| format!("supply matching CLAP for {}", n.id))?;
                        i.at(path, 0)?.process(&mut data, host::BLOCK)?;
                    }
                    ensure!(
                        data.len() <= audio::MAX_FRAMES + audio::MAX_TAIL,
                        "bus too long"
                    );
                    data
                }
                Source::Track { .. } | Source::Audio { .. } | Source::Midi(_) => {
                    let (mut data, first, start) = n.material(path, &binaries, self.grid)?;
                    let side = n
                        .sidechain
                        .as_ref()
                        .map(|k| stems[k].get(start..).unwrap_or_default());
                    if let Some(mut effect) = first {
                        effect.process_keyed(&mut data, host::BLOCK, side)?;
                    }
                    for insert in n.after.iter().filter(|i| !i.bypassed) {
                        let bin = binaries
                            .get(&insert.sha256)
                            .with_context(|| format!("supply matching CLAP for {}", n.id))?;
                        insert.at(bin, start)?.process(&mut data, host::BLOCK)?;
                    }
                    ensure!(
                        start + data.len() <= audio::MAX_FRAMES + audio::MAX_TAIL,
                        "mix too long"
                    );
                    if start != 0 {
                        data.resize(start + data.len(), [0.; 2]);
                        data.rotate_right(start);
                    }
                    data
                }
            };
            budget = budget
                .checked_sub(signal.len())
                .context("mix exceeds buffer budget")?;
            if n.sends.iter().any(|s| s.pre) {
                budget = budget
                    .checked_sub(signal.len())
                    .context("pre-fader buffer budget exceeded")?;
                prefader.insert(
                    n.id.clone(),
                    if n.arrangement.mute {
                        vec![[0.; 2]; signal.len()]
                    } else {
                        signal.clone()
                    },
                );
            }
            for (frame, pair) in signal.iter_mut().enumerate() {
                let gain = n.level * crate::automation::gain(&n.trim, frame);
                for (v, b) in pair.iter_mut().zip(n.arrangement.balance()) {
                    *v *= gain * b;
                    ensure!(v.is_finite(), "gain overflow");
                }
            }
            stems.insert(n.id.clone(), signal);
        }
        let master = sum(&inputs["master"], &stems, &prefader)?;
        Ok(Render { master, stems })
    }
}

fn sum(
    inputs: &[(&str, f32, bool)],
    stems: &BTreeMap<String, Vec<Frame>>,
    prefader: &BTreeMap<String, Vec<Frame>>,
) -> Result<Vec<Frame>> {
    let frames = inputs
        .iter()
        .map(|(id, ..)| stems[*id].len())
        .max()
        .context("empty bus")?;
    let mut result = vec![[0f32; 2]; frames];
    for &(id, level, pre) in inputs {
        let stems = if pre { prefader } else { stems };
        for (out, input) in result.iter_mut().flatten().zip(stems[id].iter().flatten()) {
            *out += input * level;
            ensure!(out.is_finite(), "sum overflow");
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_bad_routes_before_loading_audio() {
        let path = Path::new("mix.json");
        let mut m = Mix {
            version: 1,
            cues: vec![],
            grid: Default::default(),
            nodes: vec![
                Node {
                    id: "voice".into(),
                    source: Source::Track {
                        project: 1,
                        revision: 0,
                        start: 0,
                    },
                    level: 1.,
                    output: Some("master".into()),
                    sends: vec![Send {
                        pre: false,
                        to: "aux".into(),
                        level: 1.,
                    }],
                    sidechain: None,
                    insert: None,
                    bypass_original: false,
                    arrangement: Default::default(),
                    trim: vec![],
                    after: vec![],
                },
                Node {
                    id: "aux".into(),
                    source: Source::Bus,
                    level: 1.,
                    output: Some("master".into()),
                    sends: vec![],
                    sidechain: None,
                    insert: None,
                    bypass_original: false,
                    arrangement: Default::default(),
                    trim: vec![],
                    after: vec![],
                },
            ],
        };
        assert!(m.plan(path).is_ok());
        m.nodes[0].sidechain = Some("aux".into());
        assert!(m.plan(path).is_err());
        m.nodes[0].sidechain = None;
        m.nodes[0].level = -1.;
        assert!(m.plan(path).is_err());
        m.nodes[0].level = 1.;
        m.nodes[0].id = "../bad".into();
        assert!(m.plan(path).is_err());
        m.nodes[0].id = "voice".into();
        m.nodes[0].output = Some("missing".into());
        assert!(m.plan(path).is_err());
    }
}

#[cfg(test)]
#[test]
fn saving_levels_detects_changed_source() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mix.json");
    let out = dir.path().join("alt.json");
    let original = r#"{"version":1,"nodes":[{"id":"tap","source":{"track":{"project":1,"revision":0,"start":0}},"level":1,"output":"master","sends":[],"sidechain":null}]}"#;
    std::fs::write(&file, original).unwrap();
    let mix = Mix::read(&file).unwrap();
    std::fs::write(&file, original.replace("tap", "other")).unwrap();
    assert!(mix.save_levels(&file, &out, &[0.5]).is_err());
    assert!(!out.exists());
}
