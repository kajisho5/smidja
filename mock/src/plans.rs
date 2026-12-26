//! 構成の違う 3 つの案

use crate::board::Board;
use crate::draft::{self, Clip, Kind, Roll, Time};
use crate::parts::{self, Sign};
use crate::song::{self, KEYS, TRACKS, VOICE};
use volund::view::gait;
use volund::view::gauge;
use volund::view::piece::Key;
use volund::view::sheet::{INK, MARKS, NAME, SOFT, Side, TITLE, UNIT};
use volund::view::{Area, Point, at};

const NOW: f32 = 17.5;
const TOP: f32 = 96.0;
const W: f32 = 1920.0;
const H: f32 = 1080.0;

const SECTIONS: &[(&str, f32, f32)] = &[("Intro", 1.0, 9.0), ("Verse", 9.0, 17.0), ("Chorus", 17.0, 33.0), ("Bridge", 33.0, 37.0), ("Chorus", 37.0, 49.0)];

fn clips() -> Vec<Clip> {
    let clip = |track, kind, name, from, end| Clip { track, kind, name, from, end, chosen: false, muted: false, fades: [0.0; 2], turns: 0 };
    use Kind::{Notes, Sound};
    vec![
        clip(0, Sound, "Kick 01", 5.0, 17.0),
        clip(0, Sound, "Kick 02", 17.0, 33.0),
        clip(0, Sound, "Kick 03", 37.0, 49.0),
        clip(1, Sound, "Snare 01", 9.0, 16.0),
        clip(1, Sound, "Snare 02", 17.0, 33.0),
        clip(1, Sound, "Snare 03", 37.0, 49.0),
        clip(2, Notes, "Hats A", 11.0, 17.0),
        clip(2, Notes, "Hats B", 17.0, 33.0),
        clip(2, Notes, "Hats B", 37.0, 47.0),
        clip(3, Notes, "Bass verse", 9.0, 17.0),
        clip(3, Notes, "Bass chorus", 17.0, 33.0),
        clip(3, Notes, "Bass chorus", 37.0, 49.0),
        clip(4, Notes, "Keys intro", 1.0, 9.0),
        clip(4, Notes, "Keys verse", 9.0, 17.0),
        clip(4, Notes, "Keys chorus", 17.0, 25.0),
        clip(4, Notes, "Keys chorus", 25.0, 36.0),
        clip(5, Sound, "Voice take 2", 10.0, 16.5),
        Clip { chosen: true, ..clip(5, Sound, "Voice take 4", 17.0, 24.0) },
        clip(5, Sound, "Voice take 3", 25.0, 32.0),
        clip(5, Sound, "Voice take 5", 37.0, 47.0),
        Clip { muted: true, ..clip(6, Sound, "Room 01", 9.0, 17.0) },
        Clip { muted: true, ..clip(6, Sound, "Room 02", 17.0, 33.0) },
        Clip { muted: true, ..clip(6, Sound, "Room 03", 37.0, 49.0) },
    ]
}

/// どの案にも共通の、上の帯
fn top(b: &mut Board, page: usize) {
    b.draft("", Area::of(0.0, 0.0, W, TOP), |to| draft::wall(to, at(0.0, TOP - 0.5), at(W, TOP - 0.5)));
    b.cropped("Menu", 12.0, 28.0, Area::of(56.0, 22.0, 48.0, 40.0));
    b.draft("J1", Area::of(62.0, 24.0, 148.0, 50.0), draft::project);
    b.draft("P1 P2", Area::of(232.0, 24.0, 280.0, 48.0), |to| {
        for (i, (sign, on)) in [(Sign::Start, false), (Sign::Stop, false), (Sign::Play, true), (Sign::Record, false), (Sign::Cycle, true)].into_iter().enumerate() {
            parts::key(to, Area::of(236.0 + 55.0 * i as f32, 26.0, 50.0, 44.0), sign, on);
        }
    });
    b.draft("P3", Area::of(526.0, 16.0, 142.0, 62.0), |to| draft::clock(to, 534.0));
    b.cropped("Counter", 678.0, 4.0, Area::of(12.0, 0.0, 136.0, 84.0));
    b.draft("P4", Area::of(828.0, 24.0, 68.0, 50.0), |to| draft::meter_and_key(to, 838.0));
    b.draft("P5", Area::of(906.0, 24.0, 44.0, 50.0), |to| parts::key(to, Area::of(906.0, 26.0, 44.0, 44.0), Sign::Click, true));
    b.cropped("Undo", 970.0, 14.0, Area::of(24.0, 78.0, 112.0, 40.0));
    b.tabs(gait::GATHER, &["Arrange", "Mix", "Shape"], 1150.0, 30.0, 270.0, page);
    b.part("Ladder", 1488.0, 6.0);
    b.draft("P6", Area::of(1708.0, 14.0, 196.0, 68.0), |to| draft::load(to, 1732.0));
}

