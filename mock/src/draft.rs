//! 仮の絵。VOLUND にまだない部品を、VOLUND と同じ線・文字・濃さだけで描く

use crate::parts;
use crate::song::{self, Note, TRACKS};
use volund::view::sheet::{FAINT, GROUND, HINT, INK, MARKS, NAME, PLAIN, SOFT, Sheet, Side, TITLE, UNIT, wide};
use volund::view::{Area, Point, Type, at};

pub const THIN: f32 = 1.2;
const CLOCK: Type = Type { size: 34.0, weight: 480.0, gap: -1.0 };

/// 部屋を分ける線
pub fn wall(to: &mut Sheet, a: Point, b: Point) {
    to.line(a, b, THIN, HINT);
}

/// 上の帯の中で、VOLUND にないもの
pub fn project(to: &mut Sheet) {
    to.text("Harbour light", at(68.0, 44.0), TITLE, INK, Side::Left);
    to.text("Saved 2 min ago", at(68.0, 64.0), UNIT, SOFT, Side::Left);
}
pub fn clock(to: &mut Sheet, x: f32) {
    to.text("17.3.02", at(x, 50.0), CLOCK, INK, Side::Left);
    to.text("00:00:33.063", at(x + 1.0, 70.0), UNIT, SOFT, Side::Left);
}
pub fn meter_and_key(to: &mut Sheet, x: f32) {
    to.text("4 / 4", at(x, 44.0), NAME, INK, Side::Left);
    to.text("D minor", at(x, 64.0), UNIT, SOFT, Side::Left);
}
pub fn load(to: &mut Sheet, x: f32) {
    for (i, (name, value, share)) in [("CPU", "23%", 0.23), ("Disk", "8%", 0.08), ("Delay", "5.3 ms", 0.3)].into_iter().enumerate() {
        let y = 28.0 + 20.0 * i as f32;
        to.text(name, at(x, y + 4.0), MARKS, SOFT, Side::Left);
        to.line(at(x + 40.0, y), at(x + 104.0, y), THIN, FAINT);
        to.line(at(x + 40.0, y), at(x + 40.0 + 64.0 * share, y), 4.0, INK);
        to.text(value, at(x + 156.0, y + 4.0), MARKS, INK, Side::Right);
    }
}

/// 時間の並び。`from` 小節目から `bars` 小節分を `area` に広げる
#[derive(Clone, Copy)]
pub struct Time {
    pub area: Area,
    pub from: f32,
    pub bars: f32,
}

impl Time {
    pub fn x(&self, bar: f32) -> f32 {
        self.area.x0 + (bar - self.from) / self.bars * (self.area.x1 - self.area.x0)
    }
    fn each(&self) -> impl Iterator<Item = i32> {
        self.from.ceil() as i32..=(self.from + self.bars) as i32
    }

    pub fn ruler(&self, to: &mut Sheet) {
        let y = self.area.y1;
        for bar in self.each() {
            let x = self.x(bar as f32);
            to.line(at(x, y - 14.0), at(x, y), THIN, FAINT);
            if (bar - 1) % 2 == 0 {
                to.text(&bar.to_string(), at(x + 5.0, y - 4.0), MARKS, SOFT, Side::Left);
            }
            (1..4).for_each(|beat| to.line(at(self.x(bar as f32 + beat as f32 * 0.25), y - 5.0), at(self.x(bar as f32 + beat as f32 * 0.25), y), THIN, HINT));
        }
        wall(to, at(self.area.x0, y), at(self.area.x1, y));
    }
    pub fn sections(&self, to: &mut Sheet, all: &[(&str, f32, f32)], y: f32) {
        for (name, from, end) in all {
            to.line(at(self.x(*from), y - 11.0), at(self.x(*from), y + 2.0), 2.4, INK);
            to.text(name, at(self.x(*from) + 7.0, y), UNIT, INK, Side::Left);
            to.line(at(self.x(*from) + 14.0 + wide(name, UNIT), y - 4.0), at(self.x(*end) - 6.0, y - 4.0), THIN, HINT);
        }
    }
    pub fn cycle(&self, to: &mut Sheet, from: f32, end: f32) {
        let (a, b, y) = (self.x(from), self.x(end), self.area.y0 + 24.0);
        to.line(at(a, y), at(b, y), 4.0, INK);
    }
    pub fn grid(&self, to: &mut Sheet) {
        for bar in self.each() {
            to.line(at(self.x(bar as f32), self.area.y0), at(self.x(bar as f32), self.area.y1), 1.0, HINT.times(if (bar - 1) % 4 == 0 { 1.4 } else { 0.6 }));
        }
    }
    pub fn head(&self, to: &mut Sheet, bar: f32) {
        let x = self.x(bar);
        to.line(at(x, self.area.y0), at(x, self.area.y1), 2.0, INK);
        to.fill([at(x - 7.0, self.area.y0), at(x + 7.0, self.area.y0), at(x, self.area.y0 + 10.0)], INK);
    }
}

