//! Native views of the same mix. Edited levels are saved to a separate file.
mod arrange;
mod browser;
pub mod capture;
mod console;
mod engine;
#[cfg(test)]
mod input_test;
mod keyboard;
pub mod latency;
mod partial;
mod piano;
mod rack;
mod recovery;
mod seek;
pub mod stream;
mod transport;
use crate::{
    audio::Frame,
    host::RATE,
    mix::{Mix, Source},
    playback::{Cursor, Player},
};
use anyhow::{Error, Result};
use console::{Action, Editor};
use sdl2::{
    event::Event,
    keyboard::Keycode,
    mouse::MouseButton,
    pixels::{Color, PixelFormatEnum},
    rect::Rect,
};
use std::path::Path;
use std::{sync::Arc, time::Duration};
use volund::view::{
    at,
    piece::{Piece, Stage},
    sheet::{DARK, FAINT, HINT, INK, MARKS, NAME, SOFT, Sheet, Side, TITLE, UNIT},
};
const W: usize = 1024;
const H: usize = 680;
const X: usize = 208;
const WIDTH: usize = W - X - 24;
const TOP: usize = 116;
const ROW: usize = 76;
const VISIBLE: usize = 6;
const VIEWS: [&str; 5] = ["Timeline", "Console", "Wire", "FX", "Piano"];

struct Row {
    id: String,
    kind: String,
    route: String,
    peaks: Vec<f32>,
}

