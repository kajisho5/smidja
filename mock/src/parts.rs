//! VOLUND に足す DAW の部品の見本。VOLUND の決まりだけで描く：
//! 細い線が動ける範囲、太い線が今の値。入り切りは、下の線が太くなってボタンになる。色は墨の濃淡と、警告の朱だけ

use crate::board::Board;
use crate::draft::{self, Clip, Kind, THIN, Time};
use volund::view::sheet::{ALARM, FAINT, GROUND, HINT, INK, MARKS, SOFT, Shade, Sheet, Side, TITLE, UNIT};
use volund::view::{Area, Point, Type, at};

#[derive(Clone, Copy, PartialEq)]
pub enum Sign {
    Start,
    Stop,
    Play,
    Record,
    Cycle,
    Click,
    Letter(&'static str),
}

const LETTER: Type = Type { size: 15.0, weight: 580.0, gap: 0.0 };

/// 記号。`u` は高さの半分
fn sign(to: &mut Sheet, sign: Sign, mid: Point, u: f32, shade: Shade) {
    let p = |x: f32, y: f32| at(mid.x + x * u, mid.y + y * u);
    match sign {
        Sign::Start => {
            to.line(p(-0.85, -0.9), p(-0.85, 0.9), u * 0.34, shade);
            to.fill([p(0.95, -0.95), p(0.95, 0.95), p(-0.55, 0.0)], shade);
        }
        Sign::Stop => to.block(Area { x0: mid.x - u * 0.82, y0: mid.y - u * 0.82, x1: mid.x + u * 0.82, y1: mid.y + u * 0.82 }, shade),
        Sign::Play => to.fill([p(-0.7, -1.0), p(1.05, 0.0), p(-0.7, 1.0)], shade),
        Sign::Record => to.dot(mid, u * 0.92, shade),
        Sign::Cycle => {
            for way in [1.0, -1.0] {
                let q = |x: f32, y: f32| p(x * way, y * way);
                to.path([q(-1.3, 0.25), q(-1.3, -0.35), q(-1.18, -0.58), q(-0.95, -0.7), q(0.6, -0.7)], u * 0.24, shade);
                to.fill([q(0.5, -1.18), q(1.2, -0.7), q(0.5, -0.22)], shade);
            }
        }
        Sign::Click => {
            to.path([p(-0.35, -1.0), p(0.35, -1.0), p(0.85, 0.95), p(-0.85, 0.95), p(-0.35, -1.0), p(0.35, -1.0)], u * 0.2, shade);
            to.line(p(0.0, 0.5), p(0.95, -0.95), u * 0.2, shade);
        }
        Sign::Letter(text) => {
            let how = Type { size: (u * 1.65).max(LETTER.size), ..LETTER };
            to.text(text, at(mid.x, mid.y + how.size * 0.36), how, shade, Side::Middle);
        }
    }
}

/// ボタン。オフは記号と下の線、オンは線が伸びて面になる
pub fn key(to: &mut Sheet, area: Area, what: Sign, on: bool) {
    let mid = at((area.x0 + area.x1) * 0.5, (area.y0 + area.y1) * 0.5);
    let u = (area.y1 - area.y0) * 0.21;
    let warns = matches!(what, Sign::Record | Sign::Letter("R"));
    if on {
        to.block(area, if warns { ALARM } else { INK });
        sign(to, what, mid, u, GROUND);
    } else {
        to.block(Area { y0: area.y1 - 3.5, ..area }, INK);
        sign(to, what, at(mid.x, mid.y - 1.0), u, INK);
    }
}

/// M・S・R を 1 列に
pub fn msr(to: &mut Sheet, x: f32, y: f32, wide: f32, high: f32, on: [bool; 3]) {
    let one = (wide - 8.0) / 3.0;
    for (i, text) in ["M", "S", "R"].into_iter().enumerate() {
        key(to, Area::of(x + (one + 4.0) * i as f32, y, one, high), Sign::Letter(text), on[i]);
    }
}

/// 音量の線。つまみの所までが薄い帯、その中を今の音が走る
pub fn live(to: &mut Sheet, x: f32, y: f32, long: f32, volume: f32, sound: [f32; 2]) {
    to.line(at(x, y), at(x + long, y), THIN, FAINT);
    for (dy, sound) in [-3.0, 3.0].into_iter().zip(sound) {
        to.line(at(x, y + dy), at(x + long * volume, y + dy), 4.0, INK.times(0.22));
        to.line(at(x, y + dy), at(x + long * volume * sound, y + dy), 4.0, INK);
    }
    to.line(at(x + long * volume, y - 10.0), at(x + long * volume, y + 10.0), 3.0, INK);
}

/// 音量の目盛り。+12 から −60 まで
fn place(db: f32) -> f32 {
    const AT: [(f32, f32); 8] = [(12.0, 0.0), (6.0, 0.12), (0.0, 0.25), (-6.0, 0.38), (-12.0, 0.51), (-24.0, 0.7), (-48.0, 0.92), (-60.0, 1.0)];
    AT.windows(2).find(|two| db >= two[1].0).map_or(1.0, |two| two[0].1 + (two[0].0 - db) / (two[0].0 - two[1].0) * (two[1].1 - two[0].1)).max(0.0)
}

/// フェーダーとメーター。まんなかの同じ目盛りを、左右から読む
pub fn level(to: &mut Sheet, x: f32, y: f32, high: f32, volume: f32, sound: Option<[f32; 2]>) {
    let put = |db: f32| y + high * place(db);
    let (left, middle, right) = (x + 20.0, x + 66.0, x + 106.0);
    for db in [12.0, 6.0, 0.0, -6.0, -12.0, -24.0, -48.0] {
        let shade = if db == 0.0 { INK } else { SOFT };
        let text = if db > 0.0 { format!("+{db}") } else { format!("{db}").replace('-', "−") };
        to.text(&text, at(middle, put(db) + 4.0), MARKS, shade, Side::Middle);
        for (a, b) in [(x + 40.0, x + 47.0), (x + 85.0, x + 92.0)] {
            to.line(at(a, put(db)), at(b, put(db)), if db == 0.0 { 1.8 } else { 1.0 }, shade);
        }
    }
    to.line(at(left, y), at(left, y + high), THIN, FAINT);
    to.line(at(left, put(volume)), at(left, y + high), 5.0, INK);
    to.block(Area { x0: left - 18.0, y0: put(volume) - 5.0, x1: left + 18.0, y1: put(volume) + 5.0 }, INK);
    for (i, lane) in [right, right + 16.0].into_iter().enumerate() {
        to.line(at(lane, y), at(lane, y + high), THIN, FAINT);
        if let Some(sound) = sound {
            to.line(at(lane, put(sound[i].min(0.0))), at(lane, y + high), 10.0, INK);
            if sound[i] > 0.0 {
                to.line(at(lane, put(sound[i])), at(lane, put(0.0) - 2.0), 10.0, ALARM);
            }
        }
    }
}

pub struct Channel {
    pub name: &'static str,
    pub inserts: &'static [(&'static str, bool)],
    pub pan: f32,
    pub volume: f32,
    pub sound: Option<[f32; 2]>,
    pub on: [bool; 3],
}

