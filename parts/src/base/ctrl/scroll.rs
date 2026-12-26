//! スクロール（FD-05、LY-09）

use crate::base::prelude::*;

impl Ui {
    /// `full` の広さの中身を、`area` から覗く。ホイール、2 本指、引いた後の勢い、右端と下端のバーで動く。
    /// 中の座標は、中身の左上が (0, 0)。今の位置を返す
    pub fn scroll(&mut self, name: Word, area: Area, full: (f32, f32), draw: impl FnOnce(&mut Ui)) -> Point {
        let most = at((full.0 - area.w()).max(0.0), (full.1 - area.h()).max(0.0));
        let hand = self.hand(name, area, Role::Scroll);
        let keep = |v: f32, most: f32| v.clamp(0.0, most);
        self.part(name[0], |ui| {
            let mut to = at(ui.note("x"), ui.note("y"));
            if hand.turn != Point::default() {
                let turn = if hand.mods.shift { at(hand.turn.y, hand.turn.x) } else { hand.turn };
                to = at(to.x - turn.x * 48.0, to.y - turn.y * 48.0);
            }
            if hand.moved {
                to = at(to.x - hand.by.x, to.y - hand.by.y);
                ui.set_note("vx", hand.by.x);
                ui.set_note("vy", hand.by.y);
            }
            if hand.done {
                to = at(to.x - ui.note("vx") * 9.0, to.y - ui.note("vy") * 9.0);
            }
            to = at(keep(to.x, most.x), keep(to.y, most.y));
            let pace = if hand.held { 0.001 } else { 0.06 };
            let now = at(keep(ui.ease("sx", to.x, pace), most.x), keep(ui.ease("sy", to.y, pace), most.y));
            let before = ui.nodes.len();
            ui.scrolled(area, now, draw);
            // キーで選んだ物が見えないときは、見える所まで動かす
            if ui.ring
                && let Some(node) = ui.nodes[before..].iter().find(|node| Some(node.id) == ui.focus)
            {
                let (seen, full) = (ui.nodes[before.saturating_sub(1)].full, node.full);
                if full.h() <= seen.h() {
                    let up = (seen.y0 + 6.0 - full.y0).max(0.0).min(now.y);
                    let down = (full.y1 + 6.0 - seen.y1).max(0.0);
                    if up + down > 0.5 {
                        to.y = keep(now.y - up + down, most.y);
                        ui.again();
                    }
                }
            }
            if most.y > 0.5 {
                let mut t = to.y / most.y;
                if ui.bar(["Scroll", "スクロール"], area.right(12.0).0, true, &mut t, area.h() / full.1) {
                    to.y = t * most.y;
                }
            }
            if most.x > 0.5 {
                let mut t = to.x / most.x;
                let line = if most.y > 0.5 { area.right(12.0).1 } else { area };
                if ui.bar(["Scroll sideways", "横スクロール"], line.bottom(12.0).0, false, &mut t, area.w() / full.0) {
                    to.x = t * most.x;
                }
            }
            ui.set_note("x", to.x);
            ui.set_note("y", to.y);
            now
        })
    }
    /// 中身の `y0` から `y1` が見えるように動かす。`scroll` の前に呼ぶ
    pub fn reveal(&mut self, name: Word, area: Area, y0: f32, y1: f32) {
        self.part(name[0], |ui| {
            let y = ui.note("y");
            let to = if y0 < y {
                y0
            } else if y1 > y + area.h() {
                y1 - area.h()
            } else {
                y
            };
            ui.set_note("y", to);
        });
    }
    /// スクロールバー。`t` は位置（0〜1）、`share` は見えている割合
    pub fn bar(&mut self, name: Word, area: Area, tall: bool, t: &mut f32, share: f32) -> bool {
        // バーは、中身のスクロールとは別の物なので、キーの対象にはしない
        let hand = self.hand(name, area, Role::Scroll);
        let long = if tall { area.h() } else { area.w() };
        let size = (long * share.clamp(0.0, 1.0)).max(24.0).min(long);
        let room = (long - size).max(1.0);
        let (p, by) = if tall { (hand.at.y - area.y0, hand.by.y) } else { (hand.at.x - area.x0, hand.by.x) };
        let before = *t;
        if hand.grab && !(room * *t..=room * *t + size).contains(&p) {
            *t = ((p - size * 0.5) / room).clamp(0.0, 1.0); // つまみの外を押したら、そこへ
        }
        if hand.moved {
            *t = (*t + by / room).clamp(0.0, 1.0);
        }
        let turn = hand.turn.x + hand.turn.y;
        if turn != 0.0 {
            *t = (*t - turn * 48.0 / room).clamp(0.0, 1.0);
        }
        if *t != before {
            self.change(name, Value::Number(f64::from(*t)));
        }
        let thick = self.ease(name[0], if hand.held || hand.over { 7.0 } else { 4.0 }, 0.03);
        let from = room * *t;
        let mid = area.mid();
        let shade = if hand.held { INK } else { SOFT };
        if tall {
            self.line(at(mid.x, area.y0 + from + 2.0), at(mid.x, area.y0 + from + size - 2.0), thick, shade);
        } else {
            self.line(at(area.x0 + from + 2.0, mid.y), at(area.x0 + from + size - 2.0, mid.y), thick, shade);
        }
        *t != before
    }
    /// 2 つの区画の境目。引いて動かす。動いた量を返す
    pub fn split(&mut self, name: Word, area: Area, tall: bool) -> Hand {
        let hand = self.hand(name, area, Role::Drag);
        if hand.over || hand.held {
            self.cursor = if tall { Cursor::Sides } else { Cursor::UpDown };
        }
        let mid = area.mid();
        let (thick, shade) = if hand.held {
            (3.0, INK)
        } else if hand.over || hand.focus {
            (2.0, SOFT)
        } else {
            (THIN, HINT)
        };
        if tall {
            self.line(at(mid.x, area.y0), at(mid.x, area.y1), thick, shade);
        } else {
            self.line(at(area.x0, mid.y), at(area.x1, mid.y), thick, shade);
        }
        hand
    }
}
