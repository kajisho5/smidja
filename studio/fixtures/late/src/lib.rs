//! A known delay and a distinct, intentional echo to test compensation.
#![forbid(unsafe_code)]
use volund::prelude::*;
volund::params!();

const LATE: usize = 137;
#[derive(Default)]
struct Late {
    ring: [Buffer<f32>; 2],
    cursor: usize,
    period: usize,
}
impl Effect for Late {
    type Params = Params;
    fn prepare(&mut self, _: &Params, s: &Setup) {
        self.period = LATE + (s.rate / 4.).round() as usize;
        for line in &mut self.ring[..s.channels] {
            *line = s.buffer(self.period);
        }
        self.cursor = 0;
    }
    fn reset(&mut self) {
        for line in &mut self.ring {
            line.fill(0.);
        }
        self.cursor = 0;
    }
    fn latency(&self, _: &Params) -> usize {
        LATE
    }
    fn tail(&self, _: &Params) -> f64 {
        0.25
    }
    fn process(&mut self, _: &Params, b: &mut Block) {
        for i in 0..b.frames() {
            let direct = (self.cursor + self.period - LATE) % self.period;
            for ch in 0..b.channels() {
                let (x, y) = b.io(ch);
                let line = &mut self.ring[ch];
                y[i] = line[direct] + 0.25 * line[self.cursor];
                line[self.cursor] = x[i];
            }
            self.cursor = (self.cursor + 1) % self.period;
        }
    }
}
volund::plugin!(Late);
