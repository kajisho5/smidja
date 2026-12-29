//! Drag previews never mutate a project, a release commits a single edit.
use super::*;
use std::sync::atomic::Ordering;

const LEFT: i32 = 25;
const RIGHT: i32 = 185;
fn gain(x: i32) -> f32 {
    let v = (x.clamp(LEFT, RIGHT) - LEFT) as f32 / 80.;
    (v * v * 100.).round() / 100.
}

impl View {
    pub(super) fn draw_fader(&self, to: &mut Sheet, row: usize, y: f32) {
        let value = self.labels[row].1;
        let x = LEFT as f32 + 80. * value.sqrt();
        let y = y + 66.;
        let active = self.timeline.selected.is_some_and(|(i, _)| i == row);
        to.line(at(25., y), at(185., y), 2., HINT);
        to.line(at(25., y), at(x, y), 2., if active { INK } else { SOFT });
        to.line(at(105., y - 4.), at(105., y + 4.), 1., SOFT);
        to.line(
            at(x, y - 4.),
            at(x, y + 4.),
            5.,
            if active { INK } else { SOFT },
        );
    }
    pub(super) fn fader_at(&self, e: &Event) -> Option<(usize, i32)> {
        let Event::MouseButtonDown {
            mouse_btn: MouseButton::Left,
            x,
            y,
            ..
        } = *e
        else {
            return None;
        };
        if !(LEFT - 4..=RIGHT + 4).contains(&x)
            || !(TOP as i32..(TOP + VISIBLE * ROW) as i32).contains(&y)
            || !(59..=73).contains(&((y as usize - TOP) % ROW))
        {
            return None;
        }
        let row = self.top + (y as usize - TOP) / ROW;
        (row < self.labels.len()).then_some((row, x))
    }
    pub(super) fn preview_gain(&mut self, player: &Stream, row: usize, x: i32) {
        let value = gain(x);
        self.timeline.selected = Some((row, 0));
        self.labels[row].1 = value;
        self.notice = format!("Level {}   {value:.2}   / Esc cancel", row + 1);
        if player.playing {
            self.faders[row].store(value.to_bits(), Ordering::Relaxed);
            player.reader.changed();
        }
    }
    pub(super) fn reset_gain(&mut self, player: &Stream, row: usize, value: f32) {
        self.labels[row].1 = value;
        self.faders[row].store(value.to_bits(), Ordering::Relaxed);
        player.reader.changed();
    }
}

#[test]
fn unity_is_centered_and_drag_is_bounded() {
    assert_eq!(gain(-120), 0.);
    assert_eq!(gain(65), 0.25);
    assert_eq!(gain(105), 1.);
    assert_eq!(gain(900), 4.);
    assert!((LEFT..RIGHT).all(|x| gain(x) <= gain(x + 1)));
}
