//! 選択（FD-10）、一覧、並べ替えできる表（CT-28）

use crate::base::prelude::*;
use std::collections::BTreeSet;

/// 選んだ物。単独、Ctrl/Cmd で追加、Shift で範囲、全部、反転
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picks {
    pub all: BTreeSet<usize>,
    /// 最後に選んだ物。範囲の始まりになる
    pub last: usize,
}
impl Picks {
    pub fn one(i: usize) -> Self {
        Picks { all: BTreeSet::from([i]), last: i }
    }
    pub fn of(all: impl IntoIterator<Item = usize>) -> Self {
        let all: BTreeSet<usize> = all.into_iter().collect();
        Picks { last: all.last().copied().unwrap_or(0), all }
    }
    pub fn has(&self, i: usize) -> bool {
        self.all.contains(&i)
    }
    pub fn tap(&mut self, i: usize, mods: Mods) {
        if mods.shift {
            let (a, b) = (self.last.min(i), self.last.max(i));
            if !mods.main() {
                self.all.clear();
            }
            self.all.extend(a..=b);
        } else if mods.main() {
            if !self.all.remove(&i) {
                self.all.insert(i);
            }
            self.last = i;
        } else {
            *self = Picks::one(i);
        }
    }
    pub fn everything(&mut self, n: usize) {
        self.all = (0..n).collect();
    }
    pub fn flip(&mut self, n: usize) {
        self.all = (0..n).filter(|i| !self.all.contains(i)).collect();
    }
}

/// 一覧に起きたこと
#[derive(Clone, Copy, Debug, Default)]
pub struct Listed {
    pub hand: Hand,
    /// ポインターの下の行
    pub under: Option<usize>,
    /// 選び直した
    pub changed: bool,
    /// 2 回押し、または Enter で開いた行
    pub opened: Option<usize>,
}

