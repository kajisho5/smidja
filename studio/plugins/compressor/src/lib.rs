#![forbid(unsafe_code)]
use volund::{
    dsp::{Compressor, Part},
    prelude::*,
};
volund::params!();

#[derive(Default)]
struct Dynamics(Compressor);
impl Effect for Dynamics {
    type Params = Params;
    fn prepare(&mut self, _: &Params, setup: &Setup) {
        self.0.prepare(setup);
    }
    fn reset(&mut self) {
        self.0.reset();
    }
    fn control(&mut self, p: &Params, _: &Context) {
        self.0.set(p.threshold.now(), p.ratio.now(), p.knee.now());
        self.0.speed(p.attack.now(), p.release.now());
    }
    fn process(&mut self, p: &Params, b: &mut Block) {
        for i in 0..b.frames() {
            let input = b.both(i);
            let [l, r] = b.side_both(i).unwrap_or(input);
            let gain = self.0.next(l.abs().max(r.abs())) * p.makeup.gain(i);
            b.put(i, input.map(|v| v * gain));
        }
    }
    fn tail(&self, _: &Params) -> f64 {
        0.
    }
}
volund::plugin!(Dynamics);
