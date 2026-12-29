//! The same window maps ruler ticks, waveforms, mouse gestures and cursor.
use super::*;
use crate::{mix::grid::Grid, monitor::Audition};
use anyhow::ensure;
use sdl2::audio::AudioDevice;
pub const BINS: usize = WIDTH * 32;

#[derive(Clone, Copy, Default)]
pub struct Bar {
    pub grid: Grid,
    click: bool,
    count: bool,
    pub looping: bool,
    zoom: u8,
    left: usize,
}
#[derive(Clone, Copy)]
pub struct Scale {
    pub grid: Grid,
    pub start: usize,
    pub span: usize,
}
impl Scale {
    pub fn pixel(self, t: usize) -> i32 {
        X as i32 + ((t as i64 - self.start as i64) * WIDTH as i64 / self.span as i64) as i32
    }
    pub fn time(self, x: usize) -> usize {
        self.grid.quantize(self.start + (x - X) * self.span / WIDTH)
    }
    pub fn ruler(self, to: &mut Sheet) {
        let g = self.grid;

        let mut last_tempo = -100;
        for point in g.changes.points() {
            let x = self.pixel(g.frame(point.tick as usize));
            if (X as i32..=1000).contains(&x) {
                to.line(
                    at(x as f32, 111.),
                    at(x as f32, 572.),
                    1.,
                    volund::view::sheet::ALARM,
                );
                if x - last_tempo > 45 {
                    to.text(
                        &format!("{} bpm", point.bpm),
                        at(x.min(946) as f32, 90.),
                        MARKS,
                        volund::view::sheet::ALARM,
                        Side::Left,
                    );
                    last_tempo = x;
                }
            }
        }
        let div = g.snap.max(1);
        let gap = g.at(1, div) * WIDTH / self.span;
        let mut last = -100;
        let mut prev_line = -64;
        for tick in g.beat_at(self.start) * div as usize.. {
            let t = g.at(tick, div);
            if t > self.start + self.span {
                break;
            }
            if t < self.start {
                continue;
            }
            let x = self.pixel(t);
            let beat = tick / div as usize;
            let on_beat = tick.is_multiple_of(div as usize);
            let (measure, in_bar) = g.bar_beat(beat);
            let bar = on_beat && in_bar == 0;
            if !bar
                && (if on_beat {
                    gap * (div as usize) < 8
                } else {
                    gap < 14
                })
            {
                continue;
            }
            if (bar || gap * div as usize >= 65 && on_beat)
                && x - last >= 55
                && x <= (X + WIDTH - 40) as i32
            {
                let label = format!("{}.{}", measure + 1, in_bar + 1);
                to.text(
                    &label,
                    at(x as f32, 104.),
                    MARKS,
                    if bar { INK } else { SOFT },
                    Side::Left,
                );
                last = x;
            }
            if x - prev_line < if bar { 18 } else { 8 } {
                continue;
            }
            prev_line = x;
            let x = x as f32;
            to.line(
                at(x, if bar { 109. } else { 115. }),
                at(x, 572.),
                if bar { 1.5 } else { 1. },
                if bar {
                    FAINT.times(0.45)
                } else if on_beat {
                    HINT
                } else {
                    HINT.times(0.5)
                },
            );
        }
    }
}
impl Bar {
    pub fn scale(self, len: usize) -> Scale {
        let start = self.left * len / BINS;
        let span = (((self.left + (BINS >> self.zoom)) * len / BINS) - start).max(1);
        Scale {
            grid: self.grid,
            start,
            span,
        }
    }
    pub fn peaks(self, peaks: &[f32]) -> impl Iterator<Item = f32> {
        let n = BINS >> self.zoom;
        peaks[self.left..self.left + n]
            .chunks_exact(n / WIDTH)
            .map(|p| p.iter().copied().fold(0f32, f32::max))
    }
    pub(super) fn zoom(&mut self, delta: i8, frame: usize, len: usize) {
        self.recenter(delta, frame, len, 5);
    }
    pub(super) fn disk_zoom(&mut self, delta: i8, frame: usize, len: usize) {
        self.recenter(delta, frame, len, 11);
    }
    fn recenter(&mut self, delta: i8, frame: usize, len: usize, max: u8) {
        self.zoom = self.zoom.saturating_add_signed(delta).min(max);
        let span = BINS >> self.zoom;
        self.left = (frame * BINS / len)
            .saturating_sub(span / 2)
            .min(BINS - span);
    }
    pub fn follow(&mut self, previous: usize, now: usize, len: usize) -> bool {
        let s = self.scale(len);
        let in_view = |t| (s.start..s.start + s.span).contains(&t);
        if self.zoom > 0 && in_view(previous) && !in_view(now) && now < len {
            self.recenter(0, now, len, self.zoom);
            return true;
        }
        false
    }
    pub(super) fn scroll(&mut self, forward: bool) {
        let span = BINS >> self.zoom;
        self.left = if forward {
            (self.left + span / 2).min(BINS - span)
        } else {
            self.left.saturating_sub(span / 2)
        };
    }
    pub fn draw(self, to: &mut Sheet, view: usize) {
        to.line(at(0., 618.), at(W as f32, 618.), 1., HINT);
        let g = self.grid;
        let snap = match g.snap {
            1 => "Beat",
            2 => "1/2",
            4 => "1/4",
            _ => "Off",
        };
        let meter = format!("{} / {}", g.beats, g.unit);
        for (x, caption, value, on) in [
            (24., "BPM", format!("-    {}    +", g.bpm), true),
            (157., "METER", meter, true),
            (268., "SNAP   G", snap.into(), g.snap > 0),
            (
                380.,
                "CLICK   K",
                if self.click { "On" } else { "Off" }.into(),
                self.click,
            ),
            (
                492.,
                "COUNT   C",
                if self.count { "1 bar" } else { "Off" }.into(),
                self.count,
            ),
            (
                610.,
                "LOOP   L",
                if self.looping { "On" } else { "Off" }.into(),
                self.looping,
            ),
            (
                734.,
                "ZOOM",
                format!("-    {}x    +", 1 << self.zoom),
                self.zoom != 0,
            ),
            (888., "SCROLL", "<         >".into(), self.zoom != 0),
        ] {
            if x >= 610. && !matches!(view, 0 | 4) {
                break;
            }
            to.text(caption, at(x, 640.), UNIT, SOFT, Side::Left);
            to.text(
                &value,
                at(x, 663.),
                NAME,
                if on { INK } else { SOFT },
                Side::Left,
            );
            if x > 24. {
                to.line(at(x - 19., 631.), at(x - 19., 666.), 1., HINT);
            }
        }
    }
}

