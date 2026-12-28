//! Native read-only views of one revision. Only audition state changes here.
use crate::{
    audio::Frame,
    host::RATE,
    mix::{Mix, Source},
    playback::{Cursor, Player},
};
use anyhow::{Error, Result};
use sdl2::{
    event::Event,
    keyboard::Keycode,
    mouse::MouseButton,
    pixels::{Color, PixelFormatEnum},
    rect::Rect,
};
use std::{sync::Arc, time::Duration};
use volund::view::{
    at,
    piece::{Piece, Stage},
    sheet::{DARK, FAINT, HINT, INK, MARKS, NAME, SOFT, Sheet, Side, TITLE, UNIT},
};
const W: usize = 1024;
const H: usize = 620;
const X: usize = 208;
const WIDTH: usize = W - X - 24;
const TOP: usize = 116;
const ROW: usize = 76;
const VISIBLE: usize = 6;
const VIEWS: [&str; 3] = ["Timeline", "Console", "Wire"];

struct Row {
    id: String,
    kind: String,
    route: String,
    level: f32,
    peaks: Vec<f32>,
}

fn row(id: &str, kind: String, route: String, level: f32, signal: &[Frame], len: usize) -> Row {
    let mut peaks = vec![0f32; WIDTH];
    for (i, [l, r]) in signal.iter().take(len).enumerate() {
        let x = i * WIDTH / len;
        peaks[x] = peaks[x].max(l.abs()).max(r.abs());
    }
    Row {
        id: id.to_owned(),
        kind,
        route,
        level,
        peaks,
    }
}
fn rows(mix: &Mix, signals: &[Vec<Frame>]) -> Vec<Row> {
    let len = signals[0].len();
    let mut list = vec![row(
        "Master",
        "Stereo".into(),
        "Monitor".into(),
        1.,
        &signals[0],
        len,
    )];
    for (n, signal) in mix.nodes.iter().zip(&signals[1..]) {
        let kind = match n.source {
            Source::Track { revision, .. } => format!("Track   /   r{revision}"),
            Source::Bus => "Bus".into(),
        };
        let mut routes = vec![format!("Out   {}", n.output.as_deref().unwrap_or("off"))];
        for s in &n.sends {
            routes.push(format!("Send   {}  x {:.2}", s.to, s.level));
        }
        if let Some(k) = &n.sidechain {
            routes.push(format!("Key from   {k}"));
        }
        list.push(row(
            &n.id,
            kind,
            routes.join("       /       "),
            n.level,
            signal,
            len,
        ));
    }
    list
}
#[derive(Clone, Default)]
struct Panel {
    rows: Arc<Vec<Row>>,
    len: usize,
    view: usize,
    top: usize,
    solo: usize,
    playing: bool,
}
fn short(s: &str, n: usize) -> String {
    if s.chars().count() > n {
        format!("{}...", s.chars().take(n - 3).collect::<String>())
    } else {
        s.into()
    }
}
impl Piece for Panel {
    fn size(&self) -> (f32, f32) {
        (W as f32, H as f32)
    }
    fn draw(&self, to: &mut Sheet) {
        to.text("SMIDJA", at(24., 38.), TITLE, INK, Side::Left);
        to.text("48 kHz   /   Stereo", at(24., 60.), UNIT, SOFT, Side::Left);
        for (i, name) in VIEWS.iter().enumerate() {
            let x = X as f32 + i as f32 * 112.;
            to.text(
                name,
                at(x, 43.),
                NAME,
                if self.view == i { INK } else { SOFT },
                Side::Left,
            );
            if i == self.view {
                to.line(at(x, 58.), at(x + 72., 58.), 2., INK);
            }
        }
        to.text(
            if self.playing { "Pause" } else { "Play" },
            at(802., 43.),
            TITLE,
            INK,
            Side::Left,
        );
        to.text("Stop", at(915., 43.), TITLE, SOFT, Side::Left);
        to.line(at(0., 78.), at(W as f32, 78.), 1., HINT);
        to.text("Listen", at(24., 104.), UNIT, SOFT, Side::Left);
        for i in 0..=8 {
            let x = (X + i * WIDTH / 8) as f32;
            to.text(
                &format!("{:.2}s", self.len as f64 / RATE as f64 * i as f64 / 8.),
                at(x, 104.),
                MARKS,
                SOFT,
                if i == 8 { Side::Right } else { Side::Left },
            );
            if self.view == 0 {
                to.line(at(x, 110.), at(x, (TOP + ROW * VISIBLE) as f32), 1., FAINT);
            }
        }
        for (i, r) in self.rows.iter().enumerate().skip(self.top).take(VISIBLE) {
            let y = (TOP + ROW * (i - self.top)) as f32;
            to.line(at(0., y), at(W as f32, y), 1., HINT);
            if self.solo == i {
                to.line(at(8., y + 15.), at(8., y + 61.), 3., INK);
            }
            to.text(&short(&r.id, 16), at(24., y + 33.), NAME, INK, Side::Left);
            to.text(&r.kind, at(24., y + 53.), UNIT, SOFT, Side::Left);
            let x = X as f32;
            match self.view {
                0 => {
                    to.line(at(x, y + 38.), at(x + WIDTH as f32, y + 38.), 1., HINT);
                    for (col, peak) in r.peaks.iter().enumerate() {
                        if *peak > 0. {
                            let h = peak.sqrt().min(1.) * 30.;
                            let x = x + col as f32;
                            to.line(
                                at(x, y + 38. - h),
                                at(x, y + 38. + h),
                                1.,
                                if self.solo == i { INK } else { SOFT },
                            );
                        }
                    }
                }
                1 => {
                    let peak = r.peaks.iter().copied().fold(0f32, f32::max);
                    to.text(
                        &format!("Level   x {:.3}", r.level),
                        at(x, y + 42.),
                        NAME,
                        INK,
                        Side::Left,
                    );
                    to.line(at(388., y + 38.), at(795., y + 38.), 5., HINT);
                    to.line(
                        at(388., y + 38.),
                        at(388. + 407. * peak.min(1.), y + 38.),
                        5.,
                        INK,
                    );
                    to.text(
                        &format!("Peak   {:.1} dBFS", 20. * peak.log10()),
                        at(824., y + 42.),
                        NAME,
                        INK,
                        Side::Left,
                    );
                }
                _ => to.text(&short(&r.route, 85), at(x, y + 43.), NAME, INK, Side::Left),
            }
        }
        to.line(at(0., 572.), at(W as f32, 572.), 1., HINT);
        to.text("Space   Play / pause       Home   Stop       Arrows   Seek       Tab   View       Click a name to listen",at(24.,601.),UNIT,SOFT,Side::Left);
        to.text(
            &format!(
                "{} - {}  /  {}",
                self.top + 1,
                (self.top + VISIBLE).min(self.rows.len()),
                self.rows.len()
            ),
            at(998., 601.),
            UNIT,
            SOFT,
            Side::Right,
        );
    }
}

