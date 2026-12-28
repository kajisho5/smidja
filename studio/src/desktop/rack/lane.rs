//! Edit one lane on release. The audio graph never sees a partial gesture.
use super::*;
use crate::automation::{self, Point};
const X: f32 = 288.;
const W: f32 = 680.;
const TOP: f32 = 278.;
const H: f32 = 190.;
const TRIM: Control = Control {
    key: "trim",
    unit: "x",
    min: 0.,
    max: 4.,
    default: 1.,
};

impl Rack {
    pub fn marker(&self, frame: usize) -> Option<(i32, i32, u32)> {
        self.lane?;
        Some((self.x(frame) as i32, TOP as i32, H as u32))
    }
    fn x(&self, frame: usize) -> f32 {
        X + W * frame as f32 / self.span.saturating_sub(1).max(1) as f32
    }
    fn knobs(&self) -> &'static [Control] {
        self.slots[self.selected].cells[self.slot]
            .as_ref()
            .and_then(|i| insert::controls(&i.product).ok())
            .unwrap_or_default()
    }
    fn control(&self) -> &'static Control {
        if self.lane == Some("trim") {
            return &TRIM;
        }
        self.knobs().get(self.focus).unwrap_or(&TRIM)
    }
    pub(super) fn choose_lane(&mut self, key: &str) -> Result<()> {
        if key == "trim" {
            self.lane = Some("trim");
        } else {
            self.focus = self
                .knobs()
                .iter()
                .position(|k| k.key == key)
                .context("unknown automation control")?;
            self.lane = Some(self.knobs()[self.focus].key);
        }
        Ok(())
    }
    fn points(&self) -> &[Point] {
        let chain = &self.slots[self.selected];
        if self.control().key == "trim" {
            return &chain.trim;
        }
        chain.cells[self.slot]
            .as_ref()
            .and_then(|i| i.automation.get(self.control().key))
            .map_or(&[], Vec::as_slice)
    }
    fn y(&self, v: f32) -> f32 {
        TOP + H * (1. - scale(self.control(), v))
    }
    fn point(&self, x: i32, y: i32) -> Point {
        let frame = (((x as f32 - X) / W).clamp(0., 1.) * self.span.saturating_sub(1) as f32)
            .round() as usize;
        let t = (1. - (y as f32 - TOP) / H).clamp(0., 1.);
        let k = self.control();
        Point {
            frame,
            value: if k.key == "trim" {
                (400. * t).round() / 100.
            } else {
                value(k, t)
            },
        }
    }
    fn near(&self, x: i32, y: i32) -> Option<usize> {
        self.points().iter().position(|p| {
            (self.x(p.frame) - x as f32).abs() <= 8. && (self.y(p.value) - y as f32).abs() <= 9.
        })
    }
    fn draft(&self) -> Vec<Point> {
        let mut points = self.points().to_vec();
        if let Some((old, p)) = self.drawing {
            if let Some(index) = old {
                points.remove(index);
            }
            automation::put(&mut points, p);
        }
        points
    }
    pub(super) fn draw_lane(&self, to: &mut Sheet) {
        let k = self.control();
        let trim = k.key == "trim";
        let points = self.draft();
        let title = if trim {
            "Gain trim    /    Linear".into()
        } else {
            format!("{}    /    Step    {}", k.key, k.unit)
        };
        to.text(&title, at(224., 242.), NAME, INK, Side::Left);
        let read = if let Some((_, p)) = self.drawing {
            format!(
                "{:.3} s     {:.2} {}",
                p.frame as f32 / 48000.,
                p.value,
                k.unit
            )
        } else {
            format!("{} points", points.len())
        };
        to.text(&read, at(970., 242.), NAME, SOFT, Side::Right);
        for i in 0..=4 {
            let t = i as f32 / 4.;
            let y = TOP + H * (1. - t);
            to.line(at(X, y), at(X + W, y), 1., HINT);
            to.text(
                &format!("{}", value(k, t)),
                at(X - 12., y + 4.),
                MARKS,
                SOFT,
                Side::Right,
            );
        }
        for i in 0..=5 {
            let x = X + W * i as f32 / 5.;
            to.line(at(x, TOP), at(x, TOP + H), 1., HINT);
            to.text(
                &format!("{:.2}s", self.span as f32 / 48000. * i as f32 / 5.),
                at(x - 14., TOP + H + 24.),
                MARKS,
                SOFT,
                Side::Left,
            );
        }
        let base = if trim {
            points.first().map_or(1., |p| p.value)
        } else {
            self.slots[self.selected].cells[self.slot]
                .as_ref()
                .unwrap()
                .values[k.key]
        };
        let (mut x, mut y) = (X, self.y(base));
        for p in points.iter().filter(|p| p.frame < self.span) {
            let (u, v) = (self.x(p.frame), self.y(p.value));
            if !trim {
                to.line(at(x, y), at(u, y), 2., SOFT);
                x = u;
            }
            to.line(at(x, y), at(u, v), 2., INK);
            to.line(at(u, v - 4.), at(u, v + 4.), 8., INK);
            (x, y) = (u, v);
        }
        to.line(at(x, y), at(X + W, y), 2., SOFT);
    }
    pub(super) fn lane_buttons(&self, to: &mut Sheet) {
        for (x, title, active) in [
            (365., "Gain lane", self.lane == Some("trim")),
            (
                492.,
                "FX lane",
                self.lane.is_some() && self.lane != Some("trim"),
            ),
            (600., "Controls", self.lane.is_none()),
        ] {
            if x == 492. && self.knobs().is_empty() {
                continue;
            }
            to.text(
                title,
                at(x, 552.),
                NAME,
                if active { INK } else { SOFT },
                Side::Left,
            );
            if active {
                to.line(at(x, 561.), at(x + 69., 561.), 2., INK);
            }
        }
    }
}

