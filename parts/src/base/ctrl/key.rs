//! 押す物と、選ぶ物。オフは下の線だけ、オンは線が太くなって面になる

use crate::base::prelude::*;

/// ボタンに出す物
#[derive(Clone, Debug, PartialEq)]
pub enum Face {
    Sign(Sign),
    Text(String, String),
}
impl From<Sign> for Face {
    fn from(sign: Sign) -> Self {
        Face::Sign(sign)
    }
}
impl From<Word> for Face {
    fn from(word: Word) -> Self {
        Face::Text(word[0].into(), word[1].into())
    }
}
impl From<&str> for Face {
    fn from(text: &str) -> Self {
        Face::Text(text.into(), text.into())
    }
}
impl From<String> for Face {
    fn from(text: String) -> Self {
        Face::Text(text.clone(), text)
    }
}

impl Ui {
    fn face(&mut self, area: Area, face: &Face, shade: Shade) {
        match face {
            Face::Sign(sign) => self.sign(*sign, area.mid(), (area.h() * 0.24).min(area.w() * 0.3).min(14.0), shade),
            Face::Text(en, ja) => {
                let text = if self.lang == Lang::En { en } else { ja };
                let how = if text.chars().count() == 1 {
                    Type { size: (area.h() * 0.38).clamp(12.0, 18.0), weight: 580.0, gap: 0.0 }
                } else {
                    Type { size: if area.h() < 24.0 { 12.0 } else { 14.0 }, ..NAME }
                };
                self.fit(text.as_str(), area.inset(4.0, 0.0), how, shade, Side::Middle);
            }
        }
    }
    /// 下の線が `lit`（0〜1）だけ伸びて面になる。重なった所の文字は地の色
    pub fn poured(&mut self, area: Area, lit: f32, ink: Shade, draw: impl Fn(&mut Ui, Shade)) {
        let line = (area.h() * 0.08).clamp(2.0, 3.5);
        let y = (area.y1 - line - (area.h() - line) * lit).clamp(area.y0, area.y1 - 1.0);
        let fill = Area { y0: y, ..area };
        if lit < 0.98 {
            self.within(Area { y1: y, ..area }, |ui| draw(ui, INK));
        }
        self.block(fill, ink);
        if lit > 0.02 {
            self.within(fill, |ui| draw(ui, GROUND));
        }
    }
    /// 入り切りするボタン。オンにすると線が面になる。変わったら true
    pub fn key(&mut self, name: Word, area: Area, face: impl Into<Face>, on: &mut bool) -> bool {
        self.key_in(name, area, face, on, INK)
    }
    /// 録音と録音待機。オンが朱になる
    pub fn key_alarm(&mut self, name: Word, area: Area, face: impl Into<Face>, on: &mut bool) -> bool {
        self.key_in(name, area, face, on, ALARM)
    }
    fn key_in(&mut self, name: Word, area: Area, face: impl Into<Face>, on: &mut bool, ink: Shade) -> bool {
        let hand = self.hand(name, area, Role::Toggle);
        if hand.tap {
            *on ^= true;
            self.change(name, Value::On(*on));
        }
        self.value(if *on { ["on", "オン"] } else { ["off", "オフ"] });
        let goal = match (*on, hand.held && hand.over) {
            (true, false) => 1.0,
            (true, true) => 0.9,
            (false, true) => 0.16,
            (false, false) => 0.0,
        };
        let lit = self.swing(name[0], goal);
        let face = face.into();
        self.poured(area, lit, ink, |ui, shade| ui.face(area, &face, shade));
        self.focus_mark(&hand, area.grown(5.0));
        hand.tap
    }
    /// 押すと 1 回だけ効くボタン。押したら true
    pub fn push(&mut self, name: Word, area: Area, face: impl Into<Face>) -> bool {
        self.push_hand(name, area, face).tap
    }
    pub fn push_hand(&mut self, name: Word, area: Area, face: impl Into<Face>) -> Hand {
        let hand = self.hand(name, area, Role::Press);
        let lit = self.swing(name[0], if hand.held && hand.over { 1.0 } else { 0.0 });
        let face = face.into();
        self.poured(area, lit, INK, |ui, shade| ui.face(area, &face, shade));
        self.focus_mark(&hand, area.grown(5.0));
        hand
    }
    /// 主なボタン。最初から面になっている
    pub fn main(&mut self, name: Word, area: Area, face: impl Into<Face>) -> bool {
        let hand = self.hand(name, area, Role::Press);
        let down = self.ease(name[0], if hand.held && hand.over { 0.75 } else { 1.0 }, 0.02);
        let face = face.into();
        self.block(area, INK.times(down));
        self.face(area, &face, GROUND);
        self.focus_mark(&hand, area.grown(5.0));
        hand.tap
    }
    /// 線のない小さな記号のボタン。並べ替え、閉じる、開くなど
    pub fn mini(&mut self, name: Word, area: Area, sign: Sign) -> bool {
        let hand = self.hand(name, area, Role::Press);
        let shade = if hand.held {
            INK
        } else if hand.over || hand.focus {
            INK.times(0.85)
        } else {
            SOFT
        };
        self.sign(sign, area.mid(), area.w().min(area.h()) * 0.25, shade);
        self.focus_mark(&hand, area);
        hand.tap
    }
    /// 左右に並べた言葉から 1 つ選ぶ。選んだ物の下が太い。言葉の幅に合わせて並べる
    pub fn choice(&mut self, name: Word, area: Area, items: &[Word], pick: &mut usize) -> bool {
        let words: Vec<String> = items.iter().map(|word| word.text(self.lang)).collect();
        let long: f32 = words.iter().map(|word| wide(word, NAME)).sum();
        let gap = ((area.w() - long) / items.len().max(1) as f32).max(4.0);
        let mut x = area.x0;
        let places: Vec<(f32, f32)> = words
            .iter()
            .map(|word| {
                let from = x;
                x += wide(word, NAME) + gap;
                (from, x)
            })
            .collect();
        let hand = self.hand(name, area, Role::Drag);
        let before = *pick;
        if hand.grab
            && let Some(i) = places.iter().position(|place| hand.at.x < place.1)
        {
            *pick = i;
        }
        let step = hand.nudge.x + hand.nudge.y;
        if step != 0.0 {
            *pick = (*pick as f32 + step).clamp(0.0, items.len().max(1) as f32 - 1.0) as usize;
        }
        match hand.end {
            -1 => *pick = 0,
            1 => *pick = items.len().saturating_sub(1),
            _ => {}
        }
        if hand.tap && !hand.done {
            *pick = (*pick + 1) % items.len().max(1); // Enter は次へ
        }
        if *pick != before {
            self.change(name, Value::Pick(*pick));
        }
        self.value(words.get(*pick).cloned().unwrap_or_default());
        let y = area.y1 - 2.5;
        self.line(at(area.x0, y), at(area.x1, y), THIN, FAINT);
        for (i, (word, place)) in words.iter().zip(&places).enumerate() {
            let shade = if i == *pick { INK } else { SOFT };
            self.fit(word.as_str(), Area { x0: place.0, x1: area.x1.min(place.1), y1: area.y1 - 5.0, ..area }, NAME, shade, Side::Left);
        }
        if let (Some(place), Some(word)) = (places.get(*pick), words.get(*pick)) {
            let from = self.part(name[0], |ui| ui.ease("from", place.0, 0.035));
            let to = self.part(name[0], |ui| ui.ease("to", place.0 + wide(word, NAME), 0.028));
            self.line(at(from.min(to), y), at(to.max(from), y), 5.0, INK);
        }
        self.focus_mark(&hand, area.grown(5.0));
        *pick != before
    }
    /// 小さな入り切り。細い線が動ける範囲、太い線が今の値
    pub fn switch(&mut self, name: Word, area: Area, on: &mut bool) -> bool {
        let hand = self.hand(name, area, Role::Toggle);
        if hand.tap {
            *on ^= true;
            self.change(name, Value::On(*on));
        }
        self.value(if *on { ["on", "オン"] } else { ["off", "オフ"] });
        let (x, y, long) = (area.mid().x - 12.0, area.mid().y, 24.0);
        let to = self.ease(name[0], if *on { 1.0 } else { 0.22 }, if *on { 0.028 } else { 0.05 });
        self.line(at(x, y), at(x + long, y), THIN, FAINT);
        self.line(at(x, y), at(x + long * to, y), if hand.held { 8.0 } else { 6.5 }, INK);
        self.focus_mark(&hand, area.grown(3.0));
        hand.tap
    }
    /// 印を付ける四角。`some` は一部だけ付いている
    pub fn check(&mut self, name: Word, area: Area, on: &mut bool, some: bool) -> bool {
        let hand = self.hand(name, area, Role::Toggle);
        if hand.tap {
            *on = some || !*on;
            self.change(name, Value::On(*on));
        }
        let some = some && !hand.tap;
        self.value(if some {
            ["mixed", "一部"]
        } else if *on {
            ["on", "オン"]
        } else {
            ["off", "オフ"]
        });
        let r#box = area.center(15.0, 15.0);
        let lit = self.ease(name[0], if *on && !some { 1.0 } else { 0.0 }, 0.03);
        self.frame(r#box, 1.5, if hand.over { INK } else { SOFT });
        self.block(r#box.center(15.0 * lit, 15.0 * lit), INK);
        if *on && !some && lit > 0.5 {
            self.sign(Sign::Done, r#box.mid(), 4.6, GROUND);
        }
        if some {
            self.block(r#box.center(8.0, 2.5), INK);
        }
        self.focus_mark(&hand, area.grown(3.0));
        hand.tap
    }
    /// 1 つだけ選ぶ丸と、その名前。押したら true
    pub fn radio(&mut self, name: Word, area: Area, on: bool) -> bool {
        let hand = self.hand(name, area, Role::Press);
        self.value(if on { ["chosen", "選択中"] } else { ["", ""] });
        let r = self.ease(name[0], if on { 4.0 } else { 0.0 }, 0.03);
        let mid = at(area.x0 + 9.0, area.mid().y);
        self.arc(mid, 7.0, 0.0, 1.0, 1.5, if hand.over || on { INK } else { SOFT });
        self.dot(mid, r, INK);
        self.fit(name, area.left(24.0).1, NAME, if on { INK } else { SOFT }, Side::Left);
        self.focus_mark(&hand, area.grown(3.0));
        hand.tap
    }
    /// 名前。左にそろえて、高さのまんなかに置く
    pub fn label(&mut self, text: impl Text, area: Area) {
        self.fit(text, area, NAME, INK, Side::Left);
    }
    /// 補足
    pub fn small(&mut self, text: impl Text, area: Area, side: Side) {
        self.fit(text, area, UNIT, SOFT, side);
    }
}
