//! Standalone wasm32 renderer for one 4/4 score-review bar at 48 kHz.
use std::cell::RefCell;

#[allow(dead_code)]
mod synth {
    type Frame = [f32; 2];
    #[derive(Clone, Copy)]
    enum Voice {
        Keys,
        Bass,
        Pad,
    }
    include!("../midi/osc.rs");

    pub fn add(out: &mut [f32], key: u8, velocity: u8) {
        let mut osc = Osc::new(Voice::Keys, key, velocity);
        let len = out.len();
        for (i, sample) in out.iter_mut().enumerate() {
            *sample += osc.next(len - i);
        }
    }
}
const BAR: u32 = 3840;
struct Player {
    bpm: u32,
    origin: u32,
    pcm: Vec<f32>,
}
impl Player {
    // Same absolute tick rounding as Grid::frame for constant tempo.
    fn frame(&self, offset: u32) -> usize {
        ((u64::from(self.origin + offset) * 3_000_000_000 / u64::from(self.bpm) + 500_000)
            / 1_000_000) as usize
    }
}
thread_local! {
    static PLAYER: RefCell<Player> = const { RefCell::new(Player {
        bpm: 120, origin: 0, pcm: Vec::new()
    }) };
}

#[unsafe(no_mangle)]
pub extern "C" fn begin(bpm: u32, index: u32) -> usize {
    PLAYER.with_borrow_mut(|p| {
        p.pcm.clear();
        if !(20..=400).contains(&bpm) || index >= 64 {
            return 0;
        }
        p.origin = index * BAR;
        p.bpm = bpm;
        let len = p.frame(BAR) - p.frame(0);
        p.pcm.resize(len, 0.);
        len
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn add_note(at: u32, len: u32, key: u32, velocity: u32) {
    if key > 127 || velocity > 127 || at >= BAR || len > BAR - at {
        return;
    }
    PLAYER.with_borrow_mut(|p| {
        let start = p.frame(at) - p.frame(0);
        let end = p.frame(at + len) - p.frame(0);
        if let Some(out) = p.pcm.get_mut(start..end) {
            synth::add(out, key as u8, velocity as u8);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn samples() -> *const f32 {
    PLAYER.with_borrow(|p| p.pcm.as_ptr())
}
