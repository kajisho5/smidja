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
        })
    }
    pub fn validate(&self, keyed: bool) -> Result<()> {
        let knobs = controls(&self.product)?;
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