/// クリップの中身
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Sound,
    Notes,
}

#[derive(Clone, Copy)]
pub struct Clip {
    pub track: usize,
    pub kind: Kind,
    pub name: &'static str,
    pub from: f32,
    pub end: f32,
    pub chosen: bool,
    pub muted: bool,
    /// 始めと終わりのフェード（小節）
    pub fades: [f32; 2],
    /// くり返す回数。0 ならくり返さない
    pub turns: usize,
}

pub fn clip(to: &mut Sheet, time: &Time, clip: &Clip, y0: f32, y1: f32) {
    let area = Area { x0: time.x(clip.from) + 1.0, y0, x1: time.x(clip.end) - 1.0, y1 };
    to.within(Area { x0: area.x0.max(time.area.x0), x1: area.x1.min(time.area.x1), ..area }, |to| {
        {
            if clip.muted {
                to.frame(area, 1.0, HINT.times(1.6));
            } else {
                to.block(area, INK.times(if clip.chosen { 0.13 } else { 0.07 }));
            }
            let top = y0 + 19.0;
            let start = area.x0.max(time.area.x0);
            to.text(clip.name, at(start + 7.0, y0 + 14.0), MARKS, if clip.chosen { INK } else { SOFT }, Side::Left);
            match clip.kind {
                Kind::Sound => {
                    let (mid, half) = ((top + y1) * 0.5, (y1 - top) * 0.5 - 3.0);
                    let step = 3.0;
                    for i in 0..((area.x1 - start) / step) as usize {
                        let x = start + 1.5 + i as f32 * step;
                        let bar = time.from + (x - time.area.x0) / (time.area.x1 - time.area.x0) * time.bars;
                        let fade = ((bar - clip.from) / clip.fades[0].max(0.001)).min((clip.end - bar) / clip.fades[1].max(0.001)).clamp(0.0, 1.0);
                        let high = 0.8 + half * fade * song::height(clip.track, bar);
                        let (thick, shade) = if clip.muted { (0.7, FAINT) } else { (1.7, INK.times(0.88)) };
                        to.line(at(x, mid - high), at(x, mid + high), thick, shade);
                    }
                }
                Kind::Notes => {
                    let notes = song::notes(clip.track, (clip.end - clip.from) as usize);
                    let low = notes.iter().map(|n| n.pitch).min().unwrap_or(0) as f32;
                    let high = notes.iter().map(|n| n.pitch).max().unwrap_or(1) as f32;
                    for Note { pitch, from, long, power } in notes {
                        let y = y1 - 7.0 - (pitch as f32 - low) / (high - low).max(1.0) * (y1 - top - 11.0);
                        to.line(at(time.x(clip.from + from / 16.0) + 0.5, y), at(time.x(clip.from + (from + long) / 16.0), y), if clip.muted { 0.9 } else { 3.0 }, if clip.muted { FAINT } else { INK.times(0.4 + 0.6 * power) });
                    }
                }
            }
            for (at_start, long) in [(true, clip.fades[0]), (false, clip.fades[1])].into_iter().filter(|(_, long)| *long > 0.0) {
                let (edge, inner) = if at_start { (area.x0, time.x(clip.from + long)) } else { (area.x1, time.x(clip.end - long)) };
                to.line(at(edge, y1), at(inner, y0 + 24.0), 2.0, INK);
                to.dot(at(inner, y0 + 24.0), 5.0, INK);
                to.dot(at(inner, y0 + 24.0), 2.4, GROUND);
            }
            for turn in 1..clip.turns {
                let x = time.x(clip.from + (clip.end - clip.from) * turn as f32 / clip.turns as f32);
                to.fill([at(x - 6.0, y0), at(x + 6.0, y0), at(x, y0 + 7.0)], GROUND);
                to.fill([at(x - 6.0, y1), at(x + 6.0, y1), at(x, y1 - 7.0)], GROUND);
                to.line(at(x, y0 + 7.0), at(x, y1 - 7.0), 1.0, FAINT);
            }
            if clip.chosen {
                to.frame(area, 2.0, INK);
            }
        }
    });
}

