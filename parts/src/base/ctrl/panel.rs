//! 開いて選ぶ欄、メニュー、設定の並び、ダイアログ、吹き出し

use crate::base::prelude::*;

/// メニューの 1 行
#[derive(Clone, Debug, PartialEq)]
pub struct MenuItem {
    pub name: Word,
    pub key: &'static str,
    pub on: Option<bool>,
    pub off: bool,
    /// この行の上に区切り線を引く
    pub line: bool,
    pub more: Vec<MenuItem>,
}
impl MenuItem {
    pub fn new(name: Word) -> Self {
        MenuItem { name, key: "", on: None, off: false, line: false, more: Vec::new() }
    }
    pub fn key(self, key: &'static str) -> Self {
        MenuItem { key, ..self }
    }
    pub fn on(self, on: bool) -> Self {
        MenuItem { on: Some(on), ..self }
    }
    pub fn off(self) -> Self {
        MenuItem { off: true, ..self }
    }
    pub fn line(self) -> Self {
        MenuItem { line: true, ..self }
    }
    pub fn more(self, more: Vec<MenuItem>) -> Self {
        MenuItem { more, ..self }
    }
}

/// 設定の並びの 1 行。値ごと持つ
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Head(Word),
    Pick(Word, &'static [Word], usize),
    /// 並べて見せる選択。2〜4 個のとき
    Choice(Word, &'static [Word], usize),
    On(Word, bool),
    Slide(Word, Range, f32),
    Number(Word, Range, f32),
    Text(Word, String),
    /// 変えられない値
    Show(Word, String),
    /// 説明の文
    Note(Word),
    Press(Word),
}

const ROW: f32 = 26.0;

impl Ui {
    /// 浮いた面の地。影は使わず、枠で分ける
    pub fn sheet(&mut self, area: Area) {
        self.block(area, GROUND);
        self.block(area, INK.times(0.05));
        self.frame(area, THIN, FAINT);
    }
    /// 開いて選ぶ欄。変わったら true
    pub fn pick(&mut self, name: Word, area: Area, items: &[Word], pick: &mut usize) -> bool {
        let lang = self.lang;
        let words: Vec<String> = items.iter().map(|word| word.text(lang)).collect();
        self.pick_text(name, area, &words, pick)
    }
    pub fn pick_text(&mut self, name: Word, area: Area, items: &[String], pick: &mut usize) -> bool {
        let hand = self.hand(name, area, Role::Drag);
        let before = *pick;
        let now = items.get(*pick).cloned().unwrap_or_default();
        self.value(now.as_str());
        let mut open = self.part(name[0], |ui| ui.note("open")) > 0.5;
        if hand.tap {
            open = true;
        }
        let step = hand.nudge.y + hand.nudge.x;
        if step != 0.0 && !items.is_empty() {
            *pick = (*pick as f32 + step).clamp(0.0, items.len() as f32 - 1.0) as usize;
            self.change(name, Value::Pick(*pick));
        }
        self.fit(now, area.right(18.0).1, NAME, INK, Side::Left);
        self.sign(Sign::Down, at(area.x1 - 8.0, area.mid().y), 4.0, if hand.over { INK } else { SOFT });
        self.line(at(area.x0, area.y1 - 1.5), at(area.x1, area.y1 - 1.5), if open { 3.0 } else { 1.0 }, if open { INK } else { HINT });
        self.focus_mark(&hand, area.grown(5.0));
        if open {
            let picked = self.part(name[0], |ui| {
                let list: Vec<MenuItem> = items.iter().map(|_| MenuItem::new(["Item", "項目"])).collect();
                ui.popup(at(area.x0 - 8.0, area.y1 + 2.0), area.w() + 16.0, &list, Some((items, *pick)))
            });
            match picked {
                Some(Some(i)) => {
                    *pick = i;
                    self.change(name, Value::Pick(i));
                    open = false;
                }
                Some(None) => open = false,
                None => {}
            }
        }
        self.part(name[0], |ui| ui.set_note("open", f32::from(open)));
        *pick != before
    }
    /// メニューを `from` に開く。`Some(Some(i))` は選んだ、`Some(None)` は閉じた。
    /// 深い階層は、`MenuItem::more` の番号を 100 倍して足した数で返す（2 番目の中の 3 番目 → 1 + 100 × 3）
    pub fn menu(&mut self, from: Point, items: &[MenuItem]) -> Option<Option<usize>> {
        self.popup(from, 0.0, items, None)
    }
    fn popup(&mut self, from: Point, least: f32, items: &[MenuItem], words: Option<(&[String], usize)>) -> Option<Option<usize>> {
        let lang = self.lang;
        let text = |i: usize| words.map_or_else(|| items[i].name.text(lang), |(words, _)| words[i].clone());
        let long = (0..items.len()).map(|i| wide(&text(i), PLAIN) + if items[i].key.is_empty() { 0.0 } else { wide(items[i].key, UNIT) + 24.0 }).fold(0.0, f32::max);
        let left = if items.iter().any(|item| item.on.is_some()) { 26.0 } else { 12.0 };
        let right = if items.iter().any(|item| !item.more.is_empty()) { 28.0 } else { 12.0 };
        let long = (long + left + right).max(least).max(80.0);
        let gaps = items.iter().filter(|item| item.line).count() as f32 * 9.0;
        let high = ROW * items.len() as f32 + gaps + 8.0;
        let whole = self.whole();
        let shown = high.min(whole.h() - 4.0);
        let x = from.x.min(whole.x1 - long - 2.0).max(whole.x0 + 2.0);
        let y = from.y.min(whole.y1 - shown - 2.0).max(whole.y0 + 2.0);
        let area = Area::of(x, y, long, shown);
        let mut out = None;
        self.above(|ui| {
            if ui.hand(["Close menu", "メニューを閉じる"], whole, Role::Shut).grab || ui.hit(Key::Escape) {
                out = Some(None);
            }
            ui.sheet(area);
            let hover = ui.note("sub") as usize;
            let mut spots = Vec::new();
            let mut sub_open = None;
            ui.scroll(["Menu", "メニュー"], area.inset(0.0, 1.0), (long, high - 2.0), |ui| {
                let mut y = 3.0;
                for (i, item) in items.iter().enumerate() {
                    if item.line {
                        ui.line(at(10.0, y + 4.0), at(long - 10.0, y + 4.0), 1.0, HINT);
                        y += 9.0;
                    }
                    let row = Area::of(0.0, y, long, ROW);
                    y += ROW;
                    spots.push(row);
                    ui.scope(i, |ui| {
                        ui.off(item.off, |ui| {
                            let hand = ui.hand(["Item", "項目"], row.inset(1.0, 0.0), Role::Press);
                            ui.value(text(i));
                            let now = words.is_some_and(|(_, now)| now == i);
                            let lit = (hand.over || hand.focus || hover == i + 1) && !item.off;
                            if lit {
                                ui.block(row.inset(1.0, 0.0), INK);
                            } else if now {
                                ui.block(row.inset(1.0, 0.0), INK.times(0.13));
                            }
                            let (ink, soft) = if lit { (GROUND, GROUND) } else { (INK, SOFT) };
                            if item.on == Some(true) {
                                ui.sign(Sign::Done, at(14.0, row.mid().y), 4.5, ink);
                            }
                            let key = if item.key.is_empty() { 0.0 } else { wide(item.key, UNIT) + 8.0 };
                            ui.fit(text(i), Area { x0: left, x1: long - right - key, ..row }, PLAIN, ink, Side::Left);
                            ui.fit(item.key, Area { x0: long - right - key, x1: long - right, ..row }, UNIT, soft, Side::Right);
                            if !item.more.is_empty() {
                                ui.sign(Sign::Right, at(long - 14.0, row.mid().y), 4.0, ink);
                            }
                            if hand.tap && item.more.is_empty() {
                                out = Some(Some(i));
                            }
                            if hand.tap && !item.more.is_empty() {
                                sub_open = Some(i + 1);
                            }
                        });
                    });
                }
            });
            if let Some(i) = sub_open {
                ui.set_note("sub", i as f32);
            }
            let sub = ui.note("sub") as usize;
            if sub > 0 && sub <= items.len() && !items[sub - 1].more.is_empty() {
                let row = spots[sub - 1];
                let picked = ui.part("sub menu", |ui| ui.popup(at(area.x1 - 4.0, area.y0 + row.y0 - 3.0), 0.0, &items[sub - 1].more, None));
                match picked {
                    Some(Some(j)) => out = Some(Some(sub - 1 + 100 * (j + 1))),
                    Some(None) => {
                        ui.set_note("sub", 0.0);
                        out = None;
                    }
                    None => {}
                }
            }
        });
        if out.is_some() {
            self.above(|ui| ui.set_note("sub", 0.0));
        }
        out
    }
    /// 設定の並び。名前は左、操作は右。使った高さを返す。`press` には押した行の番号が入る
    pub fn form(&mut self, area: Area, items: &mut [Item], press: &mut Option<usize>) -> f32 {
        let split = (area.w() * 0.42).min(180.0);
        let mut y = area.y0;
        let row = |y: f32, high: f32| Area { y0: y, y1: y + high, ..area };
        for (i, item) in items.iter_mut().enumerate() {
            let one = row(y, LINE + 4.0);
            let (left, right) = one.left(split);
            let (left, right) = (left.right(8.0).1, right.inset(0.0, 3.0));
            self.scope(i, |ui| {
                let mut used = LINE + 4.0;
                match item {
                    Item::Head(name) => {
                        if i > 0 {
                            y += 10.0;
                        }
                        ui.fit(*name, row(y, 26.0), TITLE, INK, Side::Left);
                        used = 32.0;
                    }
                    Item::Pick(name, items, pick) => {
                        ui.label(*name, left);
                        ui.pick(*name, right, items, pick);
                    }
                    Item::Choice(name, items, pick) => {
                        ui.label(*name, left);
                        ui.choice(*name, right, items, pick);
                    }
                    Item::On(name, on) => {
                        ui.label(*name, one.right(34.0).1);
                        ui.switch(*name, one.right(28.0).0, on);
                    }
                    Item::Slide(name, range, v) => {
                        ui.label(*name, left);
                        let (number, line) = right.right(66.0);
                        ui.slide(*name, line.right(10.0).1, range, v);
                        ui.fit(range.text(*v), number, UNIT, INK, Side::Right);
                    }
                    Item::Number(name, range, v) => {
                        ui.label(*name, left);
                        ui.number(*name, right.left(110.0).0, range, v);
                    }
                    Item::Text(name, text) => {
                        ui.label(*name, left);
                        ui.field(*name, right, text, ["None", "なし"]);
                    }
                    Item::Show(name, text) => {
                        ui.label(*name, left);
                        ui.fit(text.as_str(), right, PLAIN, SOFT, Side::Left);
                    }
                    Item::Note(text) => used = ui.lines(*text, one, UNIT, SOFT) + 10.0,
                    Item::Press(name) => {
                        let long = (wide(&name.text(ui.lang), NAME) + 28.0).min(area.w());
                        if ui.push(*name, one.left(long).0.inset(0.0, 1.0), *name) {
                            *press = Some(i);
                        }
                        used = LINE + 8.0;
                    }
                }
                y += used;
            });
        }
        y - area.y0
    }
    /// ダイアログ。`area` いっぱいに、題・中身・ボタンを置く。最後のボタンが主な操作で、Enter で押せる。
    /// 押したボタンの番号を返す。Esc は 0 番目（取りやめ）
    pub fn dialog(&mut self, title: Word, area: Area, buttons: &[Word], draw: impl FnOnce(&mut Ui, Area)) -> Option<usize> {
        self.sheet(area);
        self.fit(title, area.top(52.0).0.inset(24.0, 0.0), TITLE, INK, Side::Left);
        let (foot, body) = area.top(52.0).1.bottom(if buttons.is_empty() { 16.0 } else { 62.0 });
        draw(self, body.inset(24.0, 2.0));
        let mut x = foot.x1 - 24.0;
        let mut out = None;
        self.part("buttons", |ui| {
            for (i, name) in buttons.iter().enumerate().rev() {
                let long = (wide(&name.text(ui.lang), NAME) + 32.0).max(84.0);
                let one = Area { x0: x - long, x1: x, y0: foot.y0 + 14.0, y1: foot.y0 + 44.0 };
                x -= long + 10.0;
                let last = i + 1 == buttons.len();
                if if last { ui.main(*name, one, *name) } else { ui.push(*name, one, *name) } {
                    out = Some(i);
                }
            }
        });
        if out.is_none() && !buttons.is_empty() && self.hit(Key::Escape) {
            self.tell(buttons[0][0], Act::Press);
            out = Some(0);
        }
        out
    }
    /// 吹き出し。`p` の下に出す
    pub fn tip(&mut self, text: impl Text, p: Point) {
        let text = text.text(self.lang);
        let long = wide(&text, UNIT) + 16.0;
        self.above(|ui| {
            let whole = ui.whole();
            let x = (p.x - long * 0.5).min(whole.x1 - long - 1.0).max(whole.x0 + 1.0);
            let y = p.y.min(whole.y1 - 25.0).max(whole.y0 + 1.0);
            let area = Area::of(x, y, long, 24.0);
            ui.block(area, INK);
            ui.fit(text, area, UNIT, GROUND, Side::Middle);
        });
    }
    /// 進み具合。`None` はどこまで進んだか分からないとき
    pub fn progress(&mut self, area: Area, t: Option<f32>) {
        let y = area.mid().y;
        self.line(at(area.x0, y), at(area.x1, y), THIN, FAINT);
        let (a, b) = match t {
            Some(t) => (0.0, t.clamp(0.0, 1.0)),
            None => {
                let s = (self.time * 0.6).rem_euclid(1.0) as f32;
                ((s * 1.3 - 0.3).max(0.0), (s * 1.3).min(1.0))
            }
        };
        self.line(at(area.x0 + area.w() * a, y), at(area.x0 + area.w() * b, y), BOLD, INK);
    }
}