impl Panel {
    fn handle(&mut self, event: Event, c: &mut Cursor) -> bool {
        match event {
            Event::Quit { .. }
            | Event::KeyDown {
                keycode: Some(Keycode::Escape),
                ..
            } => return false,
            Event::KeyDown {
                keycode: Some(k),
                repeat: false,
                ..
            } => match k {
                Keycode::Space => c.toggle(self.len),
                Keycode::Home => c.stop(),
                Keycode::Left => c.seek(c.frame.saturating_sub(RATE as usize), self.len),
                Keycode::Right => c.seek(c.frame + RATE as usize, self.len),
                Keycode::Tab => self.view = (self.view + 1) % 3,
                _ => {}
            },
            Event::MouseWheel { y, .. } => {
                self.top = self
                    .top
                    .saturating_add_signed(-(y as isize))
                    .min(self.rows.len().saturating_sub(VISIBLE))
            }
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x,
                y,
                ..
            } if x >= 0 && y >= 0 => {
                let (x, y) = (x as usize, y as usize);
                if y < 78 {
                    match x {
                        X..=543 => self.view = (x - X) / 112,
                        780..=883 => c.toggle(self.len),
                        884..=980 => c.stop(),
                        _ => {}
                    }
                } else if y < TOP + ROW * VISIBLE {
                    if (X..=X + WIDTH).contains(&x) && (self.view == 0 || y < TOP) {
                        c.seek((x - X) * self.len / WIDTH, self.len);
                    } else if x < X && y >= TOP {
                        let i = self.top + (y - TOP) / ROW;
                        if i < self.rows.len() {
                            c.solo = if c.solo == i { 0 } else { i };
                        }
                    }
                }
            }
            _ => {}
        }
        true
    }
    fn pixels(&self) -> Vec<u8> {
        let mut stage = Stage::new(Box::new(self.clone()), DARK, 1.);
        let mut pixels = vec![0; W * H];
        stage.paint(&mut pixels);
        pixels.into_iter().flat_map(u32::to_ne_bytes).collect()
    }
}