/// 案 A：時間が主役。クリップを並べる面が、画面のまんなか
pub fn timeline() -> Board {
    let mut board = Board::default();
    let b = &mut board;
    top(b, 0);

    const LEFT: f32 = 344.0;
    const RIGHT: f32 = 1576.0;
    const LANE: f32 = 84.0;
    const FIRST: f32 = 140.0;
    const DOCK: f32 = FIRST + LANE * 8.0;
    let time = Time { area: Area { x0: LEFT, y0: FIRST, x1: RIGHT, y1: DOCK }, from: 9.0, bars: 16.0 };
    let row = |track: usize| FIRST + LANE * (track + usize::from(track > VOICE)) as f32;

    // 物差し
    b.draft("T1 T3 T4", Area { x0: LEFT, y0: TOP, x1: RIGHT, y1: FIRST }, move |to| {
        let ruler = Time { area: Area { y0: TOP, y1: FIRST, ..time.area }, ..time };
        ruler.ruler(to);
        ruler.sections(to, SECTIONS, TOP + 14.0);
        ruler.cycle(to, 17.0, 21.0);
    });
    b.draft("T6 T7", Area { x0: 0.0, y0: TOP, x1: LEFT, y1: FIRST }, |to| {
        draft::choice(to, "Snap", "1/16", 18.0, TOP + 26.0, 128.0);
        draft::choice(to, "Tool", "Select", 186.0, TOP + 26.0, 138.0);
    });

    // クリップ
    b.draft("T8 T9", time.area, move |to| {
        time.grid(to);
        for clip in clips() {
            draft::clip(to, &time, &clip, row(clip.track) + 3.0, row(clip.track) + LANE - 3.0);
        }
        for track in 0..=8 {
            let y = FIRST + LANE * track as f32;
            draft::wall(to, at(0.0, y), at(RIGHT, y));
        }
    });
    let lane = row(VOICE) + LANE;
    b.draft("T12", Area { x0: LEFT, y0: lane, x1: RIGHT, y1: lane + LANE }, move |to| {
        let points = [(8.0, 0.35), (10.0, 0.35), (12.0, 0.62), (14.5, 0.5), (16.6, 0.5), (17.0, 0.82), (19.0, 0.74), (21.0, 0.9), (23.5, 0.86), (24.4, 0.3), (26.0, 0.3)];
        draft::moves(to, &points.map(|(bar, v)| at(time.x(bar), lane + LANE - 10.0 - (LANE - 20.0) * v)));
    });
    b.draft("T2", Area { x0: time.x(NOW) - 8.0, x1: time.x(NOW) + 8.0, ..time.area }, move |to| time.head(to, NOW));

    // トラックの見出し
    let levels = [(0.74, "−1.5 dB"), (0.66, "−3.2 dB"), (0.4, "−12.0 dB"), (0.7, "−2.8 dB"), (0.55, "−7.8 dB"), (0.82, "−2.3 dB"), (0.36, "−16.8 dB")];
    b.draft("K1", Area { x0: 0.0, y0: FIRST, x1: LEFT, y1: DOCK }, move |to| {
        for (track, (level, db)) in levels.into_iter().enumerate() {
            let sound = [[0.8, 0.72], [0.5, 0.46], [0.6, 0.66], [0.75, 0.75], [0.7, 0.62], [0.86, 0.8], [0.0, 0.0]][track];
            draft::header(to, track, row(track), (level, sound), db, track == VOICE);
        }
        to.text("Volume", at(40.0, lane + 30.0), NAME, INK, Side::Left);
        to.text("−2.3 dB", at(172.0, lane + 30.0), MARKS, SOFT, Side::Right);
        to.text("Read", at(40.0, lane + 54.0), UNIT, SOFT, Side::Left);
        to.path([at(18.0, lane - 14.0), at(18.0, lane + 26.0), at(32.0, lane + 26.0)], 1.2, SOFT);
        draft::wall(to, at(LEFT - 0.5, FIRST), at(LEFT - 0.5, DOCK));
    });
    for track in 0..TRACKS.len() {
        b.cropped("Mute, solo, arm", 194.0, row(track) + 18.0, Area::of(14.0, 20.0, 132.0, 44.0));
        match track {
            VOICE => b.key(Key::Char('r'), 1),
            6 => b.key(Key::Char('m'), 1),
            _ => b,
        };
    }

    // 右：素材
    b.draft("", Area { x0: RIGHT, y0: TOP, x1: W, y1: DOCK }, |to| draft::wall(to, at(RIGHT + 0.5, TOP), at(RIGHT + 0.5, DOCK)));
    b.part("Search", RIGHT, TOP + 8.0);
    b.part("Filters", RIGHT, TOP + 174.0);
    b.part("Folders", RIGHT, TOP + 288.0);
    b.part("Trim", RIGHT, TOP + 510.0);
    b.draft("J7", Area::of(RIGHT + 6.0, TOP + 652.0, 332.0, 56.0), |to| {
        to.text("Snare top 04", at(RIGHT + 16.0, TOP + 674.0), NAME, INK, Side::Left);
        to.text("48 kHz  24 bit  Stereo", at(RIGHT + 16.0, TOP + 694.0), MARKS, SOFT, Side::Left);
        to.text("Follow tempo", at(RIGHT + 296.0, TOP + 674.0), UNIT, SOFT, Side::Right);
    });
    b.switch(RIGHT + 304.0, TOP + 670.0, true);

    // 下：選んだトラックの装置
    let y = DOCK + 40.0;
    b.draft("D1", Area { x0: 0.0, y0: DOCK, x1: W, y1: H }, move |to| {
        to.text("6", at(18.0, DOCK + 28.0), UNIT, SOFT, Side::Left);
        to.text("Voice", at(40.0, DOCK + 28.0), TITLE, INK, Side::Left);
        for (name, x) in [("EQ", 360.0), ("Compressor", 712.0), ("Tape", 1040.0), ("Channel", 1572.0)] {
            draft::device(to, name, x, DOCK + 28.0);
            draft::wall(to, at(x - 16.5, DOCK + 12.0), at(x - 16.5, H - 12.0));
        }
        to.text("Spectrum", at(1212.0, DOCK + 28.0), NAME, INK, Side::Left);
    });
    [664.0, 992.0, 1160.0].into_iter().for_each(|x| {
        b.switch(x, DOCK + 24.0, true);
    });
    b.part("Presets", 0.0, y);
    b.part("Signal chain", 0.0, y + 86.0);
    b.part("Equaliser", 344.0, y + 8.0);
    b.part("Compressor", 696.0, y);
    b.part("Reduction", 856.0, y).hears(VOICE);
    b.part("Ring", 1024.0, y + 14.0).key(Key::Left, 14);
    b.gauge(&gauge::SPECTRUM, 1196.0, y + 14.0, 356.0).hears(VOICE);
    b.part("Fader", 1568.0, y).key(Key::Down, 8);
    b.part("Peak", 1736.0, y).hears(VOICE);
    board
}