fn row(id: &str, kind: String, route: String, signal: &[Frame], len: usize) -> Row {
    let mut peaks = vec![0f32; transport::BINS];
    for (i, [l, r]) in signal.iter().take(len).enumerate() {
        let x = i * transport::BINS / len;
        peaks[x] = peaks[x].max(l.abs()).max(r.abs());
    }
    Row {
        id: id.to_owned(),
        kind,
        route,
        peaks,
    }
}
fn rows(mix: &Mix, signals: &[Vec<Frame>]) -> Vec<Row> {
    let len = signals[0].len();
    let mut list = vec![row(
        "Master",
        "Stereo".into(),
        "Monitor".into(),
        &signals[0],
        len,
    )];
    for (n, signal) in mix.nodes.iter().zip(&signals[1..]) {
        let kind = match n.source {
            Source::Track { revision, .. } => format!("Track   /   r{revision}"),
            Source::Audio { .. } => "Audio".into(),
            Source::Midi(ref p) if p.sf2.is_some() => "MIDI   /   SF2".into(),
            Source::Midi(ref p) => format!("MIDI   /   {:?}", p.voice),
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
            signal,
            len,
        ));
    }
    list
}
#[derive(Clone, Default)]
struct Panel {
    browser: Option<browser::Browser>,
    rows: Arc<Vec<Row>>,
    len: usize,
    view: usize,
    top: usize,
    solo: usize,
    playing: bool,
    levels: Vec<f32>,
    notice: String,
    live: bool,
    rack: rack::Rack,
    timeline: arrange::Timeline,
    roll: piano::Roll,
    bar: transport::Bar,
    recording: bool,
}
// Our views already rasterize on the CPU. SDL's X11 emulated framebuffer
// can additionally load a software OpenGL stack just to copy those pixels.
fn video_output(sdl: &sdl2::Sdl) -> Result<sdl2::VideoSubsystem> {
    let video = sdl.video().map_err(Error::msg)?;
    if video.current_video_driver() == "x11" {
        sdl2::hint::set_with_priority(
            "SDL_FRAMEBUFFER_ACCELERATION",
            "0",
            &sdl2::hint::Hint::Default,
        );
    }
    Ok(video)
}
fn invalidates_view(event: &Event) -> bool {
    matches!(
        event,
        Event::Window { .. } | Event::RenderTargetsReset { .. } | Event::RenderDeviceReset { .. }
    )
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
        if let Some(list) = &self.browser {
            list.draw(to, &self.notice);
            return;
        }
        to.text(
            if self.recording { "End R" } else { "Rec R" },
            at(130., 36.),
            NAME,
            INK,
            Side::Left,
        );
        if self.rows.is_empty() {
            capture::draw_welcome(to, self);
            return;
        }
        for (i, name) in VIEWS.iter().enumerate() {
            let x = [208., 300., 445., 507., 383.][i];
            to.text(
                name,
                at(x, 43.),
                NAME,
                if self.view == i { INK } else { SOFT },
                Side::Left,
            );
            if i == self.view {
                to.line(
                    at(x, 58.),
                    at(x + if i >= 2 { 42. } else { 72. }, 58.),
                    2.,
                    INK,
                );
            }
        }
        to.text("Save   S", at(570., 38.), NAME, INK, Side::Left);
        to.text("Export   E", at(677., 38.), NAME, INK, Side::Left);
        to.text(
            &short(&self.notice, 27),
            at(570., 60.),
            UNIT,
            SOFT,
            Side::Left,
        );
        to.text(
            if self.playing { "Pause" } else { "Play" },
            at(802., 43.),
            TITLE,
            INK,
            Side::Left,
        );
        to.text("Stop", at(915., 43.), TITLE, SOFT, Side::Left);
        to.line(at(0., 78.), at(W as f32, 78.), 1., HINT);
        self.bar.draw(to, self.view);
        if self.view == 4 {
            self.roll.draw(to, self);
            return;
        }
        if self.view == 3 {
            self.rack.draw(to, self);
            return;
        }
        to.text("Listen", at(24., 104.), UNIT, SOFT, Side::Left);
        if self.view == 1 {
            to.text("Gain", at(X as f32, 104.), UNIT, SOFT, Side::Left);
            for (x, label) in [
                (340., "Mute"),
                (440., "-12"),
                (540., "0 dB"),
                (640., "+7"),
                (740., "+12"),
            ] {
                to.text(label, at(x, 104.), MARKS, SOFT, Side::Left);
            }
            to.text(
                if self.live {
                    "Live peak"
                } else {
                    "Peak at open"
                },
                at(800., 104.),
                UNIT,
                SOFT,
                Side::Left,
            );
        } else if self.view == 0 {
            self.bar.scale(self.len).ruler(to);
            to.text("Bar . Beat", at(190., 104.), UNIT, SOFT, Side::Right);
        } else {
            for i in 0..=8 {
                let x = (X + i * WIDTH / 8) as f32;
                to.text(
                    &format!("{:.2}s", self.len as f64 / RATE as f64 * i as f64 / 8.),
                    at(x, 104.),
                    MARKS,
                    SOFT,
                    if i == 8 { Side::Right } else { Side::Left },
                );
            }
        }
        for (i, r) in self.rows.iter().enumerate().skip(self.top).take(VISIBLE) {
            let y = (TOP + ROW * (i - self.top)) as f32;
            to.line(at(0., y), at(W as f32, y), 1., HINT);
            if self.solo == i {
                to.line(at(8., y + 15.), at(8., y + 61.), 3., INK);
            }
            to.text(
                &short(&r.id, if self.view == 0 && i != 0 { 12 } else { 16 }),
                at(24., y + 33.),
                NAME,
                INK,
                Side::Left,
            );
            to.text(&r.kind, at(24., y + 53.), UNIT, SOFT, Side::Left);
            let x = X as f32;
            match self.view {
                0 => {
                    self.timeline.draw(to, i, y, self.bar.scale(self.len));
                    to.line(at(x, y + 38.), at(x + WIDTH as f32, y + 38.), 1., HINT);
                    for (col, peak) in self.bar.peaks(&r.peaks).enumerate() {
                        if peak > 0. {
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
                    if i == 0 {
                        to.text("Master output", at(x, y + 42.), NAME, SOFT, Side::Left);
                    } else {
                        let level = self.levels[i - 1];
                        let label = if level == 0. {
                            "Mute".into()
                        } else {
                            format!("{:+.1} dB", 20. * level.log10())
                        };
                        to.text(&label, at(x, y + 43.), NAME, INK, Side::Left);
                        let thumb = console::position(level);
                        let line = y + 38.;
                        to.line(at(340., line), at(740., line), 3., HINT);
                        to.line(at(340., line), at(thumb, line), 3., SOFT);
                        for tick in 0..=16 {
                            let xx = 340. + 25. * tick as f32;
                            to.line(
                                at(xx, line + 9.),
                                at(xx, line + if tick % 4 == 0 { 16. } else { 12. }),
                                1.,
                                if tick == 8 { INK } else { HINT },
                            );
                        }
                        to.line(at(thumb, line - 11.), at(thumb, line + 11.), 9., INK);
                        to.line(at(thumb, line - 6.), at(thumb, line + 6.), 1., FAINT);
                    }
                    to.line(at(800., y + 38.), at(984., y + 38.), 5., HINT);
                    if !self.live {
                        let peak = r.peaks.iter().copied().fold(0f32, f32::max);
                        to.line(
                            at(800., y + 38.),
                            at(800. + 184. * peak.sqrt().min(1.), y + 38.),
                            5.,
                            INK,
                        );
                    }
                }
                _ => to.text(&short(&r.route, 85), at(x, y + 43.), NAME, INK, Side::Left),
            }
        }
        to.line(at(0., 572.), at(W as f32, 572.), 1., HINT);
        let help = if self.view == 0 {
            "Drag / trim    X Split    D Copy    Del Remove    F Fade    J Crossfade    M Mute    [ ] Pan    Z / Y Undo / redo    Space Play"
        } else if self.view == 1 {
            "Drag gain    Double-click for 0 dB    Z Undo    Y Redo    S Save copy    Space Play / pause"
        } else {
            "Space Play / pause    Home Stop    Arrows Seek    Tab View    Click name to listen"
        };
        to.text(help, at(24., 601.), UNIT, SOFT, Side::Left);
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
    fn saved(&self, base: &Option<Self>) -> bool {
        base.as_ref().is_some_and(|s| {
            self.levels == s.levels
                && self.rack.slots == s.rack.slots
                && self.timeline.layout == s.timeline.layout
                && self.bar.grid == s.bar.grid
                && self.roll.parts == s.roll.parts
        })
    }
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
                Keycode::Tab => self.view = [1, 4, 3, 0, 2][self.view],
                Keycode::P => self.view = 4,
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
                        X..=290 => self.view = 0,
                        291..=374 => self.view = 1,
                        375..=438 => self.view = 4,
                        439..=489 => self.view = 2,
                        490..=543 => self.view = 3,
                        780..=883 => c.toggle(self.len),
                        884..=980 => c.stop(),
                        _ => {}
                    }
                } else if self.view == 4 && y < TOP && (X..=X + WIDTH).contains(&x) {
                    c.seek(self.bar.scale(self.len).time(x), self.len);
                } else if !matches!(self.view, 3 | 4) && y < TOP + ROW * VISIBLE {
                    if (X..=X + WIDTH).contains(&x)
                        && (self.view == 0 || (y < TOP && self.view == 2))
                    {
                        c.seek(
                            if self.view == 0 {
                                self.bar.scale(self.len).time(x)
                            } else {
                                (x - X) * self.len / WIDTH
                            },
                            self.len,
                        );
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
    let mut rack = rack::Rack::new(mix);
    rack.span = player.signals[0].len();
    let mut bar = transport::Bar::default();
    bar.grid = mix.grid;
    Panel {
        bar,
        roll: piano::Roll::load(mix),
        rows: Arc::new(rows(mix, &player.signals)),
        len: player.signals[0].len(),
        levels: mix.levels(),
        rack,
        ..Panel::default()
    }
}
pub fn sessions_snapshot(out: &Path) -> Result<()> {
    let panel = Panel {
        browser: Some(browser::Browser::scan()?),
        ..Panel::default()
    };
    png_file(out, panel.pixels(), W, H)
}
pub fn welcome_snapshot(out: &Path) -> Result<()> {
    png_file(out, Panel::default().pixels(), W, H)
}
pub fn snapshot(
    path: &Path,
    mix: &Mix,
    player: &Player,
    view: &str,
    out: &std::path::Path,
) -> Result<()> {
    let mut panel = panel(mix, player);
    panel.timeline = arrange::Timeline::load(mix, path)?;
    let view = if let Some(id) = view.strip_prefix("Piano:") {
        panel.roll.focus(mix, id)?;
        "Piano"
    } else if let Some(name) = view.strip_prefix("FX:") {
        panel.rack.select(&panel.rows, name)?;
        "FX"
    } else {
        view
    };
    panel.view = VIEWS
        .iter()
        .position(|v| *v == view)
        .ok_or_else(|| anyhow::anyhow!("unknown view"))?;
    png_file(out, panel.pixels(), W, H)
}
fn png_file(out: &Path, rgba: Vec<u8>, width: usize, height: usize) -> Result<()> {
    let pixels: Vec<u8> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| p[..3].iter().copied())
        .collect();
    crate::project::publish(out, false, |file| {
        let mut encoder = png::Encoder::new(file, width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgb);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&pixels)?;
        writer.finish()?;
        Ok(())
    })
}
pub fn run(mix: &Mix, mut player: Player, session: Option<(&Path, &[&str])>) -> Result<()> {
    let mut working = mix.clone();
    let mut notice = String::new();
    let mut recovery = None;
    let mut restored = false;
    if let Some((path, plugins)) = session {
        let load = (|| -> Result<recovery::Recovery> {
            let checkpoint = recovery::Recovery::open(path)?;
            if let Some(copy) = checkpoint.load()? {
                player = Player::new(&copy, copy.render(path, plugins)?);
                working = copy;

                restored = true;
            }
            notice = checkpoint.notice().into();
            Ok(checkpoint)
        })();
        match load {
            Ok(r) => recovery = Some(r),
            Err(e) => {
                eprintln!("Recovery unavailable: {e:#}");
                notice = "Autosave unavailable".into();
            }
        }
    }
    let mut panel = panel(&working, &player);
    panel.notice = notice;
    let mut edits = arrange::History::default();
    let mut rec: Option<capture::Recording> = None;
    let mut keys: Option<keyboard::Recording> = None;
    if let Some((path, _)) = session {
        panel.timeline = arrange::Timeline::load(&working, path)?;
    }
    if matches!(working.nodes[0].source, Source::Midi(_)) {
        panel.view = 4;
    }
    let mut saved = (!restored).then(|| panel.clone());
    panel.live = session.is_some();
    if panel.live {
        player.signals.clear();
    }
    let mut editor = Editor::default();
    let mut refresh = false;
    let mut history = rack::History::default();

    let mut warned = false;
    let mut meters = vec![0f32; panel.rows.len()];
    let mut peaks = meters.clone();
    let sdl = sdl2::init().map_err(Error::msg)?;
    let mut device = player.open(&sdl)?;
    let video = video_output(&sdl)?;
    let window = video
        .window(
            &session.map_or_else(
                || "SMIDJA".into(),
                |(p, _)| format!("SMIDJA   /   {}", p.display()),
            ),
            W as u32,
            H as u32,
        )
        .position_centered()
        .build()?;
    let mut canvas = window.into_canvas().software().build()?;
    let creator = canvas.texture_creator();
    let mut texture =
        creator.create_texture_streaming(PixelFormatEnum::ABGR8888, W as u32, H as u32)?;
    let mut pump = sdl.event_pump().map_err(Error::msg)?;
    let mut prev = None;
    let mut last_frame = 0;
    let mut engine = engine::Engine::default();
    if let Some((path, plugins)) = session {
        panel.rack.discover(plugins)?;
        let (graph, instances, spare) = engine::Engine::prepare(&working, path, plugins)?;
        if graph.frames != panel.len {
            graph.finish(instances);
            anyhow::bail!("live and preview lengths differ");
        }
        device.lock().graph = Some(graph);
        engine.active = instances;
        engine.seek = Some(spare);
    }
    device.resume();
    let result = (|| -> Result<()> {
        loop {
            engine.collect(&mut device);
            let full = if let Some(k) = &mut keys {
                let old = panel.notice.clone();
                let done = k.pump(&mut device, &mut panel.notice);
                if old != panel.notice {
                    prev = None;
                }
                done
            } else if let Some(r) = &mut rec {
                let frames = r.frames();
                let notice = if r.backup_stopped() {
                    "REC / backup stopped / R stop".into()
                } else if device.lock().monitor.counting() {
                    "Count in / R cancel".into()
                } else {
                    format!("REC {}s  -{}fr / R stop", frames / RATE as usize, r.delay)
                };
                if panel.notice != notice {
                    panel.notice = notice;
                    prev = None;
                }
                frames + r.start >= crate::audio::MAX_FRAMES
            } else {
                false
            };
            for event in full
                .then_some(Event::Quit { timestamp: 0 })
                .into_iter()
                .chain(pump.poll_iter())
            {
                if invalidates_view(&event) {
                    prev = None;
                }
                if matches!(
                    event,
                    Event::MouseButtonDown { .. }
                        | Event::KeyDown {
                            keycode: Some(_),
                            ..
                        }
                ) && !matches!(
                    event,
                    Event::KeyDown {
                        keycode: Some(Keycode::Escape),
                        ..
                    }
                ) {
                    warned = false;
                }
                if let Some((path, plugins)) = session {
                    use arrange::{Edit, Response};
                    let mut midi_stop = None;
                    let mut mic_backup = None;
                    let action = (|| -> Result<Response> {
                        if keys.is_some() {
                            if keyboard::toggle(&event)
                                || capture::quit(&event)
                                || capture::toggle(&event)
                                || matches!(
                                    event,
                                    Event::KeyDown {
                                        keycode: Some(Keycode::Space | Keycode::Home),
                                        repeat: false,
                                        ..
                                    } | Event::MouseButtonDown {
                                        mouse_btn: MouseButton::Left,
                                        x: 790..=980,
                                        y: 0..=77,
                                        ..
                                    }
                                )
                            {
                                let k = keys.take().unwrap();
                                panel.recording = false;
                                midi_stop = Some((k.start, k.interrupted));
                                return k.finish(&mut device);
                            }
                            return Ok(Response::Redraw);
                        }
                        if rec.is_none() && panel.view == 4 && keyboard::toggle(&event) {
                            anyhow::ensure!(
                                engine.seek.as_ref().and_then(|s| s.target()).is_none(),
                                "Wait for seek"
                            );
                            keys = Some(keyboard::Recording::open(&panel, &mut device)?);
                            panel.roll.cancel();
                            panel.recording = true;
                            panel.notice = "MIDI REC / B stop".into();
                            return Ok(Response::Redraw);
                        }
                        if rec.is_none()
                            && transport::handle(
                                &event,
                                &mut panel,
                                &mut working,
                                (path, plugins),
                                &mut device,
                                engine.seek.as_ref(),
                            )?
                        {
                            if panel.bar.grid.bpm != working.grid.bpm
                                || panel.bar.grid.changes != working.grid.changes
                            {
                                let g = panel.bar.grid;
                                panel.bar.grid = working.grid;
                                return Ok(Response::Apply(Edit::Tempo(Box::new(g))));
                            }
                            return Ok(Response::Redraw);
                        }
                        if capture::toggle(&event)
                            || rec.is_some()
                                && (capture::quit(&event)
                                    || matches!(
                                        event,
                                        Event::MouseButtonDown {
                                            mouse_btn: MouseButton::Left,
                                            x: 884..=980,
                                            y: 0..=77,
                                            ..
                                        } | Event::KeyDown {
                                            keycode: Some(Keycode::Space | Keycode::Home),
                                            repeat: false,
                                            ..
                                        }
                                    ))
                        {
                            if let Some(r) = rec.take() {
                                panel.recording = false;
                                let mut player = device.lock();
                                player.cursor.playing = false;
                                player.monitor.finish_take();
                                drop(player);
                                let mut r = r;
                                if r.frames() == 0 {
                                    panel.notice = "Take cancelled".into();
                                    return Ok(Response::Redraw);
                                }
                                let start = r.start;
                                let (pcm, backup) = r.finish()?;
                                mic_backup = backup;
                                return Ok(Response::Apply(Edit::Take(start, pcm)));
                            }
                            anyhow::ensure!(
                                working.nodes.len() < crate::mix::MAX_NODES,
                                "Track limit reached"
                            );
                            anyhow::ensure!(
                                engine.seek.as_ref().and_then(|s| s.target()).is_none(),
                                "Wait for seek"
                            );
                            rec = Some(capture::Recording::open(&sdl, Some(&mut device), path)?);
                            panel.recording = true;
                            panel.notice = "Recording / R to stop".into();
                            return Ok(Response::Redraw);
                        }
                        if rec.is_some() {
                            return Ok(Response::Redraw);
                        }
                        if let Event::DropFile { ref filename, .. } = event {
                            if Path::new(filename)
                                .extension()
                                .is_some_and(|e| e.eq_ignore_ascii_case("sf2"))
                            {
                                anyhow::ensure!(panel.view == 4, "Drop SF2 in Piano");
                                let (row, part) = panel.roll.attach(filename)?;
                                return Ok(Response::Apply(Edit::Notes(row, part)));
                            }
                            return Ok(Response::Apply(Edit::Import(filename.clone())));
                        }
                        if matches!(
                            event,
                            Event::KeyDown {
                                keycode: Some(Keycode::E),
                                repeat: false,
                                ..
                            } | Event::MouseButtonDown {
                                mouse_btn: MouseButton::Left,
                                x: 664..=778,
                                y: 10..=70,
                                ..
                            }
                        ) {
                            let dest = arrange::export(
                                &panel.rack.apply(&working, &panel.levels),
                                path,
                                plugins,
                            )?;
                            println!("exported {}", dest.display());
                            panel.notice =
                                format!("WAV {}", dest.file_name().unwrap().to_string_lossy());
                            return Ok(Response::Redraw);
                        }
                        if panel.view == 4 {
                            if matches!(
                                event,
                                Event::KeyDown {
                                    keycode: Some(Keycode::I),
                                    repeat: false,
                                    ..
                                } | Event::MouseButtonDown {
                                    mouse_btn: MouseButton::Left,
                                    x: 0..=145,
                                    y: 518..=571,
                                    ..
                                }
                            ) {
                                let name = piano::export(&working, path)?;
                                panel.notice = format!("MIDI {name}");
                                return Ok(Response::Redraw);
                            }
                            return panel.roll.handle(
                                &event,
                                panel.bar.scale(panel.len),
                                &mut device,
                            );
                        }
                        if panel.view == 0
                            && matches!(
                                event,
                                Event::KeyDown {
                                    keycode: Some(Keycode::N),
                                    repeat: false,
                                    ..
                                }
                            )
                        {
                            return Ok(Response::Apply(Edit::NewMidi));
                        }
                        if panel.view == 0 {
                            let current = device.lock().cursor;
                            let pos = engine.seek.as_ref().map_or(current, |s| s.cursor(current));
                            if matches!(event, Event::MouseButtonDown { .. }) {
                                prev = None;
                            }
                            return Ok(panel.timeline.handle(
                                &event,
                                panel.top,
                                panel.bar.scale(panel.len),
                                pos.frame,
                            ));
                        }
                        Ok(Response::Pass)
                    })()
                    .and_then(|a| {
                        if let Response::Apply(edit) = a {
                            let rewind = if let Edit::Take(start, _) = &edit {
                                Some(*start)
                            } else {
                                midi_stop.map(|(pos, _)| pos)
                            };
                            edits.apply(
                                edit,
                                &mut panel,
                                &mut working,
                                (path, plugins),
                                &mut device,
                                &mut engine,
                            )?;
                            let mut mic_kept = false;
                            if let Some(temp) = mic_backup {
                                mic_kept = true;
                                if let Some(checkpoint) = recovery.as_mut() {
                                    match checkpoint
                                        .write(&panel.rack.apply(&working, &panel.levels))
                                        .and_then(|()| temp.discard())
                                    {
                                        Ok(()) => mic_kept = false,
                                        Err(e) => eprintln!("Mic checkpoint retained: {e:#}"),
                                    }
                                }
                            }
                            if let Some(start) = rewind
                                && let Some(seek) = &mut engine.seek
                            {
                                seek.request(start, false);
                            }
                            refresh = false;
                            meters.resize(panel.rows.len(), 0.);
                            peaks.resize(panel.rows.len(), 0.);
                            panel.notice = if mic_kept {
                                "Mic checkpoint kept / S save"
                            } else if midi_stop.is_some_and(|(_, lost)| lost) {
                                "MIDI stopped / partial"
                            } else if panel.saved(&saved) {
                                "Saved"
                            } else {
                                "Unsaved"
                            }
                            .into();
                            return Ok(Response::Redraw);
                        }
                        Ok(a)
                    });
                    match action {
                        Ok(Response::Pass) => {}
                        Ok(_) => {
                            prev = None;
                            continue;
                        }
                        Err(e) => {
                            panel.roll.cancel();
                            eprintln!("Studio: {e:#}");
                            panel.notice = e.to_string();
                            prev = None;
                            continue;
                        }
                    }
                }
                if panel.view == 3
                    && let Some(args) = session
                {
                    if history.idle_motion(&event, &panel.rack) {
                        continue;
                    }
                    let before = panel.rack.clone();
                    let backup = history.clone();
                    let edit = history.handle(&event, &mut panel.rack).and_then(|handled| {
                        if handled {
                            rack::sync(
                                &before,
                                &mut panel,
                                &working,
                                args,
                                &mut device,
                                &mut engine,
                            )?;
                            refresh |= before.slots != panel.rack.slots;
                        }
                        Ok(handled)
                    });
                    match edit {
                        Ok(false) => {}
                        Ok(true) => {
                            panel.notice = if panel.saved(&saved) {
                                "Saved"
                            } else {
                                "Unsaved"
                            }
                            .into();
                            prev = None;
                            continue;
                        }
                        Err(e) => {
                            panel.rack = before;
                            panel.rack.cancel_drag();
                            history = backup;
                            eprintln!("FX: {e:#}");
                            panel.notice = e.to_string();
                            prev = None;
                            continue;
                        }
                    }
                }
                match editor.handle(&event, &mut panel) {
                    Action::Level(i) => {
                        refresh = true;
                        let mut player = device.lock();
                        let playing = player.cursor.playing;
                        if let Some(g) = &mut player.graph {
                            g.set_level(i, panel.levels[i], playing);
                        }
                        drop(player);
                        if let Some(seek) = &mut engine.seek {
                            seek.level(i, panel.levels[i]);
                        }
                        panel.notice = if panel.saved(&saved) {
                            "Saved levels"
                        } else {
                            "Unsaved"
                        }
                        .into();
                        prev = None;
                    }
                    Action::Save => {
                        if let Some((path, _)) = session {
                            panel.notice = match console::save(
                                mix,
                                path,
                                &panel.rack.apply(&working, &panel.levels),
                            ) {
                                Ok(dest) => {
                                    saved = Some(panel.clone());
                                    if let Some(r) = &mut recovery
                                        && let Err(e) = r.clear()
                                    {
                                        eprintln!("Recovery cleanup: {e:#}");
                                    }
                                    println!("saved {}", dest.display());
                                    format!("Saved {}", dest.file_name().unwrap().to_string_lossy())
                                }
                                Err(e) => {
                                    eprintln!("save failed: {e}");
                                    "Save failed".into()
                                }
                            };
                            prev = None;
                        }
                    }
                    Action::None => {}
                }
                let mut player = device.lock();
                let mut proposed = engine
                    .seek
                    .as_ref()
                    .map_or(player.cursor, |s| s.cursor(player.cursor));
                let old = proposed.frame;
                if !panel.handle(event, &mut proposed) {
                    if warned || panel.saved(&saved) {
                        return Ok(());
                    }
                    player.cursor.playing = false;
                    if let Some(s) = &mut engine.seek
                        && let Some((pos, _)) = s.target()
                    {
                        s.request(pos, false);
                    }
                    drop(player);
                    warned = true;
                    panel.notice = "S save / Esc discard".into();
                    prev = None;
                    continue;
                }
                if panel.view != 4 {
                    panel.roll.cancel();
                }
                if let Some(s) = &mut engine.seek
                    && (old != proposed.frame || s.target().is_some())
                {
                    // Keep the playing graph and its actual clock together.
                    // While waiting, pause acts immediately. Play from a
                    // stopped cursor starts only once the target is ready.
                    player.cursor.solo = proposed.solo;
                    player.cursor.playing &= proposed.playing;
                    s.request(proposed.frame, proposed.playing);
                } else {
                    player.cursor = proposed;
                }
            }
            if rec.is_none()
                && keys.is_none()
                && let Some(r) = &mut recovery
                && r.due()
            {
                let checkpoint = if panel.saved(&saved) {
                    r.clear()
                } else {
                    r.write(&panel.rack.apply(&working, &panel.levels))
                };
                if let Err(e) = checkpoint {
                    eprintln!("Autosave: {e:#}");
                    panel.notice = "Autosave failed".into();
                    prev = None;
                }
            }
            if refresh
                && panel.view == 0
                && let Some((path, plugins)) = session
            {
                refresh = false;
                let current = panel.rack.apply(&working, &panel.levels);
                match current.render(path, plugins) {
                    Ok(mixdown) => {
                        let preview = Player::new(&current, mixdown);
                        panel.rows = Arc::new(rows(&current, &preview.signals));
                    }
                    Err(err) => {
                        eprintln!("Preview: {err:#}");
                        panel.notice = "Waveform refresh failed".into();
                    }
                }
                prev = None;
            }
            if let Some(s) = &mut engine.seek {
                match s.poll() {
                    Ok(true) => s.commit(&mut device.lock(), &mut engine.active),
                    Ok(false) => {}
                    Err(err) => {
                        panel.notice = err.to_string();
                        prev = None;
                        eprintln!("Seek: {err}");
                    }
                }
            }
            let c = {
                let mut player = device.lock();
                if let Some(e) = player.fault {
                    anyhow::bail!("{e}");
                }
                if let Some(g) = &mut player.graph {
                    g.peaks(&mut peaks);
                }
                let mut cursor = player.cursor;
                if let Some(a) = &player.monitor.audition {
                    cursor.frame = a.start + a.offset;
                    cursor.playing = a.playing;
                }
                cursor
            };
            let requested = engine.seek.as_ref().and_then(|s| s.target());
            let c = engine.seek.as_ref().map_or(c, |s| s.cursor(c));
            if matches!(panel.view, 0 | 4)
                && c.playing
                && panel.bar.follow(last_frame, c.frame, panel.len)
            {
                prev = None;
            }
            let moved = last_frame != c.frame;
            last_frame = c.frame;
            panel.solo = c.solo;
            panel.playing = c.playing;
            let state = (
                panel.view,
                panel.top,
                panel.solo,
                panel.playing,
                panel.bar.looping,
                requested.is_some(),
            );
            let changed = prev != Some(state);
            if changed {
                if requested.is_some() {
                    let mut busy = panel.clone();
                    busy.notice = "Seeking...".into();
                    texture.update(None, &busy.pixels(), W * 4)?;
                } else {
                    texture.update(None, &panel.pixels(), W * 4)?;
                }
                prev = Some(state);
            }
            let mut meters_changed = false;
            for (m, &peak) in meters.iter_mut().zip(&peaks) {
                let old = *m;
                *m = peak.max(*m * 0.91);
                meters_changed |= old != *m && old.max(*m) > 0.00001;
            }
            if changed || moved || (panel.view == 1 && meters_changed) {
                canvas.copy(&texture, None, None).map_err(Error::msg)?;
                if panel.view == 1 && panel.live {
                    for (i, &v) in meters.iter().skip(panel.top).take(VISIBLE).enumerate() {
                        let width = (v.sqrt().min(1.) * 184.) as u32;
                        if width > 0 {
                            canvas.set_draw_color(if v > 1. {
                                Color::RGB(240, 98, 68)
                            } else {
                                Color::RGB(152, 223, 194)
                            });
                            canvas
                                .fill_rect(Rect::new(800, (TOP + ROW * i + 36) as i32, width, 5))
                                .map_err(Error::msg)?;
                        }
                    }
                }
                let x = if matches!(panel.view, 0 | 4) {
                    panel.bar.scale(panel.len).pixel(c.frame)
                } else {
                    (X + WIDTH * c.frame / panel.len) as i32
                };
                if matches!(panel.view, 0 | 2 | 4) && (X as i32..=(X + WIDTH) as i32).contains(&x) {
                    canvas.set_draw_color(Color::RGB(255, 160, 91));
                    canvas
                        .fill_rect(Rect::new(
                            x,
                            79,
                            2,
                            if matches!(panel.view, 0 | 4) { 493 } else { 34 },
                        ))
                        .map_err(Error::msg)?;
                }
                if panel.view == 3
                    && let Some((x, y, h)) = panel.rack.marker(c.frame)
                {
                    canvas.set_draw_color(Color::RGB(255, 160, 91));
                    canvas
                        .fill_rect(Rect::new(x, y, 2, h))
                        .map_err(Error::msg)?;
                }
                canvas.present();
            }
            std::thread::sleep(Duration::from_millis(
                if requested.is_some() || keys.is_some() {
                    2
                } else {
                    16
                },
            ));
        }
    })();
    device.pause();
    let mut player = device.close_and_get_callback();
    engine.finish(&mut player);
    if result.is_ok()
        && let Some(r) = &mut recovery
    {
        r.clear()?;
    }
    result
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
    fn release(x: i32, y: i32) -> Event {
        Event::MouseButtonUp {
            timestamp: 0,
            window_id: 1,
            which: 0,
            mouse_btn: MouseButton::Left,
            clicks: 1,
            x,
            y,
        }
    }
    fn motion(x: i32, y: i32) -> Event {
        Event::MouseMotion {
            timestamp: 0,
            window_id: 1,
            which: 0,
            mousestate: sdl2::mouse::MouseState::from_sdl_state(1),
            x,
            y,
            xrel: 0,
            yrel: 0,
        }
    }

    #[test]
    fn drag_reorders_across_rows_but_commits_only_on_drop() -> Result<()> {
        let (mut m, _) = session();
        for i in 0..5 {
            m.nodes[0].after.push(crate::insert::Insert {
                product: crate::host::PRODUCT.into(),
                sha256: "a".repeat(64),
                values: [("gain".into(), i as f32)].into(),
                bypassed: i == 0,
                automation: Default::default(),
            });
        }
        let mut r = rack::Rack::new(&m);
        let mut history = rack::History::default();
        let original = r.slots.clone();
        for event in [
            click(360, 165),
            motion(249, 199),
            release(100, 318),
            click(360, 165),
            motion(249, 199),
            key(Keycode::Escape),
            click(360, 165),
            motion(249, 199),
        ] {
            history.handle(&event, &mut r)?;
            assert!(r.slots == original);
        }
        history.handle(&release(249, 199), &mut r)?;
        assert!(r.slots[0].bypassed(4));
        assert_eq!(r.slots[0].cells[1].as_ref().unwrap().values["gain"], 1.);
        history.handle(&key(Keycode::Z), &mut r)?;
        assert!(r.slots == original);
        history.handle(&key(Keycode::Y), &mut r)?;
        assert!(r.slots[0].bypassed(4));
        history.handle(&click(360, 165), &mut r)?;
        assert!(history.handle(&release(250, 165), &mut r).is_err());
        assert!(r.slots[0].cells[0].is_none());
        Ok(())
    }
    #[test]
    fn lane_gestures_preview_then_commit_or_cancel() -> Result<()> {
        let (m, p) = session();
        let mut r = panel(&m, &p).rack;
        let mut h = rack::History::default();
        for e in [click(400, 550), click(628, 373), release(628, 373)] {
            h.handle(&e, &mut r)?;
        }
        let before = r.slots[0].trim.clone();
        assert_eq!(before.len(), 1);
        assert_eq!(before[0].value, 2.);
        for e in [click(628, 373), motion(799, 421), key(Keycode::Escape)] {
            h.handle(&e, &mut r)?;
        }
        assert_eq!(before, r.slots[0].trim);
        for e in [click(628, 373), motion(799, 421), release(799, 421)] {
            h.handle(&e, &mut r)?;
        }
        assert_eq!(r.slots[0].trim.len(), 1);
        assert_ne!(r.slots[0].trim, before);
        let mut right = click(799, 421);
        if let Event::MouseButtonDown { mouse_btn, .. } = &mut right {
            *mouse_btn = MouseButton::Right;
        }
        h.handle(&right, &mut r)?;
        assert!(r.slots[0].trim.is_empty());
        h.handle(&key(Keycode::Z), &mut r)?;
        h.handle(&key(Keycode::Z), &mut r)?;
        assert_eq!(before, r.slots[0].trim);
        Ok(())
    }
    fn session() -> (Mix, Player) {
        let mix:Mix=serde_json::from_str(r#"{"version":1,"nodes":[{"id":"dry","source":{"track":{"project":1,"revision":0,"start":0}},"level":1,"output":"master","sends":[],"sidechain":null}]}"#).unwrap();
        let player = Player {
            monitor: Default::default(),
            cursor: Cursor::default(),
            graph: None,
            transition: None,
            fault: None,
            signals: vec![vec![[0.25, -0.25]; 48000], vec![[0.125, -0.125]; 48000]],
        };
        (mix, player)
    }
    #[test]
    fn timeline_gestures_commit_once_on_release() -> Result<()> {
        use arrange::{Edit, Response, Timeline};
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("mix.json");
        let mut mix = Mix::empty();
        mix.add_audio(&path, "Track", &vec![[0., 0.]; 7920], 0)?;
        let mut timeline = Timeline::load(&mix, &path)?;
        for (x, drop, args) in [
            (208, 221, vec!["trim", "1", "130", "7920"]),
            (999, 899, vec!["trim", "1", "0", "6920"]),
            (500, 524, vec!["move", "1", "240"]),
        ] {
            assert!(matches!(
                timeline.handle(&click(x, 234), 0, transport::Bar::default().scale(7920), 0),
                Response::Pass
            ));
            assert!(matches!(
                timeline.handle(
                    &motion(drop, 234),
                    0,
                    transport::Bar::default().scale(7920),
                    0
                ),
                Response::Redraw
            ));
            let Response::Apply(Edit::Command(0, actual)) = timeline.handle(
                &release(drop, 234),
                0,
                transport::Bar::default().scale(7920),
                0,
            ) else {
                panic!("missing drag")
            };
            assert_eq!(actual, args);
            assert!(matches!(
                timeline.handle(
                    &release(drop, 234),
                    0,
                    transport::Bar::default().scale(7920),
                    0
                ),
                Response::Pass
            ));
        }
        timeline.handle(
            &click(340, 234),
            0,
            transport::Bar::default().scale(7920),
            0,
        );
        timeline.handle(
            &key(Keycode::Escape),
            0,
            transport::Bar::default().scale(7920),
            0,
        );
        assert!(matches!(
            timeline.handle(
                &release(600, 234),
                0,
                transport::Bar::default().scale(7920),
                0
            ),
            Response::Pass
        ));
        Ok(())
    }
    #[test]
    fn four_views_share_transport_and_leave_master_and_routes_intact() {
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
        for (i, x) in [220, 340, 460, 510].into_iter().enumerate() {
            gui.handle(click(x, 40), &mut p.cursor);
            assert_eq!(gui.view, i);
            p.callback(&mut out);
            assert_eq!(out, [0.25, -0.25]);
        }
        assert_eq!(p.cursor.frame, 24005);
        gui.handle(click(924, 43), &mut p.cursor);
        assert!(!p.cursor.playing);
        assert_eq!(p.cursor.frame, 0);
        assert_eq!(serde_json::to_vec(&m).unwrap(), saved);
    }
    fn key(k: Keycode) -> Event {
        Event::KeyDown {
            timestamp: 0,
            window_id: 1,
            keycode: Some(k),
            scancode: None,
            keymod: sdl2::keyboard::Mod::NOMOD,
            repeat: false,
        }
    }
    #[test]
    fn one_drag_one_undo_and_redo() {
        let (m, p) = session();
        let mut gui = panel(&m, &p);
        gui.view = 1;
        let mut editor = Editor::default();
        editor.handle(&click(440, 230), &mut gui);
        assert_eq!(gui.levels, [0.25]);
        editor.handle(
            &Event::MouseMotion {
                timestamp: 0,
                window_id: 1,
                which: 0,
                mousestate: sdl2::mouse::MouseState::from_sdl_state(1),
                x: 340,
                y: 231,
                xrel: -100,
                yrel: 1,
            },
            &mut gui,
        );
        assert_eq!(gui.levels, [0.]);
        editor.handle(&key(Keycode::Z), &mut gui);
        assert_eq!(gui.levels, [1.]);
        editor.handle(&key(Keycode::Y), &mut gui);
        assert_eq!(gui.levels, [0.]);
        editor.handle(&click(740, 230), &mut gui);
        assert_eq!(gui.levels, [4.]);
        editor.handle(&key(Keycode::Z), &mut gui);
        editor.handle(&click(540, 230), &mut gui);
        editor.handle(&key(Keycode::Y), &mut gui);
        assert_eq!(gui.levels, [1.]);
    }

    #[test]
    #[ignore = "requires VOLUND and forged fixtures/late"]
    fn seeking_restores_echo_history_and_fader_is_smooth() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = temp.path();
        let plugin =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/late/build/SMIDJA Late.clap");
        let wav = dir.join("in.wav");
        crate::audio::encode(std::fs::File::create(&wav)?, &vec![[0.25, -0.25]; 1025])?;
        crate::project::Project::create(&dir.join("echo"), &plugin, &[&wav])?;
        let path = dir.join("mix.json");
        Mix::create(&path, &["echo"])?;
        let mix = Mix::read(&path)?;
        let plugs = &[plugin.to_str().unwrap()];
        let reference = mix.render(&path, plugs)?;
        let (mut graph, owners) = crate::mix::graph::Graph::prepare(&mix, &path, plugs)?;
        let mut samples = [[0.; 2]; 256];
        graph.set_level(0, 0., true);
        graph.run(0, &mut samples).map_err(Error::msg)?;
        assert_eq!(samples[0][0], 0.25 * 127. / 128.);
        assert_eq!(samples[127], [0.; 2]);
        graph.set_level(0, 1., false);
        for offset in [11937, 137, 0, 12000] {
            graph.seek(offset).map_err(Error::msg)?;
            graph.run(offset, &mut samples).map_err(Error::msg)?;
            assert_eq!(samples, reference.master[offset..offset + 256]);
        }
        graph.finish(owners);
        Ok(())
    }
    #[test]
    #[ignore = "requires forged compressor and late"]
    fn keyed_seek_keeps_an_ended_echo_and_invalidates_on_gain_change() -> Result<()> {
        use crate::mix::graph::Graph;
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let late = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/fixtures/late/build/SMIDJA Late.clap"
        );
        let comp = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/plugins/compressor/build/SMIDJA Compressor.clap"
        );
        let plugins = &[comp, late];
        for (name, plugin, n) in [("Key", late, 30175), ("Main", comp, 51561)] {
            let wav = root.join(format!("{name}.wav"));
            let signal: Vec<_> = (0..n)
                .map(|i| {
                    let v = (i % 256) as f32 / 256.;
                    [v, -v]
                })
                .collect();
            crate::audio::encode(std::fs::File::create(&wav)?, &signal)?;
            crate::project::Project::create(&root.join(name), Path::new(plugin), &[&wav])?;
        }
        let path = root.join("mix.json");
        Mix::create(&path, &["Main", "Key"])?;
        let mut m = Mix::read(&path)?;
        m.nodes[0].sidechain = Some("Key".into());
        if let Source::Track { ref mut start, .. } = m.nodes[0].source {
            *start = 22111;
        }
        let (mut graph, owners) = Graph::prepare(&m, &path, plugins)?;
        let mut block = [[0.; 2]; 512];
        for gain in [1., 0.] {
            m.nodes[1].level = gain;
            graph.set_level(1, gain, true);
            let reference = m.render(&path, plugins)?;
            for pos in [
                42513, 43111, 30001, 15461, 14732, 22113, 42175, 0, 12137, 12138,
            ] {
                graph.seek(pos).map_err(Error::msg)?;
                graph.run(pos, &mut block).map_err(Error::msg)?;
                assert!(
                    block == reference.master[pos..pos + 512],
                    "key {gain} at {pos}"
                );
            }
        }
        graph.finish(owners);
        Ok(())
    }

    #[test]
    #[ignore = "requires forged EQ and compressor"]
    fn control_events_reach_the_live_processors() -> Result<()> {
        use crate::mix::graph::Graph;
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        let path = dir.join("mix.json");
        let wav = dir.join("in.wav");
        crate::audio::encode(std::fs::File::create(&wav)?, &vec![[0.125, -0.125]; 48000])?;
        let eq = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/plugins/eq/build/SMIDJA EQ.clap"
        );
        let comp = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/plugins/compressor/build/SMIDJA Compressor.clap"
        );
        crate::project::Project::create(&dir.join("dry"), Path::new(eq), &[&wav])?;
        Mix::create(&path, &["dry"])?;
        let mut m = Mix::read(&path)?;
        for (plugin, i) in [(eq, 0), (comp, 5)] {
            m.nodes[0].insert = Some(crate::insert::Insert::from_path(Path::new(plugin))?);
            let (mut g, mut owners) = Graph::prepare(&m, &path, &[plugin])?;
            let mut samples = [[0.; 2]; 512];
            g.run(0, &mut samples).map_err(Error::msg)?;
            let before = samples[511][0];
            g.parameter(&mut owners, 0, 0, i, "-3 dB")?;
            g.parameter(&mut owners, 0, 0, i, "6 dB")?;
            for j in 1..32 {
                g.run(j * 512, &mut samples).map_err(Error::msg)?;
            }
            assert!(
                samples[511][0] > 1.8 * before,
                "{plugin} {}",
                samples[511][0]
            );
            // Seek before the device has consumed the last gesture.
            g.parameter(&mut owners, 0, 0, i, "-6 dB")?;
            let key = crate::insert::controls(&m.nodes[0].insert.as_ref().unwrap().product)?[i].key;
            m.nodes[0]
                .insert
                .as_mut()
                .unwrap()
                .values
                .insert(key.into(), -6.);
            let reference = m.render(&path, &[plugin])?;
            for pos in [0, 1001, 25894, 125, 2222] {
                g.seek(pos).map_err(Error::msg)?;
                g.run(pos, &mut samples).map_err(Error::msg)?;
                assert!(
                    samples == reference.master[pos..pos + samples.len()],
                    "{plugin} after seek to {pos}: {} vs {}",
                    samples[0][0],
                    reference.master[pos][0]
                );
            }
            g.finish(owners);
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires SDL_AUDIODRIVER=dummy and SDL_VIDEODRIVER=dummy"]
    fn virtual_audio_device_advances_and_window_accepts_events() {
        assert_eq!(std::env::var("SDL_AUDIODRIVER").as_deref(), Ok("dummy"));
        assert_eq!(std::env::var("SDL_VIDEODRIVER").as_deref(), Ok("dummy"));
        let (_, p) = session();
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
        drop(device.close_and_get_callback());
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let path = dir.join("mix.json");
        let wav = dir.join("in.wav");
        let plugin = Path::new(&std::env::var("VOLUND_ROOT").unwrap())
            .join("examples/plain-gain/build/Plain Gain.clap");
        crate::audio::encode(
            std::fs::File::create(&wav).unwrap(),
            &vec![[0.25, -0.25]; 384000],
        )
        .unwrap();
        crate::project::Project::create(&dir.join("dry"), &plugin, &[&wav]).unwrap();
        Mix::create(&path, &["dry"]).unwrap();
        let m = Mix::read(&path).unwrap();
        let plugins = &[
            plugin.to_str().unwrap(),
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/plugins/compressor/build/SMIDJA Compressor.clap"
            ),
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/plugins/eq/build/SMIDJA EQ.clap"
            ),
        ];
        let player = Player::new(&m, m.render(&path, plugins).unwrap());
        // A rejected chain must not remove a pending destination. A valid
        // swap must carry it across without pausing the device.
        {
            let mut live = Player::new(&m, m.render(&path, plugins).unwrap());
            let (graph, owners, seek) = engine::Engine::prepare(&m, &path, plugins).unwrap();
            let mut host = engine::Engine::default();
            host.active = owners;
            host.seek = Some(seek);
            live.graph = Some(graph);
            live.cursor.playing = true;
            let mut audio = live.open(&sdl).unwrap();
            audio.resume();
            let mut next = m.clone();
            next.nodes[0]
                .after
                .push(crate::insert::Insert::from_path(Path::new(plugins[1])).unwrap());
            let seek = host.seek.as_mut().unwrap();
            seek.request(300001, true);
            assert!(!seek.poll().unwrap());
            let old = audio.lock().cursor.frame;
            assert!(
                host.replace(&next, &path, &plugins[..1], &mut audio)
                    .is_err()
            );
            assert!(audio.lock().cursor.playing);
            host.replace(&next, &path, plugins, &mut audio).unwrap();
            assert_eq!(audio.status(), sdl2::audio::AudioStatus::Playing);
            assert!(audio.lock().cursor.frame >= old);
            let seek = host.seek.as_mut().unwrap();
            assert_eq!(seek.target(), Some((300001, true)));
            let limit = std::time::Instant::now() + Duration::from_secs(5);
            while !seek.poll().unwrap() {
                assert!(std::time::Instant::now() < limit);
                std::thread::sleep(Duration::from_millis(1));
            }
            {
                let mut p = audio.lock();
                seek.commit(&mut p, &mut host.active);
                assert_eq!(p.cursor.frame, 300001);
                assert!(p.cursor.playing && p.fault.is_none());
            }
            audio.pause();
            host.finish(&mut audio.close_and_get_callback());
        }
        let sender = sdl.event().unwrap().event_sender();
        let controller = std::thread::spawn(move || {
            for e in [
                click(802, 43),
                click(604, 150),
                click(340, 40),
                click(440, 230),
                key(Keycode::Escape),
                click(600, 40),
                key(Keycode::Z),
                key(Keycode::S),
                key(Keycode::Space),
                click(510, 40),
                click(380, 112),
                click(740, 205),
                key(Keycode::S),
                click(510, 115),
                click(900, 266),
                key(Keycode::Z),
                key(Keycode::Y),
                key(Keycode::S),
                click(575, 115),
                click(755, 200),
                click(370, 184),
                motion(250, 184),
                release(250, 184),
                key(Keycode::S),
                click(791, 110),
                key(Keycode::Z),
                key(Keycode::S),
                click(395, 550),
                click(628, 373),
                release(628, 373),
                click(503, 550),
                click(700, 341),
                release(700, 341),
                key(Keycode::S),
                click(460, 40),
                click(924, 43),
                Event::Quit { timestamp: 0 },
            ] {
                std::thread::sleep(Duration::from_millis(100));
                sender.push_event(e).unwrap();
            }
        });
        run(&m, player, Some((&path, plugins))).unwrap();
        controller.join().unwrap();
        let edited = Mix::read(&dir.join("mix-001.json")).unwrap();
        assert_eq!(edited.levels(), [0.25]);
        assert_eq!(
            edited.render(&path, plugins).unwrap().master[512],
            [0.0625, -0.0625]
        );
        for (file, product, key) in [
            ("mix-003.json", crate::host::COMP, "threshold"),
            ("mix-004.json", crate::host::EQ, "mid"),
        ] {
            let copy = Mix::read(&dir.join(file)).unwrap();
            let insert = copy.nodes[0].insert.as_ref().unwrap();
            assert_eq!(insert.product, product);
            assert_ne!(insert.values[key], if key == "mid" { 0. } else { -18. });
            copy.render(&path, plugins).unwrap();
        }
        for f in ["mix-005.json", "mix-006.json"] {
            let copy = Mix::read(&dir.join(f)).unwrap();
            assert_eq!(
                copy.nodes[0].insert.as_ref().unwrap().product,
                crate::host::COMP
            );
            assert_eq!(copy.nodes[0].after[0].product, crate::host::EQ);
        }
        let saved = Mix::read(&dir.join("mix-007.json")).unwrap();
        assert_eq!(saved.nodes[0].trim[0].value, 2.);
        assert_eq!(
            saved.nodes[0].insert.as_ref().unwrap().automation["threshold"].len(),
            1
        );
        saved.render(&path, plugins).unwrap();
        for file in ["mix.json", "mix-002.json"] {
            assert_eq!(Mix::read(&dir.join(file)).unwrap().levels(), [1.]);
        }

        // Exercise a graph with no plug-in owners through several swaps,
        // provisional seeks, a dummy microphone take, save and export.
        let path = dir.join("raw.json");
        let m = Mix::from_files(&path, &[wav.to_str().unwrap()]).unwrap();
        let player = Player::new(&m, m.render(&path, &[]).unwrap());
        let sender = sdl.event().unwrap().event_sender();
        let controller = std::thread::spawn(move || {
            for e in [
                key(Keycode::G),
                key(Keycode::K),
                key(Keycode::T),
                click(604, 230),
                release(604, 230),
                key(Keycode::L),
                key(Keycode::Space),
                key(Keycode::L),
                key(Keycode::C),
                key(Keycode::R),
                key(Keycode::R),
                key(Keycode::C),
                key(Keycode::X),
                key(Keycode::D),
                key(Keycode::Z),
                key(Keycode::Y),
                key(Keycode::RightBracket),
                key(Keycode::M),
                key(Keycode::M),
                key(Keycode::R),
                key(Keycode::R),
                key(Keycode::S),
                click(700, 34),
                key(Keycode::E),
                Event::Quit { timestamp: 0 },
                Event::Quit { timestamp: 0 },
            ] {
                std::thread::sleep(Duration::from_millis(120));
                sender.push_event(e).unwrap();
            }
        });
        run(&m, player, Some((&path, &[]))).unwrap();
        controller.join().unwrap();
        let copy = Mix::read(&dir.join("raw-001.json")).unwrap();
        assert_eq!(copy.nodes.len(), 2);
        assert_eq!(copy.grid.snap, 1);
        assert_eq!(copy.grid.beats, 3);
        assert_eq!(copy.nodes[0].clips(&path).unwrap().len(), 3);
        assert_eq!(copy.nodes[0].arrangement.pan, 0.1);
        assert!(!copy.nodes[0].arrangement.mute);
        let take = copy.nodes[1].clips(&path).unwrap()[0];
        assert_eq!(take.start, 192000);
        assert!(take.frames > 0);
        let reopened = copy.render(&path, &[]).unwrap().master;
        assert_eq!(reopened.len(), 576000);
        for name in ["raw-001.wav", "raw-002.wav"] {
            let wav = std::fs::read(dir.join(name)).unwrap();
            assert_eq!(crate::audio::decode(&wav).unwrap(), reopened);
        }
        // Draw, move, resize and export. The view must include uncommitted edits.
        let path = dir.join("roll.json");
        let mut m = Mix::empty();
        m.grid.snap = 2;
        m.midi_track("Keys").unwrap();
        m.publish_new(&path).unwrap();
        let player = Player::new(&m, m.render(&path, &[]).unwrap());
        let sender = sdl.event().unwrap().event_sender();
        let controller = std::thread::spawn(move || {
            for e in [
                click(258, 332),
                motion(357, 332),
                release(357, 332),
                click(280, 332),
                motion(329, 316),
                release(329, 316),
                click(403, 316),
                motion(455, 316),
                release(455, 316),
                key(Keycode::RightBracket),
                key(Keycode::V),
                key(Keycode::Z),
                key(Keycode::Y),
                key(Keycode::PageUp),
                key(Keycode::S),
                key(Keycode::I),
                key(Keycode::E),
                Event::Quit { timestamp: 0 },
                Event::Quit { timestamp: 0 },
            ] {
                std::thread::sleep(Duration::from_millis(95));
                sender.push_event(e).unwrap();
            }
        });
        run(&m, player, Some((&path, &[]))).unwrap();
        controller.join().unwrap();
        let copy = Mix::read(&dir.join("roll-001.json")).unwrap();
        assert_eq!(copy.grid.bpm, 130);
        let Source::Midi(part) = &copy.nodes[0].source else {
            panic!("missing MIDI")
        };
        assert_eq!(part.voice, crate::midi::Voice::Bass);
        assert_eq!(part.notes.len(), 1);
        let n = part.notes[0];
        assert_eq!((n.at, n.len, n.key, n.velocity), (1920, 2880, 61, 103));
        let mut reopened = Mix::empty();
        reopened.import_midi(&dir.join("roll-001.mid")).unwrap();
        let wav = crate::audio::decode(&std::fs::read(dir.join("roll-001.wav")).unwrap()).unwrap();
        assert_eq!(reopened.render(&path, &[]).unwrap().master, wav);
        // A checkpoint must restore the active graph as well as the saved copy.
        let mut recovered = m.clone();
        recovered
            .edit_midi("Keys", &["add", "480", "960", "65", "70"])
            .unwrap();
        recovery::Recovery::open(&path)
            .unwrap()
            .write(&recovered)
            .unwrap();
        let player = Player::new(&m, m.render(&path, &[]).unwrap());
        let sender = sdl.event().unwrap().event_sender();
        let controller = std::thread::spawn(move || {
            for e in [
                key(Keycode::Space),
                key(Keycode::S),
                key(Keycode::E),
                Event::Quit { timestamp: 0 },
                Event::Quit { timestamp: 0 },
            ] {
                std::thread::sleep(Duration::from_millis(100));
                sender.push_event(e).unwrap();
            }
        });
        run(&m, player, Some((&path, &[]))).unwrap();
        controller.join().unwrap();
        let restored = Mix::read(&dir.join("roll-002.json")).unwrap();
        let wav = crate::audio::decode(&std::fs::read(dir.join("roll-002.wav")).unwrap()).unwrap();
        assert_eq!(restored.render(&path, &[]).unwrap().master, wav);
        assert_eq!(recovered.render(&path, &[]).unwrap().master, wav);
        assert!(
            recovery::Recovery::open(&path)
                .unwrap()
                .load()
                .unwrap()
                .is_none()
        );
    }
}