/// トラックの見出し。M・S・R は VOLUND の部品を上に重ねる
pub fn header(to: &mut Sheet, track: usize, y: f32, (level, sound): (f32, [f32; 2]), db: &str, chosen: bool) {
    if chosen {
        to.block(Area::of(0.0, y, 5.0, 84.0), INK);
    }
    to.text(&(track + 1).to_string(), at(18.0, y + 30.0), UNIT, SOFT, Side::Left);
    to.text(TRACKS[track], at(40.0, y + 30.0), TITLE, INK, Side::Left);
    to.text(db, at(172.0, y + 30.0), MARKS, SOFT, Side::Right);
    parts::live(to, 40.0, y + 55.0, 132.0, level, sound);
}

/// 点をつないだ、動きの線
pub fn moves(to: &mut Sheet, points: &[Point]) {
    to.path(points.iter().copied(), 2.4, INK);
    for &p in points {
        to.dot(p, 5.0, INK);
        to.dot(p, 2.4, GROUND);
    }
}

/// 装置の見出し
pub fn device(to: &mut Sheet, name: &str, x: f32, y: f32) {
    to.text(name, at(x, y), NAME, INK, Side::Left);
}

/// 挿したエフェクトの名前の列と、送りの量
pub fn slots(to: &mut Sheet, x: f32, y: f32, inserts: &[&str], sends: &[(&str, f32)]) {
    for i in 0..3 {
        let area = Area::of(x + 12.0, y + 4.0 + 23.0 * i as f32, 136.0, 20.0);
        match inserts.get(i) {
            Some(name) => {
                to.block(area, INK.times(0.12));
                to.text(name, at(area.x0 + 8.0, area.y0 + 14.0), UNIT, INK, Side::Left);
            }
            None => to.line(at(area.x0, area.y1 - 1.0), at(area.x1, area.y1 - 1.0), 1.0, HINT),
        }
    }
    for (i, (name, share)) in sends.iter().enumerate() {
        let y = y + 86.0 + 19.0 * i as f32;
        to.text(name, at(x + 12.0, y + 4.0), MARKS, SOFT, Side::Left);
        to.line(at(x + 58.0, y), at(x + 148.0, y), THIN, FAINT);
        to.line(at(x + 58.0, y), at(x + 58.0 + 90.0 * share, y), 4.0, INK);
    }
}

pub fn route(to: &mut Sheet, x: f32, y: f32, goal: &str) {
    to.text("Out", at(x + 12.0, y), MARKS, SOFT, Side::Left);
    to.text(goal, at(x + 134.0, y), UNIT, INK, Side::Right);
    to.path([at(x + 140.0, y - 6.0), at(x + 144.0, y - 2.0), at(x + 148.0, y - 6.0)], 1.6, INK);
}

/// 縦の鍵盤と、音符を置く面
pub struct Roll {
    pub time: Time,
    pub low: i32,
    pub rows: i32,
}

