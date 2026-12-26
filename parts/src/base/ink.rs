//! 描く物の一覧。部品は VOLUND のシートに直接描かず、いったんここへ並べる。
//! 同じ状態なら同じ一覧になるので、変わったか、はみ出したか、文字が重なったかを、絵にしなくても調べられる

use std::sync::Arc;
use volund::view::sheet::{Shade, Sheet, Side, wide};
use volund::view::{Area, Point, Type, at};

pub const EVERYWHERE: Area = Area { x0: -1.0e6, y0: -1.0e6, x1: 1.0e6, y1: 1.0e6 };

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Line(Point, Point, f32),
    /// 左下から時計回りの 270 度のうち、`from` から `to` まで
    Ring {
        mid: Point,
        r: f32,
        from: f32,
        to: f32,
        thick: f32,
    },
    /// 真上を 0 とした 1 周のうち、`from` から `to` まで
    Arc {
        mid: Point,
        r: f32,
        from: f32,
        to: f32,
        thick: f32,
    },
    Path(Vec<Point>, f32),
    Taper(Vec<(Point, f32)>),
    Fill(Vec<Point>),
    Band(Vec<[Point; 2]>),
    Block(Area),
    Frame(Area, f32),
    Dot(Point, f32),
    Text {
        text: String,
        from: Point,
        how: Type,
        side: Side,
    },
    Cells {
        area: Area,
        columns: usize,
        dense: Arc<[u8]>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub op: Op,
    pub shade: Shade,
    pub clip: Area,
    pub fade: f32,
    pub layer: u8,
    /// 入りきらず、終わりを … にした文字
    pub cut: bool,
}

fn around(points: impl Iterator<Item = Point>, grow: f32) -> Area {
    let mut area = Area::EMPTY;
    points.for_each(|p| area.add(p));
    if area.x0 > area.x1 { area } else { area.grown(grow) }
}

impl Mark {
    /// 塗る所。切り抜く前
    pub fn area(&self) -> Area {
        match &self.op {
            Op::Line(a, b, thick) => {
                // 端は平らに切れるので、太さは線と直角の向きにだけ広がる
                let half = thick * 0.5;
                let area = around([*a, *b].into_iter(), 0.0);
                let (x, y) = if a.x == b.x {
                    (half, 0.0)
                } else if a.y == b.y {
                    (0.0, half)
                } else {
                    (half, half)
                };
                Area { x0: area.x0 - x, y0: area.y0 - y, x1: area.x1 + x, y1: area.y1 + y }
            }
            Op::Ring { mid, r, thick, .. } | Op::Arc { mid, r, thick, .. } => around([*mid].into_iter(), r + thick * 0.5),
            Op::Path(points, thick) => around(points.iter().copied(), thick * 0.5),
            Op::Taper(points) => points.iter().fold(Area::EMPTY, |mut area, (p, thick)| {
                area.join(around([*p].into_iter(), thick * 0.5));
                area
            }),
            Op::Fill(points) => around(points.iter().copied(), 0.0),
            Op::Band(ends) => around(ends.iter().flatten().copied(), 0.0),
            Op::Block(area) | Op::Frame(area, _) | Op::Cells { area, .. } => *area,
            Op::Dot(mid, r) => around([*mid].into_iter(), *r),
            Op::Text { text, from, how, side } => {
                let long = wide(text, *how);
                let x = match side {
                    Side::Left => from.x,
                    Side::Middle => from.x - long * 0.5,
                    Side::Right => from.x - long,
                };
                Area { x0: x, y0: from.y - how.size * 0.78, x1: x + long, y1: from.y + how.size * 0.2 }
            }
        }
    }
    /// 見える所
    pub fn seen(&self) -> Area {
        self.area().cut(&self.clip)
    }
    pub fn is_seen(&self) -> bool {
        let area = self.seen();
        area.x1 > area.x0 && area.y1 > area.y0 && self.shade.1 * self.fade > 0.004
    }