/// 案 B：音量が主役。160 画素の柱が 12 本並ぶ卓
pub fn console() -> Board {
    let mut board = Board::default();
    let b = &mut board;
    top(b, 1);

    const COLUMN: f32 = 160.0;
    const SONG: f32 = 248.0;
    let time = Time { area: Area { x0: 72.0, y0: 124.0, x1: W - 16.0, y1: SONG - 8.0 }, from: 1.0, bars: 48.0 };
    b.draft("T13", Area { x0: 0.0, y0: TOP, x1: W, y1: SONG }, move |to| {
        time.sections(to, SECTIONS, TOP + 18.0);
        draft::whole(to, &time, &clips(), VOICE);
        time.head(to, NOW);
        draft::wall(to, at(0.0, SONG - 0.5), at(W, SONG - 0.5));
    });

    struct Strip {
        name: &'static str,
        inserts: &'static [&'static str],
        sends: [f32; 2],
        knob: (&'static str, i32),
        other: (&'static str, i32),
        pan: i32,
        volume: f32,
        sound: Option<[f32; 2]>,
        goal: &'static str,
    }
    let strips = [
        Strip { name: "Kick", inserts: &["Gate", "EQ"], sends: [0.0, 0.1], knob: ("Ring", 0), other: ("Threshold", -6), pan: 0, volume: -1.5, sound: Some([-8.0, -9.0]), goal: "Drums" },
        Strip { name: "Snare", inserts: &["EQ", "Comp"], sends: [0.45, 0.2], knob: ("Ring", 12), other: ("Threshold", 4), pan: 4, volume: -3.2, sound: Some([-10.0, -11.0]), goal: "Drums" },
        Strip { name: "Hats", inserts: &["EQ"], sends: [0.3, 0.0], knob: ("Hand", 0), other: ("Swell", -10), pan: -22, volume: -12.0, sound: Some([-16.0, -17.0]), goal: "Drums" },
        Strip { name: "Bass", inserts: &["Comp", "Tape"], sends: [0.0, 0.0], knob: ("Coil", -12), other: ("Threshold", -14), pan: 0, volume: -2.8, sound: Some([-9.0, -9.0]), goal: "Master" },
        Strip { name: "Keys", inserts: &["Synth", "EQ", "Room"], sends: [0.6, 0.35], knob: ("Coil", 8), other: ("Swell", 20), pan: 18, volume: -7.8, sound: Some([-13.0, -12.0]), goal: "Master" },
        Strip { name: "Voice", inserts: &["EQ", "Comp", "Tape"], sends: [0.5, 0.65], knob: ("Ring", -14), other: ("Threshold", 0), pan: 0, volume: -2.3, sound: Some([-6.0, -7.0]), goal: "Master" },
        Strip { name: "Room", inserts: &["EQ"], sends: [0.0, 0.0], knob: ("Hand", 20), other: ("Swell", 8), pan: 0, volume: -16.8, sound: None, goal: "Drums" },
        Strip { name: "Drums", inserts: &["Comp", "Tape"], sends: [0.15, 0.0], knob: ("Notch", 0), other: ("Threshold", 8), pan: 0, volume: -1.2, sound: Some([-5.0, -6.0]), goal: "Master" },
        Strip { name: "Space", inserts: &["Room"], sends: [0.0, 0.0], knob: ("Centre", 0), other: ("Swell", 30), pan: 0, volume: -9.9, sound: Some([-19.0, -18.0]), goal: "Master" },
    ];
    let (slots, first, second, pan, fader, keys, route) = (SONG + 40.0, SONG + 166.0, SONG + 316.0, SONG + 466.0, SONG + 550.0, SONG + 742.0, SONG + 810.0);
    for (i, strip) in strips.into_iter().enumerate() {
        let x = COLUMN * i as f32;
        let voice = [0, 1, 2, 3, 4, 5, song::SILENCE, song::DRUMS, song::SPACE][i];
        let Strip { name, inserts, sends, goal, .. } = strip;
        b.draft(if i == 0 { "M1" } else { "" }, Area { x0: x, y0: SONG, x1: x + COLUMN, y1: H }, move |to| {
            if i == VOICE {
                to.block(Area { x0: x, y0: SONG, x1: x + COLUMN, y1: H }, INK.times(0.05));
                to.block(Area::of(x, SONG, COLUMN, 5.0), INK);
            }
            to.text(&(i + 1).to_string(), at(x + 12.0, SONG + 27.0), UNIT, SOFT, Side::Left);
            to.text(name, at(x + 32.0, SONG + 27.0), TITLE, INK, Side::Left);
            draft::wall(to, at(x + COLUMN - 0.5, SONG + 10.0), at(x + COLUMN - 0.5, H - 10.0));
        });
        b.draft(if i == 0 { "M3 M4" } else { "" }, Area::of(x, slots, COLUMN, 120.0), move |to| draft::slots(to, x, slots, inserts, &[("Space", sends[0]), ("Echo", sends[1])]));
        for ((name, turns), y) in [(strip.knob, first), (strip.other, second)] {
            b.part(name, x, y).hears(voice).key(if turns < 0 { Key::Left } else { Key::Right }, turns.unsigned_abs() as usize);
        }
        b.part("String", x, pan).key(if strip.pan < 0 { Key::Left } else { Key::Right }, strip.pan.unsigned_abs() as usize);
        b.draft(if i == 0 { "M2" } else { "" }, Area::of(x, fader - 10.0, COLUMN, 194.0), move |to| {
            parts::level(to, x + 14.0, fader, 146.0, strip.volume, strip.sound);
            to.text(&format!("{:.1} dB", strip.volume).replace('-', "−"), at(x + 14.0, fader + 174.0), UNIT, INK, Side::Left);
        });
        b.cropped("Mute, solo, arm", x + 14.0, keys, Area::of(14.0, 20.0, 132.0, 44.0));
        match i {
            VOICE => b.key(Key::Char('r'), 1),
            6 => b.key(Key::Char('m'), 1),
            _ => b,
        };
        b.draft(if i == 0 { "M5" } else { "" }, Area::of(x, route - 16.0, COLUMN, 30.0), move |to| draft::route(to, x, route, goal));
    }

    // 右の 3 本分：全体
    let x = COLUMN * 9.0;
    b.draft("M8", Area { x0: x, y0: SONG, x1: W, y1: SONG + 40.0 }, move |to| {
        to.text("Master", at(x + 16.0, SONG + 27.0), TITLE, INK, Side::Left);
        to.text("Main out 1–2", at(W - 16.0, SONG + 27.0), UNIT, SOFT, Side::Right);
    });
    b.gauge(&gauge::LOUDNESS, x, SONG + 44.0, 480.0);
    b.gauge(&gauge::SPECTRUM, x, SONG + 178.0, 480.0);
    b.part("Scope", x, SONG + 344.0);
    b.part("Stage", x + 160.0, SONG + 344.0);
    b.part("Notes", x + 320.0, SONG + 344.0);
    b.part("Fader", x, fader - 30.0).key(Key::Down, 2);
    b.part("Peak", x + 160.0, fader - 30.0);
    b.part("Reduction", x + 320.0, fader - 30.0);
    b.part("Strike", x, keys - 16.0);
    b.part("Correlation", x + 160.0, keys - 16.0);
    b.part("Polarity", x + 320.0, keys - 30.0);
    board
}

/// 案 C：1 つのトラックが主役。音符から出口までを、1 本の線がつなぐ
pub fn wire() -> Board {
    let mut board = Board::default();
    let b = &mut board;
    top(b, 2);

    // トラック選び
    b.tabs(gait::GATHER, &TRACKS, 72.0, TOP + 10.0, 1480.0, KEYS);
    b.draft("K6", Area::of(1576.0, TOP + 6.0, 328.0, 44.0), |to| draft::choice(to, "Clip", "Keys chorus", 1592.0, TOP + 32.0, 296.0));

    // 音符
    const ROLL: f32 = 156.0;
    const POWER: f32 = 500.0;
    const DEVICES: f32 = 580.0;
    const RIGHT: f32 = 1576.0;
    let time = Time { area: Area { x0: 72.0, y0: ROLL + 24.0, x1: RIGHT, y1: POWER }, from: 17.0, bars: 8.0 };
    let roll = Roll { time, low: 43, rows: 32 };
    let notes = song::notes(KEYS, 8);
    let down = roll.sounding(&notes, NOW);
    b.draft("T1", Area { x0: 72.0, y0: ROLL, x1: RIGHT, y1: ROLL + 24.0 }, move |to| Time { area: Area { y0: ROLL, y1: ROLL + 24.0, ..time.area }, ..time }.ruler(to));
    b.draft("E2", Area { x0: 0.0, y0: ROLL + 24.0, x1: 72.0, y1: POWER }, move |to| Roll { time, low: 43, rows: 32 }.keys(to, 0.0, 68.0, &down));
    let all = notes.clone();
    b.draft("E1", time.area, move |to| {
        roll.surface(to);
        roll.notes(to, &all, NOW);
    });
    let strong = Area { x0: 72.0, y0: POWER, x1: RIGHT, y1: DEVICES - 12.0 };
    b.draft("E3", Area { x0: 0.0, ..strong }, move |to| {
        to.text("Velocity", at(12.0, POWER + 22.0), MARKS, SOFT, Side::Left);
        Roll { time, low: 43, rows: 32 }.powers(to, &notes, strong);
    });
    b.draft("T2", Area { x0: time.x(NOW) - 8.0, x1: time.x(NOW) + 8.0, y1: DEVICES - 12.0, ..time.area }, move |to| Time { area: Area { y1: DEVICES - 12.0, ..time.area }, ..time }.head(to, NOW));
    b.draft("", Area { x0: RIGHT, y0: ROLL, x1: W, y1: DEVICES }, |to| draft::wall(to, at(RIGHT + 0.5, ROLL), at(RIGHT + 0.5, DEVICES - 12.0)));
    b.part("Beat length", RIGHT, ROLL + 4.0);
    b.draft("E5", Area::of(RIGHT + 6.0, ROLL + 122.0, 332.0, 34.0), |to| {
        to.text("Quantise", at(RIGHT + 16.0, ROLL + 144.0), NAME, INK, Side::Left);
        to.text("In key", at(RIGHT + 296.0, ROLL + 144.0), UNIT, SOFT, Side::Right);
    });
    b.switch(RIGHT + 92.0, ROLL + 140.0, true).switch(RIGHT + 304.0, ROLL + 140.0, false);
    b.gauge(&gauge::CHORD, RIGHT, ROLL + 158.0, 344.0).hears(KEYS);

    // 装置。1 本の線が、部品の中の線につながりながら、音符から出口まで通る
    struct Device {
        part: &'static str,
        name: &'static str,
        long: f32,
        /// 部品の中で、線が入る所と出る所
        ends: [Point; 2],
    }
    let device = |part, name, long, a: (f32, f32), b: (f32, f32)| Device { part, name, long, ends: [at(a.0, a.1), at(b.0, b.1)] };
    let devices = [
        device("Drawn wave", "Wave", 344.0, (16.0, 66.0), (328.0, 66.0)),
        device("Envelope", "Envelope", 344.0, (16.0, 116.0), (328.0, 116.0)),
        device("Coil", "Filter", 160.0, (31.0, 63.0), (133.0, 63.0)),
        device("Equaliser", "EQ", 344.0, (16.0, 73.0), (328.0, 73.0)),
        device("Compressor", "Compressor", 160.0, (20.0, 140.0), (146.0, 56.0)),
        device("Swell", "Room", 160.0, (32.0, 62.0), (128.0, 62.0)),
        device("Fader", "Out", 160.0, (54.0, 61.0), (54.0, 61.0)),
    ];
    const LINE: f32 = DEVICES + 46.0;
    let gap = (W - devices.iter().map(|d| d.long).sum::<f32>()) / devices.len() as f32;
    let (mut names, mut wires, mut x, mut from) = (Vec::new(), Vec::new(), gap, at(0.0, LINE + 66.0));
    for Device { part, name, long, ends } in devices {
        b.part(part, x, LINE);
        if part != "Fader" {
            b.switch(x + long - 42.0, DEVICES + 13.0, true);
        }
        names.push((name, x + 16.0));
        let [a, z] = ends.map(|p| at(x + p.x, LINE + p.y));
        wires.push((from, a));
        from = z;
        x += long + gap;
    }
    b.draft("D1", Area { x0: 0.0, y0: DEVICES - 12.0, x1: W, y1: DEVICES + 34.0 }, move |to| {
        draft::wall(to, at(0.0, DEVICES - 11.5), at(W, DEVICES - 11.5));
        names.iter().for_each(|(name, x)| draft::device(to, name, *x, DEVICES + 18.0));
    });
    b.draft("D6", Area { x0: 0.0, y0: DEVICES + 34.0, x1: W, y1: 832.0 }, move |to| {
        wires.iter().for_each(|(a, z)| draft::wire(to, *a, *z, 4.5));
        draft::wall(to, at(0.0, 831.5), at(W, 831.5));
    });

    // 下：動かすものと、聞こえているもの
    const FOOT: f32 = 832.0;
    b.draft("", Area::of(0.0, FOOT, W, 36.0), |to| {
        for (name, x) in [("Modulation", 16.0), ("Steps", 376.0), ("Touch", 736.0), ("What you hear", 912.0), ("Level", 1576.0)] {
            draft::device(to, name, x, FOOT + 26.0);
        }
    });
    b.part("Patch", 0.0, FOOT + 52.0);
    b.part("Bank", 360.0, FOOT + 58.0);
    b.part("Pad", 720.0, FOOT + 40.0);
    b.gauge(&gauge::WATERFALL, 896.0, FOOT + 8.0, 660.0).hears(KEYS);
    b.part("Peak", 1560.0, FOOT + 40.0).hears(KEYS);
    b.part("Needle", 1736.0, FOOT + 60.0).hears(KEYS);
    board
}
