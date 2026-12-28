//! A mix can override one track's pinned insert without rewriting its song.
use crate::{
    host::{self, Effect},
    project,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Insert {
    pub product: String,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bypassed: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub automation: BTreeMap<String, crate::automation::Lane>,
    pub values: BTreeMap<String, f32>,
}

pub struct Control {
    pub key: &'static str,
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}
const fn knob(key: &'static str, unit: &'static str, min: f32, max: f32, default: f32) -> Control {
    Control {
        key,
        unit,
        min,
        max,
        default,
    }
}
const COMP: [Control; 6] = [
    knob("threshold", "dB", -60., 0., -18.),
    knob("ratio", "", 1., 20., 4.),
    knob("knee", "dB", 0., 24., 6.),
    knob("attack", "ms", 0.1, 200., 10.),
    knob("release", "ms", 5., 1000., 120.),
    knob("makeup", "dB", -12., 18., 0.),
];
const EQ: [Control; 5] = [
    knob("low", "dB", -18., 18., 0.),
    knob("mid", "dB", -18., 18., 0.),
    knob("high", "dB", -18., 18., 0.),
    knob("frequency", "Hz", 100., 12000., 1000.),
    knob("q", "", 0.25, 8., 1.),
];
const GAIN: [Control; 1] = [knob("gain", "dB", -60., 12., 0.)];
const BLADE: [Control; 4] = [
    knob("mix", "%", 0., 100., 100.),
    knob("output", "dB", -24., 24., 0.),
    knob("drive", "dB", 0., 24., 6.),
    knob("tone", "Hz", 500., 20000., 12000.),
];
pub fn controls(id: &str) -> Result<&'static [Control]> {
    match id {
        host::COMP => Ok(&COMP),
        host::EQ => Ok(&EQ),
        host::PRODUCT => Ok(&GAIN),
        host::BLADE => Ok(&BLADE),
        host::DUCK | host::LATE => Ok(&[]),
        _ => bail!("unsupported insert"),
    }
}
impl Insert {
    pub fn from_path(path: &Path) -> Result<Self> {
        let sha256 = project::plugin_hash(path)?;
        let product = Effect::open(path)?.1;
        let values = controls(product)?
            .iter()
            .map(|p| (p.key.into(), p.default))
            .collect();
        Ok(Self {
            product: product.into(),
            sha256,
            values,
            bypassed: false,
            automation: BTreeMap::new(),
        })
    }
    pub fn validate(&self, keyed: bool) -> Result<()> {
        let knobs = controls(&self.product)?;
        for (key, points) in &self.automation {
            let control = knobs
                .iter()
                .find(|k| k.key == key)
                .context("unknown automated control")?;
            ensure!(!points.is_empty(), "empty control lane");
            crate::automation::validate(points, control.min, control.max)?;
        }
        ensure!(
            !keyed || host::accepts_key(&self.product),
            "replacement needs a sidechain input"
        );
        ensure!(
            self.sha256.len() == 64 && self.sha256.bytes().all(|b| b.is_ascii_hexdigit()),
            "bad insert digest"
        );
        ensure!(self.values.len() == knobs.len(), "unexpected control count");
        for k in knobs {
            let value = self.values.get(k.key).context("missing control")?;
            ensure!((k.min..=k.max).contains(value), "{} out of range", k.key);
        }
        Ok(())
    }
    pub fn at(&self, path: &Path, start: usize) -> Result<Effect> {
        let mut effect = self.open(path, false)?;
        effect.automate(self, start)?;
        Ok(effect)
    }
    pub fn open(&self, path: &Path, keyed: bool) -> Result<Effect> {
        self.validate(keyed)?;
        ensure!(
            project::plugin_hash(path)? == self.sha256,
            "different insert binary"
        );
        let mut e = Effect::open(path)?;
        ensure!(e.1 == self.product, "different insert product");
        for (i, k) in controls(&self.product)?.iter().enumerate() {
            let text = format!("{} {}", self.values[k.key], k.unit);
            e.set(i as u32 + 2, text.trim_end())
                .with_context(|| format!("setting {}", k.key))?;
        }
        Ok(e)
    }
}

