//! モックで流す曲。トラックの名前・音・波形・音符を、式だけで作る

use std::f32::consts::TAU;

pub const TRACKS: [&str; 7] = ["Kick", "Snare", "Hats", "Bass", "Keys", "Voice", "Room"];
/// 全部を足した音の番号
pub const ALL: usize = TRACKS.len();
/// ドラムをまとめたもの、響きだけ、無音
pub const DRUMS: usize = ALL + 1;
pub const SPACE: usize = ALL + 2;
pub const SILENCE: usize = ALL + 3;
pub const VOICE: usize = 5;
pub const KEYS: usize = 4;

/// 1 小節ごとの和音の根音（D マイナー）。MIDI の番号
const ROOTS: [i32; 8] = [38, 38, 34, 34, 41, 41, 36, 36];

fn noise(x: f32) -> f32 {
    ((x * 12.9898).sin() * 43_758.547).rem_euclid(1.0) * 2.0 - 1.0
}
fn hertz(note: i32) -> f32 {
    440.0 * 2.0_f32.powf((note - 69) as f32 / 12.0)
}
fn hit(beats: f32, every: f32, late: f32, fall: f32) -> f32 {
    let since = (beats - late).rem_euclid(every);
    (-since * fall).exp()
}

/// 120 BPM の曲の、`seconds` 秒目の音
pub fn sample(voice: usize, seconds: f32) -> f32 {
    let beats = seconds * 2.0;
    let root = ROOTS[(beats / 4.0) as usize % ROOTS.len()];
    let tone = |hz: f32| (TAU * (hz * seconds).fract()).sin();
    let saw = |hz: f32| (1..12).map(|n| tone(hz * n as f32) / n as f32).sum::<f32>();
    match voice {
        0 => 0.75 * hit(beats, 1.0, 0.0, 6.0) * (TAU * (46.0 * beats.fract() * 0.5 + 6.0 * (1.0 - (-beats.fract() * 18.0).exp()))).sin(),
        1 => 0.42 * hit(beats, 2.0, 1.0, 7.0) * (0.7 * noise(seconds * 48_000.0) + 0.5 * tone(188.0)),
        2 => 0.16 * hit(beats, 0.5, 0.0, 16.0) * noise(seconds * 48_000.0 + 0.5),
        3 => 0.26 * hit(beats, 0.75, 0.0, 1.6) * saw(hertz(root)),
        4 => 0.10 * hit(beats, 4.0, 0.0, 0.35) * [12, 15, 19, 22].iter().map(|n| saw(hertz(root + n))).sum::<f32>(),
        5 => 0.20 * (0.55 + 0.45 * (beats * 1.3).sin()) * (1..18).map(|n| tone(hertz(root + 31) * n as f32) * (-((n as f32 - 4.0) / 3.0).powi(2)).exp()).sum::<f32>(),
        6 => 0.30 * (sample(0, (seconds - 0.03).max(0.0)) + sample(1, (seconds - 0.03).max(0.0))),
        DRUMS => 0.7 * (0..3).map(|v| sample(v, seconds)).sum::<f32>(),
        SPACE => 0.5 * sample(KEYS, (seconds - 0.05).max(0.0)),
        SILENCE => 0.0,
        _ => 0.42 * (0..6).map(|v| sample(v, seconds)).sum::<f32>(),
    }
}

/// 波形の高さ（0〜1）。`bar` は小節
pub fn height(voice: usize, bar: f32) -> f32 {
    let beats = bar * 4.0;
    let rough = 0.72 + 0.28 * noise((bar * 977.0).floor()).abs();
    match voice {
        0 => hit(beats, 1.0, 0.0, 5.0).max(0.5 * hit(beats, 4.0, 3.5, 6.0)) * rough,
        1 => hit(beats, 2.0, 1.0, 4.6).max(0.35 * hit(beats, 8.0, 7.75, 7.0)) * rough,
        6 => (0.6 * hit(beats, 1.0, 0.05, 2.0)).max(0.75 * hit(beats, 2.0, 1.05, 2.1)) * rough,
        _ => {
            // 歌：息つぎのある言葉の並び
            let phrase = (bar.rem_euclid(2.0) * 0.5 * TAU * 0.5).sin().max(0.0).powf(0.6);
            let word = (0.5 + 0.5 * (beats * 2.9 + (bar * 1.7).sin() * 2.0).sin()).powf(0.7);
            (0.08 + phrase * word * (0.6 + 0.4 * (bar * 3.1).sin().abs())) * rough
        }
    }
}

/// 音符 1 つ。`from` と `long` は 16 分音符、`power` は強さ
#[derive(Clone, Copy)]
pub struct Note {
    pub pitch: i32,
    pub from: f32,
    pub long: f32,
    pub power: f32,
}

/// `voice` の `bars` 小節分の音符
pub fn notes(voice: usize, bars: usize) -> Vec<Note> {
    let mut all = Vec::new();
    for bar in 0..bars {
        let (root, start) = (ROOTS[bar % ROOTS.len()], bar as f32 * 16.0);
        let mut add = |pitch: i32, from: f32, long: f32, power: f32| all.push(Note { pitch, from: start + from, long, power });
        match voice {
            2 => (0..8).for_each(|i| add(if i % 4 == 3 { 46 } else { 42 }, i as f32 * 2.0, 0.8, if i % 2 == 0 { 0.9 } else { 0.5 })),
            3 => [(0, 0.0, 2.6), (0, 3.0, 2.6), (12, 6.0, 1.6), (0, 8.0, 2.6), (7, 11.0, 2.6), (12, 14.0, 1.6)].iter().for_each(|&(up, from, long)| add(root + up, from, long, 0.8)),
            _ => {
                let third = if matches!(root, 38) { 3 } else { 4 };
                let long = if bar % 2 == 0 { 11.0 } else { 7.0 };
                [12, 12 + third, 19].iter().enumerate().for_each(|(i, up)| add(root + up, i as f32 * 0.25, long, 0.62 + 0.08 * i as f32));
                let tune: &[(i32, f32, f32)] = match bar % 4 {
                    0 => &[(24, 0.0, 3.0), (31, 4.0, 2.0), (29, 6.0, 1.5), (27, 8.0, 5.5), (24, 14.0, 2.0)],
                    1 => &[(22, 0.0, 5.0), (24, 6.0, 2.0), (27, 8.0, 3.0), (31, 12.0, 3.5)],
                    2 => &[(28, 0.0, 3.5), (31, 4.0, 3.5), (33, 8.0, 2.0), (31, 10.0, 1.5), (28, 12.0, 4.0)],
                    _ => &[(24, 0.0, 6.0), (26, 8.0, 2.0), (28, 10.0, 2.0), (31, 12.0, 4.0)],
                };
                tune.iter().for_each(|&(up, from, long)| add(root + up, from, long - 0.2, 0.55 + 0.4 * (1.0 - (from / 16.0))));
            }
        }
    }
    all
}
