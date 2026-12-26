//! 値の範囲・単位・書式（FD-01）。部品は 0〜1 の位置で動かし、ここで本当の値に直す

/// 0〜1 の位置と値の対応
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
    Straight,
    /// 周波数、時間。`min` は 0 より大きいこと
    Log,
    /// 音量。フェーダーとメーターで同じ目盛り
    Level,
    /// 決まった刻み
    Step(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub min: f32,
    pub max: f32,
    pub usual: f32,
    pub curve: Curve,
    pub show: Show,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Show {
    /// 小数の桁数と単位
    Plain(usize, &'static str),
    /// 正の値に + を付ける
    Signed(usize, &'static str),
    Hertz,
    /// 秒で持ち、ms か s で出す
    Time,
    /// −1〜1。L 40、C、R 40
    Pan,
    /// 0〜1 を % で
    Percent,
    /// MIDI の番号を C4 などで
    Note,
}

const fn range(min: f32, max: f32, usual: f32, curve: Curve, show: Show) -> Range {
    Range { min, max, usual, curve, show }
}
pub const LEVEL: Range = range(-60.0, 12.0, 0.0, Curve::Level, Show::Signed(1, "dB"));
pub const GAIN: Range = range(-24.0, 24.0, 0.0, Curve::Straight, Show::Signed(1, "dB"));
pub const PAN: Range = range(-1.0, 1.0, 0.0, Curve::Straight, Show::Pan);
pub const PERCENT: Range = range(0.0, 1.0, 0.5, Curve::Straight, Show::Percent);
pub const HERTZ: Range = range(20.0, 20_000.0, 1000.0, Curve::Log, Show::Hertz);
pub const TIME: Range = range(0.001, 10.0, 0.1, Curve::Log, Show::Time);
pub const TEMPO: Range = range(20.0, 300.0, 120.0, Curve::Straight, Show::Plain(2, "BPM"));
pub const SEMI: Range = range(-24.0, 24.0, 0.0, Curve::Step(1.0), Show::Signed(0, "st"));
pub const CENTS: Range = range(-100.0, 100.0, 0.0, Curve::Step(1.0), Show::Signed(0, "ct"));
pub const MIDI: Range = range(0.0, 127.0, 100.0, Curve::Step(1.0), Show::Plain(0, ""));
pub const NOTE: Range = range(0.0, 127.0, 60.0, Curve::Step(1.0), Show::Note);

/// 音量の目盛りの区切り。上（+12 dB）が 0、下（−60 dB）が 1
const LEVELS: [(f32, f32); 8] = [(12.0, 0.0), (6.0, 0.12), (0.0, 0.25), (-6.0, 0.38), (-12.0, 0.51), (-24.0, 0.7), (-48.0, 0.92), (-60.0, 1.0)];
/// 目盛りに書く数
pub const LEVEL_MARKS: [f32; 7] = [12.0, 6.0, 0.0, -6.0, -12.0, -24.0, -48.0];

/// 音量を、下が 0、上が 1 の位置に
pub fn level(db: f32) -> f32 {
    let down = LEVELS.windows(2).find(|two| db >= two[1].0).map_or(1.0, |two| two[0].1 + (two[0].0 - db) / (two[0].0 - two[1].0) * (two[1].1 - two[0].1));
    1.0 - down.clamp(0.0, 1.0)
}
/// 位置を音量に
pub fn level_of(t: f32) -> f32 {
    let down = 1.0 - t.clamp(0.0, 1.0);
    LEVELS.windows(2).find(|two| down <= two[1].1).map_or(-60.0, |two| two[0].0 - (down - two[0].1) / (two[1].1 - two[0].1) * (two[0].0 - two[1].0))
}
/// 音の大きさ（1 が 0 dB）を dB に
pub fn decibel(gain: f32) -> f32 {
    20.0 * gain.max(1.0e-6).log10()
}

impl Range {
    pub const fn new(min: f32, max: f32, usual: f32, show: Show) -> Self {
        range(min, max, usual, Curve::Straight, show)
    }
    pub const fn steps(min: f32, max: f32, usual: f32, step: f32, show: Show) -> Self {
        range(min, max, usual, Curve::Step(step), show)
    }
    pub const fn log(min: f32, max: f32, usual: f32, show: Show) -> Self {
        range(min, max, usual, Curve::Log, show)
    }
    pub const fn usual(self, usual: f32) -> Self {
        Range { usual, ..self }
    }
    pub fn clamp(&self, v: f32) -> f32 {
        if v.is_nan() { self.usual } else { v.clamp(self.min, self.max) }
    }
    /// 値を 0〜1 の位置に
    pub fn place(&self, v: f32) -> f32 {
        let v = self.clamp(v);
        match self.curve {
            Curve::Log => (v / self.min).ln() / (self.max / self.min).ln(),
            Curve::Level => level(v),
            _ => (v - self.min) / (self.max - self.min),
        }
    }
    /// 0〜1 の位置を値に
    pub fn at(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self.curve {
            Curve::Straight => self.min + (self.max - self.min) * t,
            Curve::Log => self.min * (self.max / self.min).powf(t),
            Curve::Level => level_of(t),
            Curve::Step(step) => self.clamp(self.min + ((self.max - self.min) * t / step).round() * step),
        }
    }
    /// 線が伸び始める位置。0 をまたぐ範囲なら 0 の所
    pub fn root(&self) -> f32 {
        if self.min < 0.0 && self.max > 0.0 && self.curve != Curve::Level { self.place(0.0) } else { 0.0 }
    }
    /// 矢印キー 1 回分だけ動かす
    pub fn nudge(&self, v: f32, by: f32, fine: bool) -> f32 {
        match self.curve {
            Curve::Step(step) => self.clamp(v + step * by),
            _ => self.at(self.place(v) + by * if fine { 0.001 } else { 0.01 }),
        }
    }
    pub fn text(&self, v: f32) -> String {
        let (text, unit) = self.parts(v);
        if unit.is_empty() || unit == "%" { text + unit } else { format!("{text} {unit}") }
    }
    /// 数と単位を分けて
    pub fn parts(&self, v: f32) -> (String, &'static str) {
        let (text, unit) = match self.show {
            Show::Plain(n, unit) => (number(v, n), unit),
            Show::Signed(n, unit) => {
                let text = number(v, n);
                (if v > 0.0 && text.bytes().any(|b| (b'1'..=b'9').contains(&b)) { format!("+{text}") } else { text }, unit)
            }
            Show::Hertz if v >= 999.5 => (number(v / 1000.0, 2), "kHz"),
            Show::Hertz => (number(v, if v < 100.0 { 1 } else { 0 }), "Hz"),
            Show::Time if v >= 0.9995 => (number(v, 2), "s"),
            Show::Time => (number(v * 1000.0, if v < 0.01 { 1 } else { 0 }), "ms"),
            Show::Pan => {
                let n = (v * 100.0).round() as i32;
                (if n == 0 { "C".into() } else { format!("{} {}", if n < 0 { "L" } else { "R" }, n.abs()) }, "")
            }
            Show::Percent => (number(v * 100.0, 0), "%"),
            Show::Note => (note(v.round() as i32), ""),
        };
        if self.curve == Curve::Level && v <= self.min { ("−∞".into(), unit) } else { (text, unit) }
    }
    /// 打った文字を値に。式（`120*2/3`）と、`k`・`ms`・`s`・`%`、`L 40`、`C4` も読む
    pub fn read(&self, text: &str) -> Option<f32> {
        let text = text.trim().replace('−', "-");
        let low = text.to_lowercase();
        if self.show == Show::Note
            && let Some(note) = note_of(&text)
        {
            return Some(self.clamp(note as f32));
        }
        if self.show == Show::Pan {
            let side = |c| low.strip_prefix(c).and_then(|rest: &str| rest.trim().parse::<f32>().ok());
            return if low == "c" { Some(0.0) } else { side('l').map(|v| -v).or(side('r')).or(sum(&low)).map(|v| self.clamp(v / 100.0)) };
        }
        let units: &[(&str, f32)] = match self.show {
            Show::Hertz => &[("khz", 1000.0), ("hz", 1.0), ("k", 1000.0)],
            Show::Time => &[("ms", 0.001), ("s", 1.0), ("", 0.001)],
            Show::Percent => &[("%", 0.01), ("", 0.01)],
            Show::Plain(_, unit) | Show::Signed(_, unit) => &[(unit, 1.0)],
            _ => &[],
        };
        let hit = units.iter().find_map(|(unit, by)| low.strip_suffix(&unit.to_lowercase()).map(|rest| (rest, *by)));
        let (rest, by) = hit.unwrap_or((&low, 1.0));
        sum(rest).map(|v| self.clamp(v * by)).map(|v| if let Curve::Step(_) = self.curve { self.at(self.place(v)) } else { v })
    }
}

/// 桁をそろえた数。マイナスは − にし、0 に符号を付けない
pub fn number(v: f32, n: usize) -> String {
    let text = format!("{v:.n$}");
    if text.bytes().any(|b| (b'1'..=b'9').contains(&b)) { text.replace('-', "−") } else { text.trim_start_matches('-').into() }
}

const NOTES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
/// MIDI の番号を音名に。60 が C4
pub fn note(n: i32) -> String {
    format!("{}{}", NOTES[n.rem_euclid(12) as usize], n.div_euclid(12) - 1)
}
pub fn note_of(text: &str) -> Option<i32> {
    let text = text.trim();
    let split = text.find(|c: char| c.is_ascii_digit() || c == '-')?;
    let (name, octave) = text.split_at(split);
    let i = NOTES.iter().position(|n| n.eq_ignore_ascii_case(name))? as i32;
    Some(i + (octave.parse::<i32>().ok()? + 1) * 12)
}

/// 足し算・引き算・掛け算・割り算・かっこ
pub fn sum(text: &str) -> Option<f32> {
    struct Read<'a>(&'a [u8]);
    impl Read<'_> {
        fn peek(&mut self) -> u8 {
            while let [b' ', rest @ ..] = self.0 {
                self.0 = rest;
            }
            self.0.first().copied().unwrap_or(0)
        }
        fn take(&mut self, c: u8) -> bool {
            let hit = self.peek() == c;
            if hit {
                self.0 = &self.0[1..];
            }
            hit
        }
        fn add(&mut self, deep: u32) -> Option<f32> {
            let mut v = self.times(deep)?;
            loop {
                if self.take(b'+') {
                    v += self.times(deep)?;
                } else if self.take(b'-') {
                    v -= self.times(deep)?;
                } else {
                    return Some(v);
                }
            }
        }
        fn times(&mut self, deep: u32) -> Option<f32> {
            let mut v = self.one(deep)?;
            loop {
                if self.take(b'*') {
                    v *= self.one(deep)?;
                } else if self.take(b'/') {
                    v /= self.one(deep)?;
                } else {
                    return Some(v);
                }
            }
        }
        fn one(&mut self, deep: u32) -> Option<f32> {
            if deep > 20 {
                return None;
            }
            if self.take(b'-') {
                return self.one(deep + 1).map(|v| -v);
            }
            if self.take(b'+') {
                return self.one(deep + 1);
            }
            if self.take(b'(') {
                let v = self.add(deep + 1)?;
                return self.take(b')').then_some(v);
            }
            self.peek();
            let long = self.0.iter().take_while(|b| b.is_ascii_digit() || **b == b'.').count();
            let v = std::str::from_utf8(&self.0[..long]).ok()?.parse().ok();
            self.0 = &self.0[long..];
            v
        }
    }
    let mut read = Read(text.as_bytes());
    let v = read.add(0)?;
    (read.peek() == 0 && v.is_finite()).then_some(v)
}
