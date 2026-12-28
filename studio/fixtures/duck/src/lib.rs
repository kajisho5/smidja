//! Deterministic test processor. The key never feeds the main output.
#![forbid(unsafe_code)]
use volund::prelude::*;
volund::params!();

#[derive(Default)]
struct Duck;

impl Effect for Duck {
    type Params = Params;
    fn process(&mut self, _: &Params, b: &mut Block) {
        for i in 0..b.frames() {
            let peak = (0..2)
                .filter_map(|c| b.side(c))
                .map(|s| s[i].abs())
                .fold(0f32, f32::max);
            let gain = 1.0 / (1.0 + 4.0 * peak);
            for c in 0..b.channels() {
                let (x, y) = b.io(c);
                y[i] = x[i] * gain;
            }
        }
    }
    fn tail(&self, _: &Params) -> f64 {
        0.0
    }
}
volund::plugin!(Duck);
