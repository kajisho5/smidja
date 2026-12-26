//! 文字を打つ欄（FD-08 の文字、FD-09 の日本語入力）

use crate::base::prelude::*;

/// 文字の数え方での場所を、文字列の中の場所に
fn byte(text: &str, i: usize) -> usize {
    text.char_indices().nth(i).map_or(text.len(), |(at, _)| at)
}

impl Ui {
    /// 打ち始める。`all` なら全部を選んだ状態から
    pub fn start_typing(&mut self, id: u64, all: bool) {
        self.old = self.draft.clone();
        self.typing = Some(id);
        self.compose.clear();
        let n = self.draft.chars().count();
        self.part("typing", |ui| {
            ui.set_note("caret", n as f32);
            ui.set_note("from", if all { 0.0 } else { n as f32 });
        });
    }
    /// 1 行の文字の欄。変わったら true。`hint` は空のときに出す
    pub fn field(&mut self, name: Word, area: Area, text: &mut String, hint: Word) -> bool {
        let hand = self.hand(name, area, Role::Field);
        let before = text.clone();
        if hand.over {
            self.cursor = Cursor::Text;
        }
        let key = hand.focus && matches!(self.event(), Some(Event { input: Input::Key(Key::Enter | Key::Char(_)) | Input::Compose(_) | Input::Text(_), .. }));
        if self.typing != Some(hand.id) && (hand.grab || key) {
            self.draft = text.clone();
            self.start_typing(hand.id, key || hand.twice);
            self.tell(name[0], Act::Grab);
            if matches!(self.event(), Some(Event { input: Input::Key(Key::Enter), .. })) {
                self.take();
            }
        }
        if self.typing == Some(hand.id) {
            if hand.grab && !hand.twice {
                let i = near(text, NAME, hand.at.x - area.x0 - 4.0) as f32;
                self.part("typing", |ui| {
                    ui.set_note("caret", i);
                    ui.set_note("from", i);
                });
            } else if hand.moved {
                let i = near(text, NAME, hand.at.x - area.x0 - 4.0) as f32;
                self.part("typing", |ui| ui.set_note("caret", i));
            }
            let end = self.edit(hand.id, area.inset(4.0, 0.0), text, NAME, Side::Left, false);
            if *text != before && end != Some(false) {
                self.change(name, Value::Text(text.clone()));
            }
            if let Some(yes) = end {
                self.tell(name[0], if yes { Act::Done } else { Act::Cancel });
            }
        } else {
            if text.is_empty() {
                self.fit(hint, area.inset(4.0, 0.0), PLAIN, SOFT, Side::Left);
            } else {
                self.fit(text.as_str(), area.inset(4.0, 0.0), NAME, INK, Side::Left);
            }
            self.line(at(area.x0, area.y1 - 1.0), at(area.x1, area.y1 - 1.0), 1.2, if hand.over { INK } else { FAINT });
        }
        self.value(text.as_str());
        self.focus_mark(&hand, area.grown(4.0));
        *text != before
    }
    /// 打っている間の動き。Enter で `Some(true)`、Esc で元に戻して `Some(false)`
    pub(crate) fn edit(&mut self, id: u64, area: Area, text: &mut String, how: Type, side: Side, wrong: bool) -> Option<bool> {
        let (caret, from) = self.part("typing", |ui| (ui.note("caret") as usize, ui.note("from") as usize));
        let count = text.chars().count();
        let (mut caret, mut from) = (caret.min(count), from.min(count));
        let mut end = None;
        let event = if self.hot == Some(id) { self.event().cloned() } else { None };
        let cut = |text: &mut String, caret: &mut usize, from: &mut usize| {
            let (a, b) = (*caret.min(from), *caret.max(from));
            text.replace_range(byte(text, a)..byte(text, b), "");
            (*caret, *from) = (a, a);
            a != b
        };
        let put = |text: &mut String, caret: &mut usize, from: &mut usize, new: &str| {
            cut(text, caret, from);
            let new: String = new.chars().filter(|c| !c.is_control()).collect();
            text.insert_str(byte(text, *caret), &new);
            *caret += new.chars().count();
            *from = *caret;
        };
        if let Some(Event { input, mods }) = event {
            let mut used = true;
            match input {
                Input::Compose(part) => self.compose = part,
                Input::Text(new) => {
                    self.compose.clear();
                    put(text, &mut caret, &mut from, &new);
                }
                // 変換中のキーは、変換のもの。部品の決定は動かない（FD-09）
                Input::Key(_) if !self.compose.is_empty() => {}
                Input::Key(key) => match key {
                    Key::Enter => end = Some(true),
                    Key::Tab => {
                        end = Some(true);
                        used = false;
                    }
                    Key::Escape => {
                        *text = self.old.clone();
                        end = Some(false);
                    }
                    Key::Left | Key::Right | Key::Home | Key::End => {
                        let (a, b) = (caret.min(from), caret.max(from));
                        caret = match key {
                            Key::Left if a != b && !mods.shift => a,
                            Key::Right if a != b && !mods.shift => b,
                            Key::Left => caret.saturating_sub(1),
                            Key::Right => (caret + 1).min(count),
                            Key::Home => 0,
                            _ => count,
                        };
                        if !mods.shift {
                            from = caret;
                        }
                    }
                    Key::Backspace | Key::Delete => {
                        if !cut(text, &mut caret, &mut from) {
                            if key == Key::Backspace {
                                caret = caret.saturating_sub(1);
                            } else {
                                from = (from + 1).min(count);
                            }
                            cut(text, &mut caret, &mut from);
                        }
                    }
                    Key::Char(c) if mods.main() => {
                        let chosen = text[byte(text, caret.min(from))..byte(text, caret.max(from))].to_string();
                        match c.to_ascii_lowercase() {
                            'a' => (from, caret) = (0, count),
                            'c' | 'x' if !chosen.is_empty() => {
                                self.board = Some(Load::new("text", chosen, 0));
                                if c.eq_ignore_ascii_case(&'x') {
                                    cut(text, &mut caret, &mut from);
                                }
                            }
                            'v' => {
                                if let Some(load) = self.board.clone().filter(|load| load.kind == "text") {
                                    put(text, &mut caret, &mut from, &load.what);
                                }
                            }
                            _ => used = false,
                        }
                    }
                    Key::Char(c) => put(text, &mut caret, &mut from, &c.to_string()),
                    Key::Up | Key::Down => {}
                },
                _ => used = false,
            }
            if used {
                self.take();
            }
        }
        self.part("typing", |ui| {
            ui.set_note("caret", caret as f32);
            ui.set_note("from", from as f32);
        });
        if end.is_some() {
            self.typing = None;
            self.compose.clear();
        }
        // 描く
        let at_caret = byte(text, caret.min(text.chars().count()));
        let shown = format!("{}{}{}", &text[..at_caret], self.compose, &text[at_caret..]);
        let long = wide(&shown, how);
        let x_of = |i: usize| if i == 0 { 0.0 } else { wide(&shown[..byte(&shown, i)], how) };
        let made = caret + self.compose.chars().count();
        let left = match side {
            Side::Left => area.x0 - (x_of(made) - area.w() + 2.0).max(0.0),
            Side::Middle => area.mid().x - long * 0.5,
            Side::Right => area.x1 - long,
        };
        let y = area.mid().y;
        let ink = if wrong { ALARM } else { INK };
        self.within(area.inset(-3.0, 0.0), |ui| {
            if from != caret && ui.compose.is_empty() {
                let (a, b) = (x_of(caret.min(from)), x_of(caret.max(from)));
                ui.block(Area { x0: left + a, x1: left + b, y0: y - how.size * 0.68, y1: y + how.size * 0.62 }, INK.times(0.22));
            }
            ui.text(shown.as_str(), at(left, y + how.size * 0.355), how, INK, Side::Left);
            if !ui.compose.is_empty() {
                ui.line(at(left + x_of(caret), y + how.size * 0.6), at(left + x_of(made), y + how.size * 0.6), 1.5, INK);
            }
            let x = left + x_of(made) + 0.5;
            ui.line(at(x, y - how.size * 0.62), at(x, y + how.size * 0.55), 1.5, ink);
        });
        self.line(at(area.x0, area.y1 - 1.5), at(area.x1, area.y1 - 1.5), 3.0, ink);
        end
    }
    /// 検索欄。虫めがねと、消すボタンが付く
    pub fn search(&mut self, name: Word, area: Area, text: &mut String) -> bool {
        let (sign, rest) = area.left(22.0);
        self.sign(Sign::Search, sign.mid(), 6.0, SOFT);
        let (clear, body) = rest.right(24.0);
        let mut changed = self.field(name, body, text, ["Search", "検索"]);
        if !text.is_empty() && self.part(name[0], |ui| ui.mini(["Clear", "消す"], clear, Sign::Close)) {
            text.clear();
            self.typing = None;
            self.change(name, Value::Text(String::new()));
            changed = true;
        }
        changed
    }
}

/// `x` に近い、文字の間
fn near(text: &str, how: Type, x: f32) -> usize {
    let n = text.chars().count();
    (0..=n)
        .min_by(|&a, &b| {
            let far = |i: usize| ((if i == 0 { 0.0 } else { wide(&text[..byte(text, i)], how) }) - x).abs();
            far(a).total_cmp(&far(b))
        })
        .unwrap_or(n)
}
