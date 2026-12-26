//! 時間の並び。物差し、グリッド、波形、音符の絵。位置は 64 ビットの小数の小節で持つ

use crate::base::prelude::*;

/// 画面に出している範囲。1 小節目が 1.0
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Time {
    pub from: f64,
    /// 見えている小節の数
    pub bars: f64,
    /// 1 小節の拍
    pub beats: u32,
}
impl Time {
    pub const fn new(from: f64, bars: f64) -> Self {
        Time { from, bars, beats: 4 }
    }
    pub fn x(&self, area: Area, bar: f64) -> f32 {
        area.x0 + ((bar - self.from) / self.bars * f64::from(area.w())) as f32
    }
    pub fn at(&self, area: Area, x: f32) -> f64 {
        self.from + f64::from((x - area.x0) / area.w()) * self.bars
    }
    /// 動かした画素の数を、小節に
    pub fn by(&self, area: Area, x: f32) -> f64 {
        f64::from(x / area.w()) * self.bars
    }
    /// `step` 小節ごとの線にそろえる
    pub fn snap(bar: f64, step: f64) -> f64 {
        if step > 0.0 { 1.0 + ((bar - 1.0) / step).round() * step } else { bar }
    }
    /// 線を引く間隔。狭すぎないように選ぶ
    pub fn step(&self, area: Area, least: f32) -> f64 {
        let one = f64::from(area.w()) / self.bars;
        let beat = 1.0 / f64::from(self.beats);
        [beat / 16.0, beat / 8.0, beat / 4.0, beat / 2.0, beat, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0].into_iter().find(|step| step * one >= f64::from(least)).unwrap_or(128.0)
    }
    /// 「小節.拍.細かさ」
    pub fn text(&self, bar: f64) -> String {
        let ticks = ((bar - 1.0) * f64::from(self.beats) * 960.0).round().max(0.0) as u64;
        let beats = ticks / 960;
        format!("{}.{}.{:02}", beats / u64::from(self.beats) + 1, beats % u64::from(self.beats) + 1, ticks % 960 / 10)
    }
    /// 見えている線の位置を、`step` ごとに
    pub fn each(&self, step: f64) -> impl Iterator<Item = f64> + use<> {
        let (from, to) = (self.from, self.from + self.bars);
        let first = ((from - 1.0) / step - 1.0e-9).ceil() as i64;
        (first..first + 4000).map(move |i| 1.0 + i as f64 * step).take_while(move |bar| *bar <= to + 1.0e-9)
    }
}

impl Ui {
    /// 小節の物差し
    pub fn ruler(&mut self, area: Area, time: &Time) {
        self.within(area, |ui| {
            let step = time.step(area, 9.0);
            let big = time.step(area, 44.0).max(step);
            for bar in time.each(step) {
                let x = time.x(area, bar);
                let main = ((bar - 1.0) / big - ((bar - 1.0) / big).round()).abs() < 1.0e-6;
                ui.line(at(x, area.y1 - if main { 14.0 } else { 5.0 }), at(x, area.y1), THIN, if main { FAINT } else { HINT });
                if main && x + 30.0 < area.x1 {
                    let text = time.text(bar);
                    let short = if big >= 1.0 { text.split('.').next().unwrap_or("").to_string() } else { text.rsplit_once('.').map_or(text.clone(), |two| two.0.into()) };
                    ui.text(short, at(x + 5.0, area.y1 - 5.0), MARKS, SOFT, Side::Left);
                }
            }
        });
        self.line(at(area.x0, area.y1), at(area.x1, area.y1), THIN, HINT);
    }
    /// 縦のグリッド。小節の頭だけ濃い
    pub fn grid(&mut self, area: Area, time: &Time) {
        for bar in time.each(time.step(area, 14.0)) {
            let x = time.x(area, bar);
            let main = (bar - bar.round()).abs() < 1.0e-6;
            self.line(at(x, area.y0), at(x, area.y1), 1.0, if main { INK.times(0.22) } else { INK.times(0.09) });
        }
    }
    /// 再生位置。物差しの上に三角、下へ線
    pub fn head(&mut self, area: Area, time: &Time, bar: f64, shade: Shade) {
        let x = time.x(area, bar);
        if x >= area.x0 - 0.5 && x <= area.x1 + 0.5 {
            let x = x.clamp(area.x0 + 1.0, area.x1 - 1.0);
            self.line(at(x, area.y0), at(x, area.y1), 2.0, shade);
            let half = 7.0_f32.min(x - area.x0 + 1.0).min(area.x1 - x + 1.0);
            self.fill([at(x - half, area.y0), at(x + half, area.y0), at(x, area.y0 + 9.0)], shade);
        }
    }
    /// 波形。`high(t)` は、`area` の左端 0〜右端 1 の所の大きさ（0〜1）。`thin` はミュート中
    pub fn wave(&mut self, area: Area, thin: bool, shade: Shade, high: impl Fn(f32) -> f32) {
        let step = if area.h() < 30.0 { 3.0 } else { 4.0 };
        let (mid, half) = (area.mid().y, area.h() * 0.46);
        let seen = self.seen();
        let from = ((seen.x0.max(area.x0) - area.x0) / step).floor().max(0.0) as usize;
        let to = ((seen.x1.min(area.x1) - area.x0) / step).ceil().max(0.0) as usize;
        for i in from..to {
            let x = area.x0 + (i as f32 + 0.5) * step;
            if x < area.x1 - 1.0 {
                let h = (high((x - area.x0) / area.w()).clamp(0.0, 1.0) * half).max(0.8);
                self.line(at(x, mid - h), at(x, mid + h), if thin { 1.0 } else { step * 0.5 }, shade);
            }
        }
    }
    /// 音符の小さな絵。`from` と `long` は 16 分音符
    pub fn notes(&mut self, area: Area, notes: &[song::Note], from: f32, long: f32, thin: bool) {
        let (low, high) = notes.iter().fold((127, 0), |(a, b), note| (a.min(note.pitch), b.max(note.pitch)));
        let rows = (high - low).max(8) as f32 + 1.0;
        self.within(area, |ui| {
            for note in notes {
                let (x0, x1) = (area.x0 + (note.from - from) / long * area.w(), area.x0 + (note.from + note.long - from) / long * area.w());
                let y = area.y1 - ((note.pitch - low) as f32 + 0.5) / rows * area.h();
                ui.line(at(x0, y), at(x1.max(x0 + 2.0) - 0.5, y), if thin { 1.0 } else { (area.h() / rows * 0.8).clamp(2.0, 5.0) }, INK.times(if thin { 0.5 } else { 0.55 + 0.45 * note.power }));
            }
        });
    }
}
