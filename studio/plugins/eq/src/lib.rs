#![forbid(unsafe_code)]
use volund::{
    dsp::{Filter, Part},
    prelude::*,
};
volund::params!();

#[derive(Default)]
struct Equalizer([Filter; 3]);
impl Effect for Equalizer {
    type Params = Params;
    fn prepare(&mut self, _: &Params, s: &Setup) {
        for f in &mut self.0 {
            f.prepare(s);
        }
    }
    fn reset(&mut self) {
        for f in &mut self.0 {
            f.reset();
        }
    }
    fn control(&mut self, p: &Params, _: &Context) {
        self.0[0].low_shelf(120., 0.707, p.low.now());
        self.0[1].bell(p.frequency.now(), p.width.now(), p.mid.now());
        self.0[2].high_shelf(8000., 0.707, p.high.now());
    }
    fn process(&mut self, _: &Params, b: &mut Block) {
        for c in 0..b.channels() {
            let (input, output) = b.io(c);
            for (x, y) in input.iter().zip(output) {
                *y = self.0.iter_mut().fold(*x, |v, f| f.next(c, v));
            }
        }
    }
    fn tail(&self, _: &Params) -> f64 {
        0.5
    }
}
volund::plugin!(Equalizer);