/// チャンネル 1 本。上から、名前、エフェクト、パン、音量、M・S・R
pub fn channel(to: &mut Sheet, x: f32, y: f32, one: &Channel) {
    to.text(one.name, at(x, y + 16.0), TITLE, INK, Side::Left);
    for i in 0..3 {
        let area = Area::of(x, y + 32.0 + 27.0 * i as f32, 140.0, 23.0);
        match one.inserts.get(i) {
            Some((name, on)) => {
                if *on {
                    to.block(area, INK.times(0.12));
                } else {
                    to.line(at(area.x0, area.y1 - 0.5), at(area.x1, area.y1 - 0.5), 1.0, HINT);
                }
                to.text(name, at(area.x0 + 8.0, area.y0 + 16.0), UNIT, if *on { INK } else { SOFT }, Side::Left);
                if !on {
                    to.text("Off", at(area.x1 - 8.0, area.y0 + 16.0), MARKS, SOFT, Side::Right);
                }
            }
            None => to.line(at(area.x0, area.y1 - 0.5), at(area.x1, area.y1 - 0.5), 1.0, HINT),
        }
    }
    let (row, mid) = (y + 146.0, x + 70.0);
    to.text("L", at(x, row + 4.0), MARKS, SOFT, Side::Left);
    to.text("R", at(x + 140.0, row + 4.0), MARKS, SOFT, Side::Right);
    to.line(at(x + 16.0, row), at(x + 124.0, row), THIN, FAINT);
    to.line(at(mid, row - 7.0), at(mid, row + 7.0), THIN, SOFT);
    let end = mid + 54.0 * one.pan;
    to.line(at(mid.min(end) - 2.0, row), at(mid.max(end) + 2.0, row), 6.0, INK);
    level(to, x + 2.0, y + 178.0, 210.0, one.volume, one.sound);
    let over = one.sound.is_some_and(|sound| sound[0].max(sound[1]) > 0.0);
    let sign = if one.volume > 0.0 { "+" } else { "" };
    to.text(&format!("{sign}{:.1} dB", one.volume).replace('-', "−"), at(x, y + 412.0), UNIT, INK, Side::Left);
    let (text, shade) = match one.sound {
        _ if over => (format!("+{:.1}", one.sound.unwrap_or_default()[0]), ALARM),
        Some(sound) => (format!("{:.1}", sound[0]).replace('-', "−"), SOFT),
        None => ("Muted".into(), SOFT),
    };
    to.text(&text, at(x + 140.0, y + 412.0), UNIT, shade, Side::Right);
    msr(to, x, y + 426.0, 140.0, 40.0, one.on);
}

