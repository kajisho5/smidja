//! The disk editor uses the same clip gestures and mutation rules as Timeline.
use super::*;
use crate::mix::multitrack::Mixer;
use anyhow::Context;
use arrange::{Edit, Response, Timeline};
use transport::Bar;

#[derive(Clone)]
struct View {
    timeline: Timeline,
    labels: Vec<(String, f32)>,
    peaks: Vec<Arc<(usize, Vec<f32>)>>,
    bar: Bar,
    len: usize,
    top: usize,
    notice: String,
    playing: bool,
}
impl View {
    fn load(m: &Mix, path: &Path, mixer: &mut Mixer, old: Option<&Self>) -> Result<Self> {
        let len = mixer.len;
        let mut peaks = Vec::new();
        for i in 0..m.nodes.len() {
            // Tracks are append-only. History changes clip positions, never source data.
            peaks.push(match old.and_then(|v| v.peaks.get(i)) {
                Some(p) => p.clone(),
                None => Arc::new(mixer.overview(i, transport::BINS)?),
            });
        }
        let mut v = Self {
            timeline: Timeline::load(m, path)?,
            peaks,
            labels: m.nodes.iter().map(|n| (n.id.clone(), n.level)).collect(),
            bar: Bar::default(),
            len,
            top: 0,
            notice: "Drop WAV or recording folder to add tracks".into(),
            playing: false,
        };
        v.bar.grid = m.grid;
        v.timeline.selected = Some((0, 0));
        Ok(v)
    }
    fn pixels(&self) -> Vec<u8> {
        let mut stage = Stage::new(Box::new(self.clone()), DARK, 1.);
        let mut pixels = vec![0; W * H];
        stage.paint(&mut pixels);
        pixels.into_iter().flat_map(u32::to_ne_bytes).collect()
    }
}
impl Piece for View {
    fn size(&self) -> (f32, f32) {
        (W as f32, H as f32)
    }
    fn draw(&self, to: &mut Sheet) {
        to.text("SMIDJA", at(24., 36.), TITLE, INK, Side::Left);
        to.text("DISK TIMELINE", at(24., 58.), UNIT, SOFT, Side::Left);
        to.text(&clock(self.len), at(208., 35.), TITLE, INK, Side::Left);
        to.text(
            &short(&self.notice, 60),
            at(208., 58.),
            UNIT,
            SOFT,
            Side::Left,
        );
        for (text, x) in [
            ("Save   S", 600.),
            ("Export   E", 696.),
            (if self.playing { "Pause" } else { "Play" }, 818.),
            ("Stop", 926.),
        ] {
            to.text(text, at(x, 40.), TITLE, INK, Side::Left);
        }
        to.line(at(0., 76.), at(W as f32, 76.), 1., HINT);
        to.text(
            &format!("{} tracks   /   48 kHz", self.labels.len()),
            at(24., 103.),
            UNIT,
            SOFT,
            Side::Left,
        );
        let scale = self.bar.scale(self.len);
        scale.ruler(to);
        for (i, (name, level)) in self.labels.iter().enumerate().skip(self.top).take(VISIBLE) {
            let y = (TOP + (i - self.top) * ROW) as f32;
            to.line(at(0., y), at(W as f32, y), 1., HINT);
            to.text(&short(name, 13), at(25., y + 30.), NAME, INK, Side::Left);
            to.text(
                &format!("Gain   {level:.2}"),
                at(25., y + 53.),
                UNIT,
                SOFT,
                Side::Left,
            );
            for c in &self.timeline.clips[i] {
                let l = scale.pixel(c.start).max(X as i32) as f32;
                let r = scale.pixel(c.end()).min(1000) as f32;
                if r > l + 3. {
                    let shade = if self.timeline.layout[i].mute {
                        0.24
                    } else {
                        0.78
                    };
                    to.line(
                        at(l + 1., y + 38.),
                        at(r - 1., y + 38.),
                        60.,
                        HINT.times(shade),
                    );
                    let (step, peaks) = self.peaks[i].as_ref();
                    for x in (l as usize + 1)..r as usize {
                        let source = |px: usize| {
                            (scale.start + (px - X) * scale.span / super::super::WIDTH)
                                .clamp(c.start, c.end())
                                - c.start
                                + c.offset
                        };
                        let a = source(x) / step;
                        let b = source(x + 1).div_ceil(*step);
                        if a >= b {
                            continue;
                        }
                        let h = peaks[a..b]
                            .iter()
                            .copied()
                            .fold(0., f32::max)
                            .min(1.)
                            .sqrt()
                            * 19.;
                        to.line(
                            at(x as f32, y + 45. - h),
                            at(x as f32, y + 45. + h.max(1.)),
                            1.,
                            INK.times(shade),
                        );
                    }
                    if r - l > 130. {
                        to.text(
                            &clock(c.frames),
                            at(l + 10., y + 22.),
                            UNIT,
                            SOFT,
                            Side::Left,
                        );
                    }
                }
            }
            self.timeline.draw(to, i + 1, y, scale);
        }
        to.line(at(0., 572.), at(W as f32, 572.), 1., HINT);
        to.text("Drag / trim     X Split     D Copy     Del Remove     F Fade     J Join     M Mute     [ ] Pan     Up / Down Gain     Z / Y Undo / redo",at(24.,599.),UNIT,SOFT,Side::Left);
        to.line(at(0., 618.), at(W as f32, 618.), 1., HINT);
        to.text("Space  Play / pause      Arrows  Seek      Wheel  Tracks      +/-  Zoom      , / .  Scroll      G  Snap",at(24.,655.),NAME,INK,Side::Left);
        to.text(
            if self.bar.grid.snap == 0 {
                "Snap off"
            } else {
                "Snap on"
            },
            at(994., 655.),
            NAME,
            SOFT,
            Side::Right,
        );
    }
}
pub fn snapshot(path: &Path, m: &Mix, out: &Path) -> Result<()> {
    let mut mixer = Mixer::open(path, m, true)?;
    png_file(out, View::load(m, path, &mut mixer, None)?.pixels(), W, H)
}
fn export(m: &Mix, path: &Path) -> Result<PathBuf> {
    let name = path.file_stem().unwrap().to_string_lossy();
    for i in 1..=9999 {
        let dest = path.with_file_name(format!("{name}-{i:03}.wav"));
        if !dest.try_exists()? {
            m.disk_export(path, &dest)?;
            return Ok(dest);
        }
    }
    bail!("no free export path")
}
pub fn run(path: &Path, base: Mix) -> Result<()> {
    let sdl = sdl2::init().map_err(Error::msg)?;
    let mut recovery = recovery::Recovery::open(path)?;
    let mut m = recovery.load()?.unwrap_or_else(|| base.clone());
    let mut saved = base.document()?;
    let mut dirty = m.document()? != saved;
    let mut mixer = Mixer::open(path, &m, true)?;
    let mut v = View::load(&m, path, &mut mixer, None)?;
    if dirty {
        v.notice = "Recovered / S save copy".into()
    }
    let mut player = Stream::new(Source::Tracks(mixer), &sdl, 0, v.len)?;
    let window = sdl
        .video()
        .map_err(Error::msg)?
        .window(
            &format!("SMIDJA   /   {}", path.display()),
            W as u32,
            H as u32,
        )
        .position_centered()
        .build()?;
    let mut canvas = window.into_canvas().software().build()?;
    let creator = canvas.texture_creator();
    let mut texture =
        creator.create_texture_streaming(PixelFormatEnum::ABGR8888, W as u32, H as u32)?;
    let mut events = sdl.event_pump().map_err(Error::msg)?;
    let mut undo: Vec<Mix> = vec![];
    let mut redo: Vec<Mix> = vec![];
    let mut repaint = true;
    let mut warned = false;
    let mut previous = 0;
    loop {
        player.pump()?;
        let pos = player.pos();
        if v.playing != player.playing || v.bar.follow(previous, pos, v.len) {
            repaint = true
        }
        v.playing = player.playing;
        previous = pos;
        if repaint {
            texture.update(None, &v.pixels(), W * 4)?;
            repaint = false;
        }
        canvas.copy(&texture, None, None).map_err(Error::msg)?;
        let x = v.bar.scale(v.len).pixel(pos);
        if (X as i32..=1000).contains(&x) {
            canvas.set_draw_color(Color::RGB(255, 100, 65));
            canvas
                .fill_rect(Rect::new(x, 109, 2, 463))
                .map_err(Error::msg)?;
        }
        canvas.present();
        for e in events.poll_iter() {
            if capture::quit(&e) {
                if !dirty || warned {
                    recovery.clear()?;
                    return Ok(());
                }
                warned = true;
                v.notice = "S save / Esc discard".into();
                repaint = true;
                continue;
            }
            if matches!(e, Event::KeyDown { .. } | Event::MouseButtonDown { .. }) {
                warned = false
            }
            let pos = player.pos();
            let scale = v.bar.scale(v.len);
            if matches!(e, Event::MouseMotion { .. }) {
                if matches!(
                    v.timeline.handle(&e, v.top + 1, scale, pos),
                    Response::Redraw
                ) {
                    repaint = true;
                }
                continue;
            }
            let action = (|| -> Result<()> {
                let mut candidate = m.clone();
                let mut selected = v.timeline.selected;
                let mut history = 0;
                let key = match &e {
                    Event::KeyDown {
                        keycode,
                        repeat: false,
                        ..
                    } => *keycode,
                    Event::MouseButtonDown {
                        mouse_btn: MouseButton::Left,
                        x,
                        y: 0..=76,
                        ..
                    } => match x {
                        578..=673 => Some(Keycode::S),
                        674..=799 => Some(Keycode::E),
                        800..=903 => Some(Keycode::Space),
                        904..=1012 => Some(Keycode::Home),
                        _ => None,
                    },
                    _ => None,
                };
                match key {
                    Some(Keycode::S) => {
                        let dest = console::save(&base, path, &m)?;
                        saved = m.document()?;
                        dirty = false;
                        recovery.clear()?;
                        v.notice = format!("Saved {}", dest.file_name().unwrap().to_string_lossy());
                        return Ok(());
                    }
                    Some(Keycode::E) => {
                        if player.playing {
                            player.toggle()?;
                        }
                        let dest = export(&m, path)?;
                        v.notice = format!("WAV {}", dest.file_name().unwrap().to_string_lossy());
                        return Ok(());
                    }
                    Some(Keycode::Space) => return player.toggle(),
                    Some(Keycode::Home) => {
                        player.playing = false;
                        return player.seek(0);
                    }
                    Some(Keycode::Left) => return player.seek(pos.saturating_sub(SECOND)),
                    Some(Keycode::Right) => return player.seek(pos + SECOND),
                    Some(k @ (Keycode::Equals | Keycode::Plus | Keycode::Minus)) => {
                        v.bar
                            .zoom(if k == Keycode::Minus { -1 } else { 1 }, pos, v.len);
                        return Ok(());
                    }
                    Some(k @ (Keycode::Comma | Keycode::Period)) => {
                        v.bar.scroll(k == Keycode::Period);
                        return Ok(());
                    }
                    Some(Keycode::G) => candidate.grid.snap = if m.grid.snap == 0 { 2 } else { 0 },
                    Some(k @ (Keycode::Up | Keycode::Down)) => {
                        let i = selected.context("select a track")?.0;
                        let gain = &mut candidate.nodes[i].level;
                        *gain = (*gain + if k == Keycode::Up { 0.05 } else { -0.05 }).clamp(0., 4.);
                    }
                    _ => match &e {
                        Event::DropFile { filename, .. } => {
                            if player.playing {
                                player.toggle()?;
                            }
                            candidate.add_disk(path, Path::new(filename))?;
                            selected = Some((candidate.nodes.len() - 1, 0));
                        }
                        Event::MouseWheel { y, .. } => {
                            v.top = v
                                .top
                                .saturating_add_signed(-(*y as isize))
                                .min(m.nodes.len().saturating_sub(VISIBLE));
                            return Ok(());
                        }
                        _ => match v.timeline.handle(&e, v.top + 1, scale, pos) {
                            Response::Apply(Edit::Command(i, args)) => candidate.nodes[i]
                                .edit(path, &args.iter().map(String::as_str).collect::<Vec<_>>())?,
                            Response::Apply(Edit::Undo) => {
                                candidate = undo.last().context("nothing to undo")?.clone();
                                history = -1;
                            }
                            Response::Apply(Edit::Redo) => {
                                candidate = redo.last().context("nothing to redo")?.clone();
                                history = 1;
                            }
                            Response::Pass => {
                                if let Event::MouseButtonDown {
                                    mouse_btn: MouseButton::Left,
                                    x: x @ 208..=1000,
                                    y: 79..=571,
                                    ..
                                } = e
                                {
                                    player.seek(scale.time(x as usize))?;
                                }
                                return Ok(());
                            }
                            _ => return Ok(()),
                        },
                    },
                }
                let mut mixer = Mixer::open(path, &candidate, false)?;
                let mut next = View::load(&candidate, path, &mut mixer, Some(&v))?;
                next.timeline.selected = selected
                    .filter(|(i, _)| *i < candidate.nodes.len())
                    .map(|(i, j)| (i, j.min(next.timeline.clips[i].len().saturating_sub(1))));
                next.top = v.top.min(candidate.nodes.len().saturating_sub(VISIBLE));
                if candidate.nodes.len() > m.nodes.len() {
                    next.top = candidate.nodes.len().saturating_sub(VISIBLE);
                }
                next.bar = v.bar;
                next.bar.grid = candidate.grid;
                let data = candidate.document()?;
                recovery.write(&candidate)?;
                let reader = ReadAhead::new(Source::Tracks(mixer))?;
                player.reader = reader;
                player.end = next.len;
                player.seek(pos)?;
                match history {
                    -1 => {
                        undo.pop();
                        redo.push(m.clone());
                    }
                    1 => {
                        redo.pop();
                        undo.push(m.clone());
                    }
                    _ => {
                        redo.clear();
                        undo.push(m.clone());
                        if undo.len() > 64 {
                            undo.remove(0);
                        }
                    }
                }
                m = candidate;
                dirty = data != saved;
                v = next;
                v.notice = if dirty { "Edited / S save" } else { "Saved" }.into();
                Ok(())
            })();
            if let Err(err) = action {
                eprintln!("{err:#}");
                v.notice = err.to_string();
            }
            repaint = true;
        }
        thread::sleep(Duration::from_millis(8));
    }
}