/// 表の 1 マス
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Text(String),
    /// 押すと入り切りする
    On(bool),
    /// 0〜1 の線
    Bar(f32),
    Sign(Sign),
    /// 手を出す必要がある。朱で出す
    Alarm(String),
}
impl From<&str> for Cell {
    fn from(text: &str) -> Self {
        Cell::Text(text.into())
    }
}
impl From<String> for Cell {
    fn from(text: String) -> Self {
        Cell::Text(text)
    }
}
impl From<bool> for Cell {
    fn from(on: bool) -> Self {
        Cell::On(on)
    }
}
impl From<Sign> for Cell {
    fn from(sign: Sign) -> Self {
        Cell::Sign(sign)
    }
}
impl Cell {
    fn text(&self) -> String {
        match self {
            Cell::Text(text) | Cell::Alarm(text) => text.clone(),
            Cell::On(on) => i32::from(*on).to_string(),
            Cell::Bar(t) => format!("{t:.4}"),
            Cell::Sign(sign) => sign.name()[0].into(),
        }
    }
    /// 数なら数として、そうでなければ文字として比べる
    fn order(&self, other: &Cell) -> std::cmp::Ordering {
        let (a, b) = (self.text(), other.text());
        let number = |text: &str| text.replace('−', "-").split_whitespace().next().and_then(|word| word.trim_end_matches(|c: char| c.is_alphabetic() || c == '%').parse::<f64>().ok());
        match (number(&a), number(&b)) {
            (Some(a), Some(b)) => a.total_cmp(&b),
            _ => a.to_lowercase().cmp(&b.to_lowercase()),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Col {
    pub name: Word,
    pub wide: f32,
    pub right: bool,
    pub shown: bool,
}
impl Col {
    pub const fn new(name: Word, wide: f32) -> Self {
        Col { name, wide, right: false, shown: true }
    }
    /// 数の列。右にそろえる
    pub const fn number(name: Word, wide: f32) -> Self {
        Col { name, wide, right: true, shown: true }
    }
}

/// 並べ替えできる表。見出しを押すと並び順が変わり、見出しの境目を引くと幅が変わる
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub cols: Vec<Col>,
    pub rows: Vec<Vec<Cell>>,
    pub picks: Picks,
    /// 並べ替えの列と、逆順か
    pub sort: Option<(usize, bool)>,
    /// この文字を含む行だけを出す
    pub find: String,
}
impl Table {
    pub fn new<C: Into<Cell>, const N: usize>(cols: &[Col], rows: impl IntoIterator<Item = [C; N]>) -> Self {
        Table { cols: cols.to_vec(), rows: rows.into_iter().map(|row| row.into_iter().map(Into::into).collect()).collect(), picks: Picks::default(), sort: None, find: String::new() }
    }
    pub fn pick(mut self, i: usize) -> Self {
        self.picks = Picks::one(i);
        self
    }
    pub fn sorted(mut self, col: usize, down: bool) -> Self {
        self.sort = Some((col, down));
        self
    }
    /// 出す行の番号を、出す順に
    pub fn order(&self) -> Vec<usize> {
        let find = self.find.to_lowercase();
        let mut order: Vec<usize> = (0..self.rows.len()).filter(|&i| find.is_empty() || self.rows[i].iter().any(|cell| cell.text().to_lowercase().contains(&find))).collect();
        if let Some((col, down)) = self.sort {
            order.sort_by(|&a, &b| {
                let by = self.rows[a][col].order(&self.rows[b][col]);
                if down { by.reverse() } else { by }
            });
        }
        order
    }
}

impl Ui {
    /// 一覧。上下のキーで選び、Enter か 2 回押しで開く。`draw` は 1 行を描く（その中に操作部品も置ける）
    pub fn list(&mut self, name: Word, area: Area, high: f32, count: usize, picks: &mut Picks, mut draw: impl FnMut(&mut Ui, usize, Area)) -> Listed {
        let mut out = Listed::default();
        let before = picks.clone();
        let full = high * count as f32;
        let long = area.w() - if full > area.h() + 0.5 { 14.0 } else { 0.0 };
        if let Some(step) = self.part(name[0], |ui| Some(ui.note("goal")).filter(|v| *v > 0.0)) {
            let i = step - 1.0;
            self.reveal(name, area, high * i, high * (i + 1.0));
            self.part(name[0], |ui| ui.set_note("goal", 0.0));
        }
        self.scroll(name, area, (long, full), |ui| {
            // 一覧全体で 1 つの物。行の中の操作部品は、この手前に来る
            let hand = ui.hand(["Rows", "行"], Area::of(0.0, 0.0, long, full.max(area.h())), Role::Drag);
            let row = |p: Point| Some((p.y / high) as usize).filter(|&i| p.y >= 0.0 && i < count);
            out.hand = hand;
            out.under = if hand.over || hand.held { row(hand.at) } else { None };
            // 選んである物を押したときは、まとめて引けるように、離すまで選び直さない
            if hand.grab
                && let Some(i) = row(hand.at)
                && (!picks.has(i) || hand.mods.main() || hand.mods.shift)
            {
                picks.tap(i, hand.mods);
            }
            if hand.done
                && hand.tap
                && let Some(i) = row(hand.at)
                && !hand.mods.main()
                && !hand.mods.shift
            {
                *picks = Picks::one(i);
            }
            if hand.menu
                && let Some(i) = row(hand.at)
                && !picks.has(i)
            {
                *picks = Picks::one(i);
            }
            if hand.twice {
                out.opened = row(hand.at);
            }
            if hand.tap && !hand.done && count > 0 {
                out.opened = Some(picks.last.min(count - 1));
            }
            let step = hand.nudge.y + hand.nudge.x;
            if (step != 0.0 || hand.end != 0) && count > 0 {
                let i = match hand.end {
                    -1 => 0,
                    1 => count - 1,
                    _ if picks.all.is_empty() => 0,
                    _ => (picks.last as f32 + step).clamp(0.0, count as f32 - 1.0) as usize,
                };
                let from = picks.last;
                picks.tap(i, hand.mods);
                if hand.mods.shift {
                    picks.all.extend(from.min(i)..=from.max(i));
                    picks.last = i;
                }
                out.under = None;
            }
            if hand.focus && ui.combo('a') {
                picks.everything(count);
            }
            if hand.focus && ui.combo('i') {
                picks.flip(count);
            }
            ui.value(format!("{} / {count}", picks.all.len()));
            // 見える行だけを描く
            let seen = ui.seen();
            let (a, b) = ((seen.y0 / high).max(0.0) as usize, ((seen.y1 / high).ceil().max(0.0) as usize).min(count));
            for i in a..b {
                let one = Area::of(0.0, high * i as f32, long, high);
                if picks.has(i) {
                    ui.block(one, INK.times(0.13));
                    if hand.focus && picks.last == i {
                        ui.line(at(1.5, one.y0 + 4.0), at(1.5, one.y1 - 4.0), 3.0, INK);
                    }
                } else if out.under == Some(i) {
                    ui.block(one, INK.times(0.06));
                }
                ui.scope(i, |ui| draw(ui, i, one));
            }
        });
        out.changed = *picks != before;
        if out.changed {
            let goal = picks.last as f32 + 1.0;
            self.part(name[0], |ui| ui.set_note("goal", goal));
            self.change(name, Value::Pick(picks.last));
        }
        if let Some(i) = out.opened {
            self.scope(i, |ui| ui.tell(name[0], Act::Press));
        }
        out
    }
    /// 表。選んだ行・開いた行の番号は、並べ替える前のもの
    pub fn table(&mut self, name: Word, area: Area, table: &mut Table) -> Listed {
        const HEAD: f32 = 26.0;
        const ROW: f32 = 26.0;
        let (head, body) = area.top(HEAD);
        let order = table.order();
        // 余った幅は、最初の列に足す。足りなければ、全体を縮める
        let room = area.w() - 14.0;
        let sum: f32 = table.cols.iter().filter(|col| col.shown).map(|col| col.wide).sum();
        let squeeze = (room / sum).min(1.0);
        let mut x = area.x0 + 6.0;
        let mut places = Vec::new();
        for (i, col) in table.cols.iter().enumerate() {
            let long = if !col.shown { 0.0 } else { col.wide * squeeze + if i == 0 { (room - sum).max(0.0) } else { 0.0 } };
            places.push((x, x + long - 8.0));
            x += long;
        }
        self.part("head", |ui| {
            for (i, place) in places.iter().enumerate() {
                if !table.cols[i].shown {
                    continue;
                }
                let col = table.cols[i];
                let one = Area { x0: place.0, x1: place.1, ..head };
                ui.scope(i, |ui| {
                    if ui.hand(col.name, one, Role::Press).tap {
                        table.sort = match table.sort {
                            Some((c, false)) if c == i => Some((i, true)),
                            Some((c, true)) if c == i => None,
                            _ => Some((i, false)),
                        };
                        ui.change(["Sort", "並べ替え"], Value::Pick(i));
                    }
                    let by = table.sort.filter(|sort| sort.0 == i);
                    let (text, side) = (if by.is_some() { one.right(12.0).1 } else { one }, if col.right { Side::Right } else { Side::Left });
                    ui.fit(col.name, text, UNIT, if by.is_some() { INK } else { SOFT }, side);
                    if let Some((_, down)) = by {
                        ui.sign(if down { Sign::Down } else { Sign::Up }, at(one.x1 - 4.0, one.mid().y), 3.5, INK);
                    }
                    if i > 0 {
                        let edge = ui.hand(["Column width", "列の幅"], Area { x0: one.x0 - 9.0, x1: one.x0 - 3.0, ..head }, Role::Drag);
                        if edge.over || edge.held {
                            ui.cursor = Cursor::Sides;
                        }
                        let by = if edge.moved { edge.by.x } else { edge.nudge.x * 8.0 };
                        if by != 0.0 {
                            let last = (0..i).rev().find(|&c| table.cols[c].shown).unwrap_or(0);
                            // 最初の列は余りを受けるので、右の列を反対に動かす
                            let (c, by) = if last == 0 { (i, -by) } else { (last, by) };
                            table.cols[c].wide = (table.cols[c].wide + by).max(28.0);
                            ui.change(["Column width", "列の幅"], Value::Number(f64::from(table.cols[c].wide)));
                        }
                        if edge.focus {
                            ui.line(at(one.x0 - 6.0, head.y0 + 5.0), at(one.x0 - 6.0, head.y1 - 5.0), 2.0, INK);
                        }
                    }
                });
            }
        });
        self.line(at(area.x0, head.y1), at(area.x1, head.y1), THIN, FAINT);
        // 選択は、並べ替えた後の番号に直してから渡す
        let spot = |i: usize| order.iter().position(|&one| one == i);
        let mut picks = Picks { all: table.picks.all.iter().filter_map(|&i| spot(i)).collect(), last: spot(table.picks.last).unwrap_or(0) };
        let (cols, rows) = (&table.cols, &mut table.rows);
        let mut out = self.list(name, body, ROW, order.len(), &mut picks, |ui, i, one| {
            for (c, cell) in rows[order[i]].iter_mut().enumerate().filter(|(c, _)| cols[*c].shown) {
                let area = Area { x0: places[c].0 - area.x0, x1: places[c].1 - area.x0, ..one };
                let side = if cols[c].right { Side::Right } else { Side::Left };
                match cell {
                    Cell::Text(text) => ui.fit(text.as_str(), area, Type { size: 13.0, ..PLAIN }, INK, side),
                    Cell::Alarm(text) => ui.fit(text.as_str(), area, Type { size: 13.0, ..PLAIN }, ALARM, side),
                    Cell::On(on) => {
                        ui.check(cols[c].name, area.left(18.0).0, on, false);
                    }
                    Cell::Bar(t) => {
                        let (y, long) = (area.mid().y, area.w());
                        ui.line(at(area.x0, y), at(area.x1, y), THIN, FAINT);
                        ui.line(at(area.x0, y), at(area.x0 + long * t.clamp(0.0, 1.0), y), 4.0, INK);
                    }
                    Cell::Sign(sign) => ui.sign(*sign, at(area.x0 + 8.0, area.mid().y), 6.0, INK),
                }
            }
        });
        if out.changed {
            table.picks = Picks { all: picks.all.iter().map(|&i| order[i]).collect(), last: order.get(picks.last).copied().unwrap_or(0) };
        }
        out.under = out.under.and_then(|i| order.get(i).copied());
        out.opened = out.opened.and_then(|i| order.get(i).copied());
        out
    }
}