    pub fn draw(&self, to: &mut Sheet) {
        let paint = |to: &mut Sheet| {
            let shade = self.shade;
            match &self.op {
                Op::Line(a, b, thick) => to.line(*a, *b, *thick, shade),
                Op::Ring { mid, r, from, to: end, thick } => to.ring(*mid, *r, *from, *end, *thick, shade),
                Op::Arc { mid, r, from, to: end, thick } => to.arc(*mid, *r, *from, *end, *thick, shade),
                Op::Path(points, thick) => to.path(points.iter().copied(), *thick, shade),
                Op::Taper(points) => to.taper(points.iter().copied(), shade),
                Op::Fill(points) => to.fill(points.iter().copied(), shade),
                Op::Band(ends) => to.band(ends.iter().copied(), shade),
                Op::Block(area) => to.block(*area, shade),
                Op::Frame(area, thick) => to.frame(*area, *thick, shade),
                Op::Dot(mid, r) => to.dot(*mid, *r, shade),
                Op::Text { text, from, how, side } => to.text(text, *from, *how, shade, *side),
                Op::Cells { area, columns, dense } => to.cells(*area, *columns, dense.to_vec(), shade),
            }
        };
        to.within(self.clip, |to| if self.fade < 1.0 { to.faded(self.fade, paint) } else { paint(to) });
    }
}

/// 四角の切り分け
pub trait Place: Sized + Copy {
    fn w(&self) -> f32;
    fn h(&self) -> f32;
    fn mid(&self) -> Point;
    /// 左から `long` を切り取る。(切り取った所, 残り)
    fn left(self, long: f32) -> (Self, Self);
    fn right(self, long: f32) -> (Self, Self);
    fn top(self, long: f32) -> (Self, Self);
    fn bottom(self, long: f32) -> (Self, Self);
    /// 左右を `x`、上下を `y` だけ縮める
    fn inset(self, x: f32, y: f32) -> Self;
    /// 横に `n` 等分した `i` 番目。間は `gap`
    fn column(self, i: usize, n: usize, gap: f32) -> Self;
    /// 縦に `n` 等分した `i` 番目
    fn row(self, i: usize, n: usize, gap: f32) -> Self;
    /// まんなかに置いた、幅 `w`・高さ `h` の四角
    fn center(self, w: f32, h: f32) -> Self;
    /// (0, 0) が左上、(1, 1) が右下
    fn at(&self, x: f32, y: f32) -> Point;
}
impl Place for Area {
    fn w(&self) -> f32 {
        self.x1 - self.x0
    }
    fn h(&self) -> f32 {
        self.y1 - self.y0
    }
    fn mid(&self) -> Point {
        at((self.x0 + self.x1) * 0.5, (self.y0 + self.y1) * 0.5)
    }
    fn left(self, long: f32) -> (Self, Self) {
        let x = (self.x0 + long).min(self.x1);
        (Area { x1: x, ..self }, Area { x0: x, ..self })
    }
    fn right(self, long: f32) -> (Self, Self) {
        let x = (self.x1 - long).max(self.x0);
        (Area { x0: x, ..self }, Area { x1: x, ..self })
    }
    fn top(self, long: f32) -> (Self, Self) {
        let y = (self.y0 + long).min(self.y1);
        (Area { y1: y, ..self }, Area { y0: y, ..self })
    }
    fn bottom(self, long: f32) -> (Self, Self) {
        let y = (self.y1 - long).max(self.y0);
        (Area { y0: y, ..self }, Area { y1: y, ..self })
    }
    fn inset(self, x: f32, y: f32) -> Self {
        Area { x0: self.x0 + x, y0: self.y0 + y, x1: self.x1 - x, y1: self.y1 - y }
    }
    fn column(self, i: usize, n: usize, gap: f32) -> Self {
        let one = (self.w() - gap * (n as f32 - 1.0)) / n as f32;
        Area::of(self.x0 + (one + gap) * i as f32, self.y0, one, self.h())
    }
    fn row(self, i: usize, n: usize, gap: f32) -> Self {
        let one = (self.h() - gap * (n as f32 - 1.0)) / n as f32;
        Area::of(self.x0, self.y0 + (one + gap) * i as f32, self.w(), one)
    }
    fn center(self, w: f32, h: f32) -> Self {
        let mid = self.mid();
        Area::of(mid.x - w * 0.5, mid.y - h * 0.5, w, h)
    }
    fn at(&self, x: f32, y: f32) -> Point {
        at(self.x0 + self.w() * x, self.y0 + self.h() * y)
    }
}