impl History {
    fn write_points(&mut self, r: &mut Rack, points: Vec<Point>) -> Result<()> {
        let k = r.control();
        automation::validate(&points, k.min, k.max)?;
        let row = r.selected;
        let mut next = r.slots[row].clone();
        if k.key == "trim" {
            next.trim = points;
        } else {
            let m = &mut next.cells[r.slot].as_mut().unwrap().automation;
            if points.is_empty() {
                m.remove(k.key);
            } else {
                m.insert(k.key.into(), points);
            }
        }
        if next != r.slots[row] {
            self.undo.push(Arc::new((
                row,
                r.slot,
                std::mem::replace(&mut r.slots[row], next),
            )));
            self.redo.clear();
        }
        Ok(())
    }
    pub(super) fn lane_event(&mut self, r: &mut Rack, event: &Event) -> Result<bool> {
        match *event {
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x: x @ 350..=697,
                y: 525..=570,
                ..
            } => {
                r.lane = match x {
                    350..=476 => Some("trim"),
                    477..=584 => r.knobs().get(r.focus).map(|k| k.key),
                    _ => None,
                };
            }
            _ if r.lane.is_none() => return Ok(false),
            Event::KeyDown {
                keycode: Some(Keycode::Escape),
                ..
            } => {
                if r.drawing.take().is_none() {
                    r.lane = None;
                }
            }
            Event::KeyDown {
                keycode: Some(key @ (Keycode::Up | Keycode::Down)),
                ..
            } if !r.knobs().is_empty() => {
                r.focus = if key == Keycode::Up {
                    r.focus.saturating_sub(1)
                } else {
                    (r.focus + 1).min(r.knobs().len() - 1)
                };
                r.lane = Some(r.knobs()[r.focus].key);
            }
            Event::KeyDown {
                keycode: Some(Keycode::Left | Keycode::Right),
                ..
            } => {}
            Event::MouseButtonDown {
                x, y, mouse_btn, ..
            } if (278..=978).contains(&x) && (268..=478).contains(&y) => {
                let near = r.near(x, y);
                if mouse_btn == MouseButton::Right {
                    if let Some(i) = near {
                        let mut points = r.points().to_vec();
                        points.remove(i);
                        self.write_points(r, points)?;
                    }
                } else if mouse_btn == MouseButton::Left {
                    let point = near.map_or_else(|| r.point(x, y), |i| r.points()[i]);
                    r.drawing = Some((near, point));
                }
            }
            Event::MouseButtonDown {
                y: 216..=522,
                x: 200..,
                ..
            } => {}
            Event::MouseMotion { x, y, .. } if r.drawing.is_some() => {
                r.drawing = Some((r.drawing.unwrap().0, r.point(x, y)))
            }
            Event::MouseButtonUp {
                mouse_btn: MouseButton::Left,
                ..
            } if r.drawing.is_some() => {
                let points = r.draft();
                r.drawing = None;
                self.write_points(r, points)?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}