// The first cell can use the pinned song state. Later cells always contain
// explicit inserts, so old mixes still have exactly one processing stage.
pub const MAX_SLOTS: usize = 8;
#[derive(Clone, PartialEq)]
pub struct Chain {
    pub cells: Vec<Option<Insert>>,
    pub bypass_original: bool,
    pub trim: crate::automation::Lane,
}
impl Chain {
    #[cfg(feature = "desktop")]
    pub fn bypassed(&self, i: usize) -> bool {
        self.cells[i]
            .as_ref()
            .map_or(self.bypass_original, |v| v.bypassed)
    }
    pub fn bypass(&mut self, i: usize, enabled: bool, bus: bool) -> Result<()> {
        if let Some(insert) = &mut self.cells[i] {
            insert.bypassed = enabled;
        } else {
            ensure!(!bus, "empty bus slot");
            self.bypass_original = enabled;
        }
        Ok(())
    }
    pub fn validate(&self, keyed: bool) -> Result<()> {
        ensure!(
            (1..=MAX_SLOTS).contains(&self.cells.len()),
            "expected 1 to 8 inserts"
        );
        for (slot, item) in self.cells.iter().enumerate() {
            if let Some(i) = item {
                i.validate(slot == 0 && keyed)?;
                ensure!(
                    !keyed || i.product != host::LATE,
                    "delayed chain with external key"
                );
            } else {
                ensure!(slot == 0, "Original stays first");
            }
        }
        Ok(())
    }
    pub fn remove(&mut self, i: usize) {
        if i == 0 {
            self.bypass_original = false;
        }
        if self.cells.len() == 1 {
            self.cells[0] = None;
        } else {
            self.cells.remove(i);
        }
    }
    pub fn move_to(&mut self, src: usize, to: usize) {
        let item = self.cells.remove(src);
        self.cells.insert(to, item);
    }
    pub fn edit(&mut self, args: &[&str], keyed: bool, bus: bool) -> Result<()> {
        let index = |s: &str| -> Result<usize> {
            let n = s.parse::<usize>()?;
            ensure!((1..=self.cells.len()).contains(&n), "invalid slot");
            Ok(n - 1)
        };
        match args {
            ["auto", target, op @ ..] => self.edit_lane(target, op)?,
            ["bypass", slot, mode @ ("on" | "off")] => {
                self.bypass(index(slot)?, *mode == "on", bus)?
            }
            ["clear"] => {
                self.cells = vec![None];
                self.bypass_original = false;
            }
            ["remove", s] => self.remove(index(s)?),
            ["move", s, d] => self.move_to(index(s)?, index(d)?),
            ["set", "1", "original"] if bus => self.cells = vec![None],
            ["set", "1", "original"] => {
                self.cells[0] = None;
                self.bypass_original = false;
            }
            ["add", ..] | ["set", ..] => {
                let (slot, path, params) = match args {
                    ["add", path, params @ ..] => (
                        if bus && self.cells[0].is_none() {
                            0
                        } else {
                            self.cells.len()
                        },
                        *path,
                        params,
                    ),
                    ["set", s, path, params @ ..] => (index(s)?, *path, params),
                    _ => bail!("expected a plugin path"),
                };
                ensure!(slot < MAX_SLOTS, "chain full");
                let path = Path::new(path);
                let mut new = Insert::from_path(path)?;
                if let Some(Some(old)) = self.cells.get(slot)
                    && old.sha256 == new.sha256
                {
                    new = old.clone();
                }
                let (pairs, rest) = params.as_chunks::<2>();
                ensure!(rest.is_empty(), "expected control and value pairs");
                for [k, v] in pairs {
                    *new.values.get_mut(*k).context("unknown parameter")? = v.parse()?;
                }
                new.open(path, keyed && slot == 0)?;
                if slot == self.cells.len() {
                    self.cells.push(Some(new));
                } else {
                    self.cells[slot] = Some(new);
                }
            }
            _ => bail!("expected add, set, move, bypass, remove or clear"),
        }
        if self.cells[0].is_some() {
            self.bypass_original = false;
        }
        crate::automation::validate(&self.trim, 0., 4.)?;
        self.validate(keyed)
    }
}