enum Control {
    Tempo(i16),
    Marker(Option<i16>),
    Meter,
    Snap,
    Click,
    Count,
    Loop,
    Zoom(i8),
    Scroll(bool),
}
fn control(e: &Event, view: usize) -> Option<Control> {
    use Control::*;
    match *e {
        Event::MouseButtonDown {
            mouse_btn: MouseButton::Left,
            x,
            y: 619..=679,
            ..
        } => Some(match x {
            0..=63 => Tempo(-1),
            64..=137 => Tempo(1),
            138..=248 => Meter,
            249..=360 => Snap,
            361..=472 => Click,
            473..=590 => Count,
            _ if !matches!(view, 0 | 4) => return None,
            591..=714 => Loop,
            715..=777 => Zoom(-1),
            778..=868 => Zoom(1),
            869..=922 => Scroll(false),
            _ => Scroll(true),
        }),
        Event::KeyDown {
            keycode: Some(k),
            repeat,
            keymod,
            ..
        } if matches!(view, 0 | 4) => Some(match k {
            Keycode::Up | Keycode::Down | Keycode::Delete
                if keymod
                    .intersects(sdl2::keyboard::Mod::LALTMOD | sdl2::keyboard::Mod::RALTMOD) =>
            {
                Marker(match k {
                    Keycode::Up => Some(1),
                    Keycode::Down => Some(-1),
                    _ => None,
                })
            }
            Keycode::Up | Keycode::Down
                if view == 4
                    && keymod.intersects(
                        sdl2::keyboard::Mod::LSHIFTMOD | sdl2::keyboard::Mod::RSHIFTMOD,
                    ) =>
            {
                return None;
            }
            Keycode::PageUp => Tempo(10),
            Keycode::PageDown => Tempo(-10),
            Keycode::Up => Tempo(1),
            Keycode::Down => Tempo(-1),
            _ if repeat => return None,
            Keycode::T => Meter,
            Keycode::G => Snap,
            Keycode::K => Click,
            Keycode::C => Count,
            Keycode::L => Loop,
            Keycode::Equals | Keycode::Plus => Zoom(1),
            Keycode::Minus => Zoom(-1),
            Keycode::Comma => Scroll(false),
            Keycode::Period => Scroll(true),
            _ => return None,
        }),
        _ => None,
    }
}
fn stop_loop(p: &mut Panel, device: &mut AudioDevice<Player>) {
    let old = device.lock().monitor.audition.take();
    drop(old);
    p.bar.looping = false;
    p.notice = "Loop ended".into();
}
pub fn handle(
    event: &Event,
    p: &mut Panel,
    m: &mut Mix,
    (path, plugins): (&Path, &[&str]),
    device: &mut AudioDevice<Player>,
    seek: Option<&seek::Seek>,
) -> Result<bool> {
    use Control::*;
    let cmd = control(event, p.view);
    if p.bar.looping && cmd.is_none() {
        match *event {
            Event::KeyDown {
                keycode: Some(Keycode::Space),
                repeat: false,
                ..
            }
            | Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x: 780..=883,
                y: 0..=77,
                ..
            } => {
                let mut player = device.lock();
                let preview = player.monitor.audition.as_mut().unwrap();
                preview.playing = !preview.playing;
                return Ok(true);
            }
            Event::KeyDown { repeat: false, .. }
            | Event::MouseButtonDown { .. }
            | Event::DropFile { .. }
            | Event::Quit { .. } => {
                stop_loop(p, device);
                if capture::quit(event) {
                    return Ok(true);
                }
            }
            _ => {}
        }
    }
    let Some(cmd) = cmd else { return Ok(false) };
    let c = device.lock().cursor;
    let frame = seek.map_or(c, |s| s.cursor(c)).frame;
    let g = &mut p.bar.grid;
    match cmd {
        Marker(delta) => {
            let tick = g.tick(g.quantize(frame));
            let value = g.tempo(tick);
            g.set(
                tick,
                delta.map(|d| value.saturating_add_signed(d).clamp(20, 400)),
            )?;
        }
        Tempo(delta) => g.bpm = g.bpm.saturating_add_signed(delta).clamp(20, 400),
        Meter => {
            anyhow::ensure!(g.meters.empty(), "Meter changes on this timeline");
            let presets = [(4, 4), (3, 4), (6, 8), (5, 4), (7, 8), (2, 4), (12, 8)];
            let i = presets
                .iter()
                .position(|v| *v == (g.beats, g.unit))
                .map_or(0, |i| (i + 1) % presets.len());
            (g.beats, g.unit) = presets[i];
        }
        Snap => {
            g.snap = match g.snap {
                0 => 1,
                1 => 2,
                2 => 4,
                _ => 0,
            }
        }
        Click => p.bar.click = !p.bar.click,
        Count => p.bar.count = !p.bar.count,
        Zoom(d) => p.bar.zoom(d, frame, p.len),
        Scroll(next) => p.bar.scroll(next),
        Loop => {
            if p.bar.looping {
                stop_loop(p, device);
                return Ok(true);
            }
            ensure!(seek.is_none_or(|s| s.target().is_none()), "Wait for seek");
            // Render the selected time range once, outside the callback.
            // The live graph remains parked and keeps all processor state.
            let current = p.rack.apply(m, &p.levels);
            let mut rendered = current.render(path, plugins)?;
            let mut audio = if c.solo == 0 {
                rendered.master
            } else {
                rendered
                    .stems
                    .remove(&current.nodes[c.solo - 1].id)
                    .unwrap()
            };
            let (a, b) = if p.view == 4 {
                (0, p.len)
            } else {
                p.timeline.range().unwrap_or((0, p.len))
            };
            let end = b.min(p.len);
            ensure!(a < end, "Clip outside master");
            audio.resize(end, [0.; 2]);
            audio.drain(..a);
            let mut player = device.lock();
            player.cursor.playing = false;
            player.monitor.audition = Some(Audition {
                audio,
                start: a,
                offset: 0,
                playing: true,
            });
            drop(player);
            p.bar.looping = true;
            p.notice = format!(
                "Loop {:.2} - {:.2}s",
                a as f64 / RATE as f64,
                end as f64 / RATE as f64
            );
            return Ok(true);
        }
    }
    if m.grid.bpm != p.bar.grid.bpm || m.grid.changes != p.bar.grid.changes {
        if p.bar.looping {
            stop_loop(p, device);
        }
        return Ok(true);
    }
    if m.grid != p.bar.grid {
        m.grid = p.bar.grid;
        p.notice = "Grid changed / S save".into();
    }
    let mut player = device.lock();
    player.monitor.grid = m.grid;
    player.monitor.click = p.bar.click;
    player.monitor.count_in = p.bar.count;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zoom_scroll_snap_and_waveform_share_coordinates() {
        let mut bar = Bar::default();
        bar.grid.snap = 1;
        let len = 192000;
        assert_eq!(bar.scale(len).time(X + 101), 24000);
        bar.zoom(1, 96000, len);
        let s = bar.scale(len);
        assert_eq!((s.start, s.span), (48000, 96000));
        assert_eq!(s.pixel(96000), 604);
        assert_eq!(s.time(610), 96000);
        let mut peaks = vec![0.; BINS];
        peaks[BINS / 2] = 0.8;
        assert_eq!(bar.peaks(&peaks).nth(WIDTH / 2), Some(0.8));
        bar.scroll(true);
        assert_eq!(bar.scale(len).time(X), 96000);
        for _ in 0..10 {
            bar.zoom(1, len, len);
        }
        assert_eq!(bar.scale(len).time(X + WIDTH), len);
        assert_eq!(bar.peaks(&peaks).count(), WIDTH);
    }
}