const WIDE: f32 = 900.0;
const PAD: f32 = 44.0;
const HEAD: Type = Type { size: 24.0, weight: 560.0, gap: -0.2 };
const SAY: Type = Type { size: 17.0, weight: 500.0, gap: 0.0 };

fn head(to: &mut Sheet, y: f32, name: &str, say: &str) {
    to.text(name, at(PAD, y), HEAD, INK, Side::Left);
    to.text(say, at(WIDE - PAD, y), SAY, SOFT, Side::Right);
}

/// 足す部品を 1 枚に並べた見本
pub fn sheet() -> Board {
    let mut board = Board::default();
    board.size = (WIDE, 1660.0);
    let all = Area::of(0.0, 0.0, WIDE, 1660.0);
    board.draft("", all, |to| {
        head(to, 60.0, "ボタン", "オンにすると、下の線が太くなって面になる");
        use Sign::{Click, Cycle, Letter, Play, Record, Start, Stop};
        let keys = [(Start, "先頭へ"), (Stop, "停止"), (Play, "再生"), (Record, "録音"), (Cycle, "ループ"), (Click, "クリック"), (Letter("M"), "ミュート"), (Letter("S"), "ソロ"), (Letter("R"), "録音待機")];
        for (i, (what, name)) in keys.into_iter().enumerate() {
            let x = PAD + 91.0 * i as f32;
            key(to, Area::of(x, 92.0, 84.0, 66.0), what, false);
            key(to, Area::of(x, 176.0, 84.0, 66.0), what, true);
            to.text(name, at(x + 42.0, 270.0), SAY, INK, Side::Middle);
        }

        head(to, 340.0, "トラック", "音量の線の中を、今の音が走る");
        for (i, (name, db, volume, sound, on)) in
            [("Kick", "−1.5 dB", 0.74, [0.8, 0.74], [false; 3]), ("Voice", "−2.3 dB", 0.7, [0.62, 0.55], [false, false, true]), ("Room", "−16.8 dB", 0.36, [0.0, 0.0], [true, false, false])].into_iter().enumerate()
        {
            let y = 366.0 + 76.0 * i as f32;
            draft::wall(to, at(PAD, y), at(WIDE - PAD, y));
            to.text(&(i + 1).to_string(), at(PAD, y + 44.0), SAY, SOFT, Side::Left);
            to.text(name, at(PAD + 34.0, y + 45.0), HEAD, INK, Side::Left);
            live(to, 220.0, y + 38.0, 270.0, volume, sound);
            to.text(db, at(600.0, y + 44.0), SAY, INK, Side::Right);
            msr(to, 640.0, y + 14.0, WIDE - PAD - 640.0, 48.0, on);
        }

        head(to, 668.0, "タイムラインとクリップ", "ミュートすると、面が消えて細い線だけ残る");
        let time = Time { area: Area { x0: PAD, y0: 696.0, x1: WIDE - PAD, y1: 740.0 }, from: 17.0, bars: 8.0 };
        to.within(Area { x1: WIDE - PAD, ..time.area }, |to| time.ruler(to));
        time.sections(to, &[("Verse", 17.0, 21.0), ("Chorus", 21.0, 25.0)], 710.0);
        time.cycle(to, 21.0, 25.0);
        let rows = Time { area: Area { y0: 740.0, y1: 1076.0, ..time.area }, ..time };
        rows.grid(to);
        let clip = |track, kind, name, from, end| Clip { track, kind, name, from, end, chosen: false, muted: false, fades: [0.0; 2], turns: 0 };
        for (clip, row) in [
            (Clip { fades: [0.8, 0.6], ..clip(5, Kind::Sound, "Fade in, fade out", 17.0, 21.0) }, 0),
            (Clip { chosen: true, ..clip(5, Kind::Sound, "Chosen", 21.0, 25.0) }, 0),
            (clip(4, Kind::Notes, "Notes", 17.0, 21.0), 1),
            (Clip { turns: 4, ..clip(0, Kind::Sound, "Repeats", 21.0, 25.0) }, 1),
            (Clip { muted: true, ..clip(6, Kind::Sound, "Muted", 17.0, 21.0) }, 2),
            (Clip { muted: true, ..clip(3, Kind::Notes, "Muted", 21.0, 25.0) }, 2),
        ] {
            let y = 746.0 + 112.0 * row as f32;
            draft::clip(to, &rows, &clip, y, y + 104.0);
        }
        rows.head(to, 19.5);

        head(to, 1142.0, "チャンネル", "左の音量と右の音を、同じ目盛りで読む");
        let four = [
            Channel { name: "Kick", inserts: &[("Gate", true), ("EQ", true)], pan: 0.0, volume: -1.5, sound: Some([-8.0, -9.0]), on: [false; 3] },
            Channel { name: "Keys", inserts: &[("Synth", true), ("EQ", false), ("Room", true)], pan: 0.36, volume: -7.8, sound: Some([-15.0, -13.0]), on: [false, true, false] },
            Channel { name: "Voice", inserts: &[("EQ", true), ("Comp", true)], pan: 0.0, volume: 1.2, sound: Some([3.4, 2.6]), on: [false, false, true] },
            Channel { name: "Room", inserts: &[("EQ", true)], pan: -0.5, volume: -16.8, sound: None, on: [true, false, false] },
        ];
        for (i, one) in four.iter().enumerate() {
            let x = PAD + 224.0 * i as f32;
            channel(to, x, 1168.0, one);
            if i > 0 {
                draft::wall(to, at(x - 42.0, 1172.0), at(x - 42.0, 1634.0));
            }
        }
    });
    board
}