fn panel(mix: &Mix, player: &Player) -> Panel {
    Panel {
        rows: Arc::new(rows(mix, &player.signals)),
        len: player.signals[0].len(),
        ..Panel::default()
    }
}
pub fn snapshot(mix: &Mix, player: &Player, view: &str, out: &std::path::Path) -> Result<()> {
    let mut panel = panel(mix, player);
    panel.view = VIEWS
        .iter()
        .position(|v| *v == view)
        .ok_or_else(|| anyhow::anyhow!("unknown view"))?;
    let pixels: Vec<u8> = panel
        .pixels()
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| p[..3].iter().copied())
        .collect();
    crate::project::publish(out, false, |file| {
        let mut encoder = png::Encoder::new(file, W as u32, H as u32);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&pixels)?;
        writer.finish()?;
        Ok(())
    })
}
pub fn run(mix: &Mix, player: Player) -> Result<()> {
    display(panel(mix, &player), player)
}
fn display(mut panel: Panel, player: Player) -> Result<()> {
    let sdl = sdl2::init().map_err(Error::msg)?;
    let mut device = player.open(&sdl)?;
    let video = sdl.video().map_err(Error::msg)?;
    let window = video
        .window("SMIDJA", W as u32, H as u32)
        .position_centered()
        .build()?;
    let mut canvas = window.into_canvas().software().build()?;
    let creator = canvas.texture_creator();
    let mut texture =
        creator.create_texture_streaming(PixelFormatEnum::ABGR8888, W as u32, H as u32)?;
    let mut pump = sdl.event_pump().map_err(Error::msg)?;
    let mut prev = None;
    device.resume();
    loop {
        for event in pump.poll_iter() {
            if !panel.handle(event, &mut device.lock().cursor) {
                return Ok(());
            }
        }
        let c = device.lock().cursor;
        panel.solo = c.solo;
        panel.playing = c.playing;
        let state = (panel.view, panel.top, panel.solo, panel.playing);
        if prev != Some(state) {
            texture.update(None, &panel.pixels(), W * 4)?;
            prev = Some(state);
        }
        canvas.copy(&texture, None, None).map_err(Error::msg)?;
        let x = X + (WIDTH * c.frame / panel.len);
        canvas.set_draw_color(Color::RGB(255, 160, 91));
        canvas
            .fill_rect(Rect::new(
                x as i32,
                79,
                2,
                if panel.view == 0 { 493 } else { 34 },
            ))
            .map_err(Error::msg)?;
        canvas.present();
        std::thread::sleep(Duration::from_millis(16));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sdl2::audio::AudioCallback;
    fn click(x: i32, y: i32) -> Event {
        Event::MouseButtonDown {
            timestamp: 0,
            window_id: 1,
            which: 0,
            mouse_btn: MouseButton::Left,
            clicks: 1,
            x,
            y,
        }
    }
    fn session() -> (Mix, Player) {
        let mix:Mix=serde_json::from_str(r#"{"version":1,"nodes":[{"id":"dry","source":{"track":{"project":1,"revision":0,"start":0}},"level":1,"output":"master","sends":[],"sidechain":null}]}"#).unwrap();
        let player = Player {
            cursor: Cursor::default(),
            signals: vec![vec![[0.25, -0.25]; 48000], vec![[0.125, -0.125]; 48000]],
        };
        (mix, player)
    }
    #[test]
    fn three_views_share_transport_and_leave_master_and_routes_intact() {
        let (m, mut p) = session();
        let saved = serde_json::to_vec(&m).unwrap();
        let mut gui = panel(&m, &p);
        gui.handle(click(802, 43), &mut p.cursor);
        gui.handle(click(604, 150), &mut p.cursor);
        assert_eq!(p.cursor.frame, 24000);
        gui.handle(click(30, 201), &mut p.cursor);
        let mut out = [0.; 2];
        p.callback(&mut out);
        assert_eq!(out, [0.125, -0.125]);
        gui.handle(click(30, 152), &mut p.cursor);
        for (i, x) in [220, 340, 460].into_iter().enumerate() {
            gui.handle(click(x, 40), &mut p.cursor);
            assert_eq!(gui.view, i);
            p.callback(&mut out);
            assert_eq!(out, [0.25, -0.25]);
        }
        assert_eq!(p.cursor.frame, 24004);
        gui.handle(click(924, 43), &mut p.cursor);
        assert!(!p.cursor.playing);
        assert_eq!(p.cursor.frame, 0);
        assert_eq!(serde_json::to_vec(&m).unwrap(), saved);
    }
    #[test]
    #[ignore = "requires SDL_AUDIODRIVER=dummy and SDL_VIDEODRIVER=dummy"]
    fn virtual_audio_device_advances_and_window_accepts_events() {
        assert_eq!(std::env::var("SDL_AUDIODRIVER").as_deref(), Ok("dummy"));
        assert_eq!(std::env::var("SDL_VIDEODRIVER").as_deref(), Ok("dummy"));
        let (m, p) = session();
        let sdl = sdl2::init().unwrap();
        let mut device = p.open(&sdl).unwrap();
        device.lock().cursor.toggle(48000);
        device.resume();
        let start = std::time::Instant::now();
        while device.lock().cursor.frame == 0 {
            assert!(start.elapsed() < Duration::from_secs(3));
            std::thread::sleep(Duration::from_millis(5));
        }
        device.pause();
        let player = device.close_and_get_callback();
        let sender = sdl.event().unwrap().event_sender();
        let controller = std::thread::spawn(move || {
            for e in [
                click(604, 150),
                click(340, 40),
                click(460, 40),
                click(924, 43),
                Event::Quit { timestamp: 0 },
            ] {
                std::thread::sleep(Duration::from_millis(100));
                sender.push_event(e).unwrap();
            }
        });
        run(&m, player).unwrap();
        controller.join().unwrap();
    }
}