impl Roll {
    fn y(&self, pitch: i32) -> f32 {
        let area = self.time.area;
        area.y1 - (pitch - self.low) as f32 * self.tall() - self.tall() * 0.5
    }
    fn tall(&self) -> f32 {
        (self.time.area.y1 - self.time.area.y0) / self.rows as f32
    }
    fn is_black(pitch: i32) -> bool {
        matches!(pitch.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
    }
    pub fn keys(&self, to: &mut Sheet, x: f32, long: f32, down: &[i32]) {
        for pitch in self.low..self.low + self.rows {
            let (y, half) = (self.y(pitch), self.tall() * 0.5);
            let key = |end: f32| Area { x0: x, y0: y - half + 0.5, x1: x + end, y1: y + half - 0.5 };
            if Self::is_black(pitch) {
                to.block(key(long * 0.6), INK.times(if down.contains(&pitch) { 1.0 } else { 0.3 }));
            } else if down.contains(&pitch) {
                to.block(key(long), INK);
            }
            if matches!(pitch.rem_euclid(12), 0 | 5) {
                to.line(at(x, y + half), at(x + long, y + half), 1.0, HINT);
            }
            if pitch.rem_euclid(12) == 0 {
                to.text(&format!("C{}", pitch / 12 - 1), at(x + long - 5.0, y + 4.0), MARKS, SOFT, Side::Right);
            }
        }
    }
    pub fn surface(&self, to: &mut Sheet) {
        let area = self.time.area;
        for pitch in self.low..self.low + self.rows {
            if Self::is_black(pitch) {
                let (y, half) = (self.y(pitch), self.tall() * 0.5);
                to.block(Area { y0: y - half, y1: y + half, ..area }, INK.times(0.035));
            }
        }
        for beat in 0..=(self.time.bars * 4.0) as i32 {
            let x = self.time.x(self.time.from + beat as f32 * 0.25);
            to.line(at(x, area.y0), at(x, area.y1), 1.0, HINT.times(if beat % 4 == 0 { 1.4 } else { 0.5 }));
        }
    }
    /// 音符。鳴っているものは太くなる
    pub fn notes(&self, to: &mut Sheet, notes: &[Note], now: f32) {
        for n in notes {
            let from = self.time.from + n.from / 16.0;
            let end = from + n.long / 16.0;
            let rings = (from..end).contains(&now);
            let thick = self.tall() - if rings { -3.0 } else { 3.0 };
            to.line(at(self.time.x(from) + 1.0, self.y(n.pitch)), at(self.time.x(end) - 1.0, self.y(n.pitch)), thick, INK.times(if rings { 1.0 } else { 0.35 + 0.6 * n.power }));
        }
    }
    pub fn powers(&self, to: &mut Sheet, notes: &[Note], area: Area) {
        wall(to, at(area.x0, area.y0), at(area.x1, area.y0));
        for n in notes {
            let x = self.time.x(self.time.from + n.from / 16.0) + 2.0;
            let y = area.y1 - 4.0 - (area.y1 - area.y0 - 16.0) * n.power;
            to.line(at(x, area.y1 - 4.0), at(x, y), 2.4, INK.times(0.8));
            to.dot(at(x, y), 4.0, INK);
        }
    }
    pub fn sounding(&self, notes: &[Note], now: f32) -> Vec<i32> {
        notes.iter().filter(|n| (self.time.from + n.from / 16.0..self.time.from + (n.from + n.long) / 16.0).contains(&now)).map(|n| n.pitch).collect()
    }
}

/// 曲全体。トラックごとに 1 本の線で、太さが音の大きさ
pub fn whole(to: &mut Sheet, time: &Time, clips: &[Clip], chosen: usize) {
    let area = time.area;
    let tall = (area.y1 - area.y0) / TRACKS.len() as f32;
    for (track, name) in TRACKS.iter().enumerate() {
        let y = area.y0 + tall * (track as f32 + 0.5);
        to.text(name, at(16.0, y + 4.0), MARKS, if track == chosen { INK } else { SOFT }, Side::Left);
        to.line(at(area.x0, y), at(area.x1, y), 1.0, HINT);
        for clip in clips.iter().filter(|clip| clip.track == track) {
            let (a, b) = (time.x(clip.from) + 1.0, time.x(clip.end) - 1.0);
            let count = ((b - a) / 4.0) as usize;
            let thick = |i: usize| match clip.kind {
                Kind::Sound => 2.0 + (tall - 5.0) * song::height(track, clip.from + i as f32 / count as f32 * (clip.end - clip.from)),
                Kind::Notes => 6.0,
            };
            to.taper((0..=count).map(|i| (at(a + (b - a) * i as f32 / count as f32, y), thick(i))), INK.times(if clip.muted { 0.35 } else if track == chosen { 1.0 } else { 0.72 }));
        }
    }
}

/// 曲がりながら続く、1 本の線。太さが音の大きさ
pub fn wire(to: &mut Sheet, a: Point, b: Point, thick: f32) {
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    to.taper((0..=24).map(|i| i as f32 / 24.0).map(|t| (at(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * ease(t)), thick)), INK);
}

/// 選ぶ値を並べた 1 行
pub fn choice(to: &mut Sheet, name: &str, value: &str, x: f32, y: f32, long: f32) {
    to.text(name, at(x, y), UNIT, SOFT, Side::Left);
    to.text(value, at(x + long - 14.0, y), PLAIN, INK, Side::Right);
    to.path([at(x + long - 8.0, y - 6.0), at(x + long - 4.0, y - 2.0), at(x + long, y - 6.0)], 1.6, INK);
    to.line(at(x, y + 8.0), at(x + long, y + 8.0), 1.0, HINT);
}

