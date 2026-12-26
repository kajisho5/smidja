//! 連続した値。細い線が動ける範囲、太い線が今の値。
//! どれも、引いて動かす、Shift で 8 分の 1、2 回押しで既定値、ホイール、矢印キー

use crate::base::prelude::*;
use crate::base::value::{LEVEL_MARKS, level};

impl Ui {
    /// 値を動かす共通の動き。`way` の向きへ `long` 画素で端から端まで。変わったら true
    pub fn move_value(&mut self, name: Word, hand: &Hand, range: &Range, v: &mut f32, way: Point, long: f32) -> bool {
        let before = *v;
        let fine = if hand.mods.shift { 0.125 } else { 1.0 };
        if hand.grab {
            // 段階のある値でも、細かい動きを捨てずに足していく
            let t = range.place(*v);
            self.part(name[0], |ui| ui.set_note("pull", t));
        }
        if hand.twice || hand.delete {
            *v = range.usual;
        } else if hand.moved {
            let t = self.part(name[0], |ui| {
                let t = (ui.note("pull") + (hand.by.x * way.x + hand.by.y * way.y) / long * fine).clamp(0.0, 1.0);
                ui.set_note("pull", t);
                t
            });
            *v = range.at(t);
            // 音量は 0 dB で軽く止まる
            if range.curve == Curve::Level && !hand.mods.shift && v.abs() < 0.35 {
                *v = 0.0;
            }
        }
        let step = hand.nudge.x - hand.nudge.y + hand.turn.x - hand.turn.y;
        if step != 0.0 {
            *v = range.nudge(*v, step, hand.mods.shift);
        }
        match hand.end {
            -1 => *v = range.min,
            1 => *v = range.max,
            _ => {}
        }
        if *v != before {
            self.change(name, Value::Number(f64::from(*v)));
        }
        self.value(range.text(*v));
        if hand.held && hand.far {
            self.cursor = Cursor::Ride;
        } else if hand.over {
            self.cursor = Cursor::Turn;
        }
        *v != before
    }
    /// 太い線が占める所（0〜1）
    pub fn stretch(&mut self, name: Word, range: &Range, v: f32) -> (f32, f32) {
        let (root, t) = (range.root(), range.place(v));
        let t = self.part(name[0], |ui| ui.ease("t", t, 0.03));
        let (a, b) = (root.min(t), root.max(t));
        if root > 0.0 { (a - 0.008, b + 0.008) } else { (0.0, b.max(0.012)) }
    }
    /// つまみ。名前は下、値はまんなか。`area` は 98×118 が標準
    pub fn knob(&mut self, name: Word, area: Area, range: &Range, v: &mut f32) -> bool {
        let hand = self.hand(name, area, Role::Dial);
        let moved = self.move_value(name, &hand, range, v, at(0.35, -1.0), 200.0);
        let r = (area.w() * 0.5 - 3.5).min((area.h() - 20.0) * 0.55);
        let mid = at(area.mid().x, area.y0 + r + 4.0);
        let (from, to) = self.stretch(name, range, *v);
        self.ring(mid, r, 0.0, 1.0, THIN, FAINT);
        self.ring(mid, r, from.max(0.0), to.min(1.0), if hand.held { 8.0 } else { 6.5 }, INK);
        let (text, unit) = range.parts(*v);
        let how = if r > 40.0 { VALUE } else { Type { size: 17.0, ..VALUE } };
        let long = wide(&text, how).max(1.0);
        let how = Type { size: how.size * (r * 1.55 / long).clamp(0.55, 1.0), ..how };
        self.text(text, at(mid.x, mid.y + how.size * if unit.is_empty() { 0.36 } else { 0.25 }), how, INK, Side::Middle);
        self.text(unit, at(mid.x, mid.y + how.size * 0.25 + 14.0), UNIT, SOFT, Side::Middle);
        self.fit(name, area.bottom(18.0).0, NAME, INK, Side::Middle);
        self.focus_mark(&hand, area.bottom(18.0).0);
        moved
    }
    /// 小型のつまみ。名前は下、値は触っている間だけ、名前の代わりに出す
    pub fn dial(&mut self, name: Word, area: Area, range: &Range, v: &mut f32) -> bool {
        let hand = self.hand(name, area, Role::Dial);
        let moved = self.move_value(name, &hand, range, v, at(0.35, -1.0), 160.0);
        let r = (area.w().min(area.h() - 18.0) * 0.5 - 2.5).max(6.0);
        let mid = at(area.mid().x, area.y0 + r + 2.5);
        let (from, to) = self.stretch(name, range, *v);
        self.ring(mid, r, 0.0, 1.0, THIN, FAINT);
        self.ring(mid, r, from.max(0.0), to.min(1.0), (r * 0.24).clamp(3.0, 5.0), INK);
        let turn = (range.place(*v) - 0.5) * 0.75;
        let (sin, cos) = (turn * std::f32::consts::TAU).sin_cos();
        self.line(at(mid.x + sin * r * 0.25, mid.y - cos * r * 0.25), at(mid.x + sin * r * 0.75, mid.y - cos * r * 0.75), 1.8, INK);
        let text = if hand.held || hand.focus { range.text(*v) } else { name.text(self.lang) };
        self.fit(text, area.bottom(15.0).0.inset(-4.0, 0.0), UNIT, if hand.held { INK } else { SOFT }, Side::Middle);
        self.focus_mark(&hand, area);
        moved
    }
    /// 横のスライダー
    pub fn slide(&mut self, name: Word, area: Area, range: &Range, v: &mut f32) -> bool {
        let hand = self.hand(name, area, Role::Dial);
        // 押した所へは飛ばない。音量が急に変わるのを防ぐ
        let moved = self.move_value(name, &hand, range, v, at(1.0, 0.0), area.w());
        let (from, to) = self.stretch(name, range, *v);
        let y = area.mid().y;
        self.line(at(area.x0, y), at(area.x1, y), THIN, FAINT);
        self.line(at(area.x0 + area.w() * from.max(0.0), y), at(area.x0 + area.w() * to.min(1.0), y), if hand.held { 8.0 } else { BOLD }, INK);
        self.focus_mark(&hand, area.grown(6.0));
        moved
    }
    /// 縦のスライダー
    pub fn rise(&mut self, name: Word, area: Area, range: &Range, v: &mut f32) -> bool {
        let hand = self.hand(name, area, Role::Dial);
        let moved = self.move_value(name, &hand, range, v, at(0.0, -1.0), area.h());
        let (from, to) = self.stretch(name, range, *v);
        let x = area.mid().x;
        self.line(at(x, area.y0), at(x, area.y1), THIN, FAINT);
        self.line(at(x, area.y1 - area.h() * to.min(1.0)), at(x, area.y1 - area.h() * from.max(0.0)), if hand.held { 8.0 } else { BOLD }, INK);
        self.focus_mark(&hand, area);
        moved
    }
    /// 縦のフェーダー。つかむ所は横の太い線
    pub fn fader(&mut self, name: Word, area: Area, range: &Range, v: &mut f32) -> bool {
        let hand = self.hand(name, area, Role::Dial);
        let moved = self.move_value(name, &hand, range, v, at(0.0, -1.0), area.h());
        let y = area.y1 - area.h() * self.part(name[0], |ui| ui.ease("t", range.place(*v), 0.02));
        let x = area.mid().x;
        self.line(at(x, area.y0), at(x, area.y1), THIN, FAINT);
        self.line(at(x, y), at(x, area.y1), BOLD, INK);
        let half = (area.w() * 0.5).min(18.0);
        let thick = if hand.held { 7.0 } else { 5.0 };
        self.block(Area { x0: x - half, x1: x + half, y0: (y - thick).max(area.y0 - 5.0), y1: (y + thick).min(area.y1 + 5.0) }, INK);
        self.focus_mark(&hand, area);
        moved
    }
    /// 音量の目盛り。`area` の高さは、隣のフェーダーやメーターと同じにする
    pub fn level_marks(&mut self, area: Area) {
        for db in LEVEL_MARKS {
            let y = area.y1 - area.h() * level(db);
            if area.h() < 130.0 && (db == 6.0 || db == -6.0) {
                continue;
            }
            let (text, shade) = (if db > 0.0 { format!("+{db}") } else { format!("{db}").replace('-', "−") }, if db == 0.0 { INK } else { SOFT });
            self.text(text, at(area.mid().x, y + 4.0), MARKS, shade, Side::Middle);
            if area.w() > 44.0 {
                for (a, b) in [(area.x0, area.x0 + 7.0), (area.x1 - 7.0, area.x1)] {
                    self.line(at(a, y), at(b, y), if db == 0.0 { 1.8 } else { 1.0 }, shade);
                }
            }
        }
    }
    /// 縦のメーター。1 本ごとの大きさは dB。0 dB を超えた所は朱
    pub fn meter(&mut self, area: Area, sound: &[f32]) {
        let thick = (area.w() / sound.len().max(1) as f32 * 0.62).clamp(2.0, 10.0);
        for (i, db) in sound.iter().enumerate() {
            let lane = area.column(i, sound.len(), 0.0).mid().x;
            let y = |db: f32| area.y1 - area.h() * level(db);
            self.line(at(lane, area.y0), at(lane, area.y1), THIN, FAINT);
            if *db > -60.0 {
                self.line(at(lane, y(db.min(0.0))), at(lane, area.y1), thick, INK);
            }
            if *db > 0.0 {
                self.line(at(lane, y(*db)), at(lane, y(0.0) - 2.0), thick, ALARM);
            }
        }
    }
    /// 音量の線の中を、今の音が走る。`sound` は 0〜1
    pub fn live(&mut self, name: Word, area: Area, range: &Range, v: &mut f32, sound: [f32; 2]) -> bool {
        let hand = self.hand(name, area, Role::Dial);
        let moved = self.move_value(name, &hand, range, v, at(1.0, 0.0), area.w());
        let (y, end) = (area.mid().y, area.x0 + area.w() * range.place(*v));
        self.line(at(area.x0, y), at(area.x1, y), THIN, FAINT);
        for (dy, sound) in [-3.0, 3.0].into_iter().zip(sound) {
            self.line(at(area.x0, y + dy), at(end, y + dy), 4.0, INK.times(0.22));
            self.line(at(area.x0, y + dy), at(area.x0 + (end - area.x0) * sound.clamp(0.0, 1.0), y + dy), 4.0, INK);
        }
        let high = (area.h() * 0.5).min(10.0);
        self.line(at(end, y - high), at(end, y + high), 3.0, INK);
        self.focus_mark(&hand, area.grown(6.0));
        moved
    }
    /// 数値。引く、ホイール、直接入力（Enter か 2 回押し）の 3 通り。計算式も読む
    pub fn number(&mut self, name: Word, area: Area, range: &Range, v: &mut f32) -> bool {
        self.number_as(name, area, range, v, NAME, Side::Left)
    }
    pub fn number_as(&mut self, name: Word, area: Area, range: &Range, v: &mut f32, how: Type, side: Side) -> bool {
        let hand = self.hand(name, area, Role::Dial);
        let before = *v;
        if self.typing != Some(hand.id) {
            let digit = match self.event() {
                Some(Event { input: Input::Key(Key::Char(c)), mods }) if hand.focus && !mods.main() && (c.is_ascii_digit() || "-.+(".contains(*c)) => Some(*c),
                _ => None,
            };
            if hand.twice || (hand.tap && !hand.done) || digit.is_some() {
                self.draft = digit.map_or_else(|| range.parts(*v).0, String::from);
                self.start_typing(hand.id, digit.is_none());
                if digit.is_some() {
                    self.tell(name[0], Act::Grab);
                    self.take();
                }
            } else {
                self.move_value(name, &hand, range, v, at(0.35, -1.0), 260.0);
            }
        }
        if self.typing == Some(hand.id) {
            let mut text = std::mem::take(&mut self.draft);
            let wrong = range.read(&text).is_none();
            let end = self.edit(hand.id, area.inset(2.0, 0.0), &mut text, how, side, wrong);
            if let Some(yes) = end {
                if yes && let Some(new) = range.read(&text) {
                    *v = new;
                    self.change(name, Value::Number(f64::from(*v)));
                }
                self.tell(name[0], if yes { Act::Done } else { Act::Cancel });
            }
            self.draft = text;
        } else {
            self.fit(range.text(*v), area.inset(2.0, 0.0), how, INK, side);
            self.line(at(area.x0, area.y1 - 1.5), at(area.x1, area.y1 - 1.5), if hand.held { 3.0 } else { 1.0 }, if hand.over || hand.held { INK } else { HINT });
        }
        self.value(range.text(*v));
        self.focus_mark(&hand, area.grown(4.0));
        *v != before
    }
}
