#[derive(Clone, Copy)]
struct Osc {
    voice: Voice,
    key: u8,
    gain: f32,
    age: usize,
    phase: u64,
    step: u64,
}
impl Osc {
    fn new(voice: Voice, key: u8, velocity: u8) -> Self {
        Self {
            voice,
            key,
            gain: 0.21 * velocity as f32 / 127.,
            age: 0,
            phase: 0,
            step: Self::base(key),
        }
    }
    // 48-bit phase accumulator, independent of callback size.
    fn base(key: u8) -> u64 {
        const STEPS: [u64; 12] = [
            47943391862,
            50794254296,
            53814637832,
            57014622720,
            60404888610,
            63996750201,
            67802194997,
            71833923316,
            76105390677,
            80630852704,
            85425412706,
            90505072083,
        ];
        STEPS[(key % 12) as usize] << (key / 12)
    }
    fn bend(&mut self, bend: i16) {
        // One wheel unit is 1/4096 of a semitone. Fixed Q32 ratios for
        // 2^(2^i / 49152), so no libm differences at export time.
        const RATIOS: [u64; 14] = [
            4295027865, 4295088434, 4295209575, 4295451868, 4295936495, 4296905913, 4298845406,
            4302727017, 4310500758, 4326090400, 4357439034, 4420819444, 4550359342, 4820937788,
        ];
        let mut step = Self::base(self.key) as u128;
        for (i, r) in RATIOS.iter().enumerate() {
            if bend.unsigned_abs() & (1 << i) != 0 {
                let r = *r as u128;
                step = if bend > 0 {
                    (step * r + (1 << 31)) >> 32
                } else {
                    ((step << 32) + r / 2) / r
                };
            }
        }
        self.step = step as u64;
    }
    fn advance(&mut self, count: usize) {
        self.phase = self
            .phase
            .wrapping_add(self.step.wrapping_mul(count as u64));
        self.age += count;
    }
    fn render(&mut self, out: &mut [Frame], remaining: usize) {
        for (i, pair) in out.iter_mut().enumerate() {
            let sample = self.next(remaining - i);
            pair[0] += sample;
            pair[1] += sample;
        }
    }
    fn next(&mut self, remaining: usize) -> f32 {
        let Self {
            voice,
            key,
            gain,
            age: i,
            phase,
            step,
        } = *self;
        let (attack, release, decay) = match voice {
            Voice::Keys => (170, 3000, 18500.),
            Voice::Bass => (85, 1900, 46000.),
            Voice::Pad => (4800, 7200, 135000.),
        };

        // A smooth periodic cubic, with harmonics below Nyquist.
        let wave = |phase: u64| {
            let x = ((phase >> 25) & 0x7fffff) as f32 * (1. / 4194304.) - 1.;
            x * (x * x - 1.) * 2.59
        };

        let env =
            (i as f32 / attack as f32).min(1.) * ((remaining - 1) as f32 / release as f32).min(1.);
        let level = gain * env / (1. + i as f32 / decay);
        let fundamental = wave(phase);
        let extra = if key > 107 {
            0.
        } else {
            match voice {
                Voice::Keys => 0.32 * wave(phase.wrapping_mul(3)) / (1. + i as f32 / 4600.),
                Voice::Bass => 0.45 * wave(phase.wrapping_mul(2)),
                Voice::Pad => 0.36 * wave(phase.wrapping_add(phase / 350)),
            }
        };
        let sample = (fundamental + extra) * level;
        self.phase = phase.wrapping_add(step);
        self.age += 1;
        sample
    }
}
