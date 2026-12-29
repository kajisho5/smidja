//! The disk editor uses the same clip gestures and mutation rules as Timeline.
use super::*;
use crate::mix::multitrack::Mixer;
use anyhow::Context;
use arrange::{Edit, Response, Timeline};
use transport::Bar;

#[derive(Clone)]
struct View {
    timeline: Timeline,
    cues: Vec<crate::mix::cues::Cue>,
    panel: Panel,
    labels: Vec<(String, f32)>,
    peaks: Vec<Arc<(usize, Vec<f32>)>>,
    bar: Bar,
    len: usize,
    top: usize,
    notice: String,
    playing: bool,
    marks: Cycle,
    click: bool,
    count: bool,
    recording: bool,
    mic_level: microphone::Level,
    screen: bool,
}
impl View {
    fn load(
        m: &Mix,
        path: &Path,
        mixer: &Mixer,
        old: Option<&Self>,
        plugins: &[&str],
    ) -> Result<Self> {
        let len = mixer.len;
        let mut peaks: Vec<Arc<(usize, Vec<f32>)>> = Vec::new();
        for (i, node) in m.nodes.iter().enumerate() {
            // Tracks are append-only. History changes clip positions, never source data.
            let existing=old.and_then(|v|v.peaks.get(i)).or_else(||{
                if let crate::mix::Source::Audio{sha256,..}=&node.source{
                    m.nodes[..i].iter().position(|n|matches!(&n.source,crate::mix::Source::Audio{sha256:k,..} if k==sha256)).map(|j|&peaks[j])
                }else{None}
            });
            peaks.push(match existing {
                Some(p) => p.clone(),
                None => Arc::new(crate::mix::multitrack::overview(
                    path,
                    node,
                    transport::BINS,
                )?),
            });
        }
        let mut rack = if let Some(prev) = old.filter(|v| {
            v.panel.rack.slots.len() == m.nodes.len()
                && v.panel
                    .rack
                    .slots
                    .iter()
                    .zip(&m.nodes)
                    .all(|(c, n)| *c == n.chain())
        }) {
            prev.panel.rack.clone()
        } else {
            let mut rack = rack::Rack::new(m);
            rack.discover(plugins)?;
            rack
        };
        rack.span = len;
        let mut roll = piano::Roll::load(m);
        if let Some(prev) = old {
            let mut current = prev.panel.roll.clone();
            let focus = if m.nodes.len() > prev.labels.len() {
                Some(m.nodes.len() - 1)
            } else if current.current().is_some_and(|(i, _)| *i >= m.nodes.len()) {
                m.nodes
                    .iter()
                    .position(|n| matches!(n.source, crate::mix::Source::Midi(_)))
            } else {
                None
            };
            current.refresh(roll, focus);
            roll = current;
        }
        let mut v = Self {
            panel: Panel {
                rows: Arc::new(rows(m, &vec![vec![]; m.nodes.len() + 1])),
                view: old.map_or(0, |v| v.panel.view),
                rack,
                roll,
                len,
                live: true,
                ..Default::default()
            },
            cues: m.cues.clone(),
            timeline: Timeline::load(m, path)?,
            peaks,
            labels: m.nodes.iter().map(|n| (n.id.clone(), n.level)).collect(),
            bar: Bar::default(),
            len,
            top: 0,
            notice: "Drop WAV, MIDI, MusicXML or takes".into(),
            playing: false,
            marks: old.map_or(
                Cycle {
                    first: 0,
                    last: len,
                },
                |v| {
                    let last = if v.marks.last == v.len && !v.bar.looping {
                        len
                    } else {
                        v.marks.last.min(len)
                    };
                    Cycle {
                        first: v.marks.first.min(last - 1),
                        last,
                    }
                },
            ),
            click: old.is_some_and(|v| v.click),
            count: old.is_some_and(|v| v.count),
            recording: false,
            mic_level: Default::default(),
            screen: false,
        };
        v.bar.grid = m.grid;
        v.timeline.selected = Some((0, 0));
        Ok(v)
    }
    fn pixels(&self) -> Vec<u8> {
        let mut page = self.clone();
        page.panel.bar = self.bar;
        let mut stage = Stage::new(Box::new(page), DARK, 1.);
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
        to.text(
            if self.screen {
                "VIDEO • F9"
            } else {
                "Screen F9"
            },
            at(24., 58.),
            UNIT,
            if self.screen { ALARM } else { SOFT },
            Side::Left,
        );
        for (i, label, x) in [
            (0, "Tracks  T", 145.),
            (4, "Piano  P", 245.),
            (3, "FX  F4", 339.),
        ] {
            let active = self.panel.view == i;
            to.text(
                label,
                at(x, 35.),
                NAME,
                if active { INK } else { SOFT },
                Side::Left,
            );
            if active {
                to.line(at(x, 42.), at(x + 54., 42.), 2., INK);
            }
        }
        to.text(&clock(self.len), at(445., 35.), NAME, INK, Side::Left);
        for (label, x, active) in [
            ("Click  K", 428., self.click),
            ("Count  C", 507., self.count),
        ] {
            to.text(
                label,
                at(x, 64.),
                UNIT,
                if active { INK } else { SOFT },
                Side::Left,
            );
            if active {
                to.line(at(x, 69.), at(x + 48., 69.), 2., INK);
            }
        }
        to.text(
            &short(&self.notice, 38),
            at(145., 63.),
            UNIT,
            SOFT,
            Side::Left,
        );
        to.text(
            if self.recording { "REC  R" } else { "Mic  R" },
            at(600., 64.),
            UNIT,
            if self.recording { ALARM } else { SOFT },
            Side::Left,
        );
        to.text(
            if self.bar.looping {
                "Loop on  L"
            } else {
                "Loop  L"
            },
            at(696., 64.),
            UNIT,
            if self.bar.looping { INK } else { SOFT },
            Side::Left,
        );
        to.text("In   F5", at(818., 64.), UNIT, SOFT, Side::Left);
        to.text("Out   F6", at(926., 64.), UNIT, SOFT, Side::Left);
        for (text, x) in [
            ("Save   S", 600.),
            ("Export   E", 696.),
            (if self.playing { "Pause" } else { "Play" }, 818.),
            ("Stop", 926.),
        ] {
            if !self.recording || x >= 800. {
                to.text(text, at(x, 40.), TITLE, INK, Side::Left);
            }
        }
        if self.recording {
            self.mic_level.draw(to);
        }
        to.line(at(0., 76.), at(W as f32, 76.), 1., HINT);
        if self.panel.view == 3 {
            self.panel.rack.draw(to, &self.panel);
            return;
        }
        if self.panel.view == 4 {
            self.panel.roll.draw(to, &self.panel);
            to.line(at(0., 618.), at(W as f32, 618.), 1., HINT);
            to.text("Space  Play / pause     +/-  Zoom     , / .  Scroll     G  Snap     Alt + Up / Down  Tempo",at(24.,655.),NAME,INK,Side::Left);
            to.text(
                &format!("{} BPM", self.bar.grid.bpm),
                at(994., 655.),
                NAME,
                SOFT,
                Side::Right,
            );
            return;
        }
        to.text(
            &format!("{} tracks   /   48 kHz", self.labels.len()),
            at(24., 103.),
            UNIT,
            SOFT,
            Side::Left,
        );
        let scale = self.bar.scale(self.len);
        scale.ruler(to);
        let l = scale.pixel(self.marks.first).max(X as i32);
        let r = scale.pixel(self.marks.last).min(1000);
        if r > l {
            to.line(
                at(l as f32, 112.),
                at(r as f32, 112.),
                3.,
                if self.bar.looping { ALARM } else { SOFT },
            );
        }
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
            if let Some(part) = self.panel.roll.part(i) {
                for n in &part.notes {
                    let x = scale.pixel(self.bar.grid.frame(n.at)).max(X as i32);
                    let right = scale.pixel(self.bar.grid.frame(n.end())).min(1000);
                    if x < 1000 && right >= x {
                        let yy = y + 55. - (n.key as f32 - 40.).clamp(0., 40.);
                        to.line(at(x as f32, yy), at(right.max(x + 1) as f32, yy), 3., INK);
                    }
                }
                to.text("MIDI", at(144., y + 53.), UNIT, SOFT, Side::Left);
            }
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
        let mut right = [0; 2];
        for c in &self.cues {
            let x = scale.pixel(c.at);
            if let Some(end) = c.end {
                let a = x.max(X as i32);
                let b = scale.pixel(end).min(1000);
                if a < b {
                    to.line(at(a as f32, 117.), at(b as f32, 117.), 3., INK);
                }
            }
            if (X as i32..=1000).contains(&x) {
                let lane = usize::from(c.end.is_some());
                let color = if lane == 1 { INK } else { SOFT };
                let y = if lane == 1 { 610. } else { 590. };
                let label = format!(
                    "{}{}  {}",
                    if lane == 1 { "R" } else { "M" },
                    c.id,
                    short(&c.name, 14)
                );
                let width = label.chars().count() as i32 * 9 + 10;
                if x >= right[lane] && x + width <= 1018 {
                    to.text(&label, at(x as f32 + 4., y), UNIT, color, Side::Left);
                    right[lane] = x + width;
                }
                to.line(at(x as f32, y - 11.), at(x as f32, y), 2., color);
                let x = x as f32;
                to.line(at(x, 109.), at(x, 572.), 1., SOFT.times(0.7));
                to.line(at(x, 109.), at((x + 6.).min(1000.), 109.), 4., INK);
            }
        }
        to.line(at(0., 572.), at(W as f32, 572.), 1., HINT);
        if !self.cues.is_empty() {
            to.text("Markers", at(24., 590.), UNIT, SOFT, Side::Left);
            to.text("Regions", at(24., 610.), UNIT, INK, Side::Left);
        } else {
            to.text("Drag / trim     X Split     D Copy     Del Remove     F Fade     J Join     M Mute     [ ] Pan     Up / Down Gain     Z / Y Undo / redo",at(24.,599.),UNIT,SOFT,Side::Left);
        }
        to.line(at(0., 618.), at(W as f32, 618.), 1., HINT);
        to.text(
            "Space Play   +/- Zoom   F7 Marker   F8 Region   PgUp/Dn Jump   F10 Regions   F11 Bus   F12 Stems",
            at(24., 655.),
            NAME,
            INK,
            Side::Left,
        );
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
pub fn snapshot(path: &Path, m: &Mix, out: &Path, view: &str, plugins: &[&str]) -> Result<()> {
    let mixer = Mixer::open(path, m, true, plugins)?;
    let mut v = View::load(m, path, &mixer, None, plugins)?;
    let (page, target) = view
        .split_once(':')
        .map_or((view, None), |(a, b)| (a, Some(b)));
    v.panel.view = match page {
        "Timeline" => 0,
        "Piano" => {
            if let Some(id) = target {
                v.panel.roll.focus(m, id)?;
            }
            4
        }
        "FX" => {
            if let Some(id) = target {
                v.panel.rack.select(&v.panel.rows, id)?;
            }
            3
        }
        _ => bail!("expected Timeline, Piano or FX"),
    };
    png_file(out, v.pixels(), W, H)
}
fn export(m: &Mix, path: &Path, plugins: &[&str]) -> Result<PathBuf> {
    let name = path.file_stem().unwrap().to_string_lossy();
    for i in 1..=9999 {
        let dest = path.with_file_name(format!("{name}-{i:03}.wav"));
        if !dest.try_exists()? {
            m.disk_export(path, &dest, plugins)?;
            return Ok(dest);
        }
    }
    bail!("no free export path")
}
use crate::midi::{Part, input::Input};
struct Take {
    input: Input,
    row: usize,
    start: usize,
    last: usize,
    interrupted: bool,
    // The transport is monotone. The event clock is local to each pass.
    passes: Vec<Part>,
    lap: usize,
    capacity: usize,
    end_tick: usize,
}
impl Take {
    fn begin(v: &View, player: &mut Stream) -> Result<Self> {
        let (row, part) = v.panel.roll.current().context("Press N for MIDI")?;
        let start = player.cycle.map_or_else(|| player.pos(), |c| c.first);
        let max = crate::mix::multitrack::LIMIT;
        ensure!(start < max, "Recording limit reached");
        let g = v.bar.grid;
        let tick = g.tick(max);
        let max_tick = tick - usize::from(g.frame(tick) > max);
        let last = player
            .cycle
            .map_or(max_tick, |c| g.tick(c.last).min(max_tick));
        let capacity = 64 - v.labels.len();
        ensure!(
            player.cycle.is_none() || capacity > 0,
            "Loop recording needs a free track"
        );
        ensure!(last > g.tick(start), "Recording range too short");
        let mut blank = Part::empty(g);
        blank.voice = part.voice;
        blank.length = part.length;
        let input = Input::open(blank)?;
        player.activate();
        player.keyboard = Some(Box::default());
        player.end = max;
        player.seek(start)?;
        player.cue.arm(start);
        player.playing = true;
        Ok(Self {
            row: *row,
            input,
            start,
            last,
            interrupted: false,
            passes: vec![],
            lap: 0,
            capacity,
            end_tick: g.tick(start),
        })
    }
    fn poll(&mut self, v: &View, player: &mut Stream) -> bool {
        if self.interrupted {
            return true;
        }
        let g = v.bar.grid;
        let elapsed = player.elapsed();
        let pos = if let Some(c) = player.cycle {
            let lap = (elapsed - self.start) / c.length();
            while self.lap < lap && self.passes.len() < self.capacity {
                match self.input.take.wrap(g.tick(c.first), self.last, g) {
                    Ok(part) if !part.notes.is_empty() => self.passes.push(part),
                    Ok(_) => {}
                    Err(e) => {
                        eprintln!("MIDI loop: {e}");
                        self.interrupted = true;
                        return true;
                    }
                }
                self.lap += 1;
            }
            if self.passes.len() == self.capacity {
                return true;
            }
            c.map(elapsed)
        } else {
            elapsed
        };
        self.end_tick = g.tick(pos).min(self.last);
        let t =
            (player.running && player.lead_left() == 0).then(|| self.end_tick.min(self.last - 1));
        let voice = v.panel.roll.current().unwrap().1.voice;
        if let Err(e) = self.input.drain(t, |ch, msg| {
            player.keyboard.as_mut().unwrap().message(voice, ch, msg)
        }) {
            eprintln!("MIDI input stopped: {e}");
            self.interrupted = true;
        }
        self.interrupted
            || pos >= player.end
            || elapsed - self.start >= crate::mix::multitrack::LIMIT
    }
    fn finish(mut self, v: &View, player: &mut Stream, candidate: &mut Mix) -> Result<usize> {
        let g = v.bar.grid;
        player.playing = false;
        player.end = v.len;
        player.keyboard = None;
        player.seek(self.start)?;
        if player.cycle.is_none() {
            ensure!(self.input.take.count() > 0, "No notes recorded");
            let layer = self.input.take.finish(self.end_tick, g)?;
            candidate.nodes[self.row].source =
                crate::mix::Source::Midi(v.panel.roll.current().unwrap().1.overdub(layer, g)?);
            return Ok(self.row);
        }
        let active = self.passes.len().saturating_sub(1);
        if self.input.take.count() > 0 && self.passes.len() < self.capacity {
            self.passes.push(self.input.take.finish(self.end_tick, g)?);
        }
        ensure!(!self.passes.is_empty(), "No notes recorded");
        let selected = candidate.nodes.len() + active;
        for (i, part) in self.passes.into_iter().enumerate() {
            // Keep the original track untouched, including sends and inserts.
            // Each alternate gets an independent copy of its signal path.
            let mut row = candidate.nodes[self.row].clone();
            candidate.midi_track("Loop")?;
            let dst = candidate.nodes.last_mut().unwrap();
            row.id = dst.id.clone();
            row.source = crate::mix::Source::Midi(part);
            row.arrangement.mute = i != active;
            *dst = row;
        }
        Ok(selected)
    }
}
pub fn run(path: &Path, base: Mix, plugins: &[&str]) -> Result<()> {
    let sdl = sdl2::init().map_err(Error::msg)?;
    let mut recovery = recovery::Recovery::open(path)?;
    let mut m = recovery.load()?.unwrap_or_else(|| base.clone());
    let mut saved = base.document()?;
    let mut dirty = m.document()? != saved;
    let mixer = Mixer::open(path, &m, true, plugins)?;
    let mut v = View::load(&m, path, &mixer, None, plugins)?;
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
    let mut fx = rack::History::default();
    let mut repaint = true;
    let mut warned = false;
    let mut previous = 0;
    let mut take: Option<Take> = None;
    let mut mic: Option<microphone::Mic> = None;
    let mut swapped = 0;
    player.cue.grid = m.grid;
    loop {
        let auto_stop = take.as_mut().is_some_and(|t| t.poll(&v, &mut player));
        player.pump()?;
        let auto_stop = auto_stop || mic.as_mut().is_some_and(|m| m.poll(&player));
        if let Some(rec) = &mic
            && v.mic_level != rec.level
        {
            v.mic_level = rec.level;
            repaint = true;
        }
        if take.is_some() || mic.is_some() {
            let lead = player.lead_left();
            let msg = if lead > 0 {
                format!("Count in   {:.1} s", lead as f32 / RATE as f32)
            } else if let Some(t) = &take {
                format!(
                    "MIDI REC  {}   Take {}  B stop",
                    t.input.take.count(),
                    t.lap + 1
                )
            } else {
                mic.as_ref().unwrap().status()
            };
            if msg != v.notice
                && (lead > 0
                    || take.is_some()
                    || v.notice.starts_with("Count")
                    || player.pos() / 4800 != previous / 4800)
            {
                v.notice = msg;
                repaint = true;
            }
        }
        if let Some(e) = player.swap_error.take() {
            v.notice = format!("Old FX active / {e}");
            repaint = true;
        }
        if swapped != player.swaps {
            swapped = player.swaps;
            v.notice = format!(
                "Live change {} / Refills {} / S save",
                swapped, player.refills
            );
            repaint = true;
        }
        if player.screen.stopped() {
            v.notice = player.screen.finish().unwrap_or_else(|e| e.to_string());
            repaint = true;
        }
        v.screen = player.screen.active();
        let pos = player.pos();
        if v.playing != player.playing || v.bar.follow(previous, pos, v.len) {
            repaint = true
        }
        v.playing = player.playing;
        previous = pos;
        if repaint {
            let pixels = Arc::new(v.pixels());
            texture.update(None, &pixels, W * 4)?;
            player
                .screen
                .view(pixels, v.bar.scale(v.len), v.panel.view == 3);
            repaint = false;
        }
        canvas.copy(&texture, None, None).map_err(Error::msg)?;
        let x = v.bar.scale(v.len).pixel(pos);
        if v.panel.view != 3 && (X as i32..=1000).contains(&x) {
            canvas.set_draw_color(Color::RGB(255, 100, 65));
            canvas
                .fill_rect(Rect::new(x, 109, 2, 463))
                .map_err(Error::msg)?;
        }
        canvas.present();
        // Keep edits frozen until the complete take is validated and committed.
        for e in auto_stop
            .then_some(Event::Quit { timestamp: 0 })
            .into_iter()
            .chain(events.poll_iter())
        {
            if take.is_some() || mic.is_some() {
                if !(capture::quit(&e)
                    || (take.is_some() && keyboard::toggle(&e))
                    || (mic.is_some()
                        && matches!(
                            e,
                            Event::KeyDown {
                                keycode: Some(Keycode::R),
                                repeat: false,
                                ..
                            } | Event::MouseButtonDown {
                                x: 578..=673,
                                y: 51..=76,
                                ..
                            }
                        ))
                    || matches!(
                        e,
                        Event::KeyDown {
                            keycode: Some(Keycode::Space),
                            repeat: false,
                            ..
                        } | Event::MouseButtonDown {
                            y: 0..=76,
                            x: 800..=1012,
                            ..
                        }
                    ))
                {
                    continue;
                }
            } else if capture::quit(&e) && player.screen.active() {
                player.tap();
                v.notice = player.screen.finish().unwrap_or_else(|e| e.to_string());
                repaint = true;
                continue;
            } else if capture::quit(&e) {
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
            if v.panel.view == 3 && fx.idle_motion(&e, &v.panel.rack) {
                continue;
            }
            if v.panel.view == 0 && matches!(e, Event::MouseMotion { .. }) {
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
                        x: x @ 413..=1012,
                        y: 51..=76,
                        ..
                    } => Some(match x {
                        413..=493 => Keycode::K,
                        494..=577 => Keycode::C,
                        578..=673 => Keycode::R,
                        674..=799 => Keycode::L,
                        800..=903 => Keycode::F5,
                        _ => Keycode::F6,
                    }),
                    Event::MouseButtonDown {
                        mouse_btn: MouseButton::Left,
                        x,
                        y: 0..=76,
                        ..
                    } => match x {
                        12..=130 => Some(Keycode::F9),
                        133..=231 => Some(Keycode::T),
                        232..=327 => Some(Keycode::P),
                        328..=407 => Some(Keycode::F4),
                        578..=673 => Some(Keycode::S),
                        674..=799 => Some(Keycode::E),
                        800..=903 => Some(Keycode::Space),
                        904..=1012 => Some(Keycode::Home),
                        _ => None,
                    },
                    _ => None,
                };
                let alt = matches!(e,Event::KeyDown{keymod,..} if keymod.intersects(sdl2::keyboard::Mod::LALTMOD|sdl2::keyboard::Mod::RALTMOD));
                let mut focus = v.panel.view;
                let mut proposal = None;
                let mut recorded = false;
                let mut interrupted = false;
                let mut mic_result = None;
                let mut cue_notice = None;
                let shift = matches!(e,Event::KeyDown{keymod,..} if keymod.intersects(sdl2::keyboard::Mod::LSHIFTMOD|sdl2::keyboard::Mod::RSHIFTMOD));
                match key {
                    _ if mic.is_some() => {
                        v.recording = false;
                        let (i, lost, meter) =
                            mic.take()
                                .unwrap()
                                .finish(&mut player, v.len, &mut candidate)?;
                        selected = Some((i, 0));
                        focus = 0;
                        interrupted = lost;
                        mic_result = Some(if meter.full_scale > 0 {
                            format!("CLIP / {} frames / S save", meter.full_scale)
                        } else if meter.peak < 0.0001 {
                            "Quiet take / Check microphone".to_owned()
                        } else {
                            format!("Mic peak {:.1} dBFS / S save", 20. * meter.peak.log10())
                        });
                        recorded = true;
                    }
                    Some(Keycode::K) => {
                        v.click = !v.click;
                        player.cue.click = v.click;
                        if !player.playing {
                            player.seek(pos)?;
                        }
                        v.notice = if v.click {
                            "Click on / headphones"
                        } else {
                            "Click off"
                        }
                        .into();
                        return Ok(());
                    }
                    Some(Keycode::C) => {
                        v.count = !v.count;
                        player.cue.count = v.count;
                        v.notice = if v.count {
                            "Count in / 1 bar"
                        } else {
                            "Count in off"
                        }
                        .into();
                        return Ok(());
                    }
                    Some(Keycode::F9) => {
                        player.tap();
                        v.notice = if player.screen.active() {
                            player.screen.finish()?
                        } else {
                            player.screen.begin(path)?;
                            "Recording playback / F9 finish".into()
                        };
                        return Ok(());
                    }
                    Some(Keycode::R) if take.is_none() => {
                        mic = Some(microphone::Mic::begin(
                            &sdl,
                            path,
                            m.nodes.len(),
                            &mut player,
                        )?);
                        v.recording = true;
                        v.notice = "Preparing microphone".into();
                        return Ok(());
                    }
                    Some(k @ (Keycode::L | Keycode::F5 | Keycode::F6)) if take.is_none() => {
                        let mut marks = v.marks;
                        let edge = v.bar.grid.quantize(pos).min(v.len);
                        match k {
                            Keycode::F5 => {
                                marks.first = edge;
                                if marks.first >= marks.last {
                                    marks.last = v.len;
                                }
                            }
                            Keycode::F6 => {
                                marks.last = edge;
                                if marks.last <= marks.first {
                                    marks.first = 0;
                                }
                            }
                            _ => {}
                        }
                        ensure!(
                            (k == Keycode::L && v.bar.looping) || marks.last >= marks.first + 480,
                            "Loop needs at least 10 ms"
                        );
                        v.marks = marks;
                        if k == Keycode::L {
                            v.bar.looping = !v.bar.looping;
                        }
                        if v.bar.looping || player.cycle.is_some() {
                            player.queue.pause();
                            player.tap();
                            player.cycle = v.bar.looping.then_some(marks);
                            player.seek(if v.bar.looping { marks.first } else { pos })?;
                        }
                        v.notice = format!(
                            "{}  -  {}    Loop {}",
                            clock(marks.first),
                            clock(marks.last),
                            if v.bar.looping { "on" } else { "off" }
                        );
                        return Ok(());
                    }
                    _ if take.is_some() => {
                        let mut t = take.take().unwrap();
                        t.poll(&v, &mut player);
                        interrupted = t.interrupted;
                        let i = t.finish(&v, &mut player, &mut candidate)?;
                        if player.cycle.is_some() {
                            focus = 0;
                        }
                        selected = Some((i, 0));
                        recorded = true;
                    }
                    _ if focus == 4 && keyboard::toggle(&e) => {
                        take = Some(Take::begin(&v, &mut player)?);
                        v.notice = "MIDI REC    /    B or Space to stop".into();
                        return Ok(());
                    }
                    Some(k @ (Keycode::P | Keycode::F4 | Keycode::T)) => {
                        let active = match focus {
                            3 => Some(v.panel.rack.selected_row()),
                            4 => v.panel.roll.current().map(|(row, _)| *row),
                            _ => None,
                        };
                        if let Some(i) = active {
                            if selected.is_none_or(|(row, _)| row != i) {
                                selected = Some((i, 0));
                                v.timeline.selected = selected;
                            }
                            v.top = v.top.clamp((i + 1).saturating_sub(VISIBLE), i);
                        }
                        v.panel.view = match k {
                            Keycode::P => 4,
                            Keycode::F4 => 3,
                            _ => 0,
                        };
                        if let Some((i, _)) = selected {
                            let id = &m.nodes[i].id;
                            if k == Keycode::P {
                                let _ = v.panel.roll.focus(&m, id);
                            }
                            if k == Keycode::F4 {
                                v.panel.rack.select(&v.panel.rows, id)?;
                            }
                        }
                        v.panel.roll.cancel();
                        v.panel.rack.cancel_drag();
                        return Ok(());
                    }
                    Some(k @ (Keycode::F7 | Keycode::F8)) => {
                        let region = k == Keycode::F8;
                        let kind = if region { "Region" } else { "Marker" };
                        let start = if region { v.marks.first } else { pos };
                        let end = region.then_some(v.marks.last);
                        let existing = m.cues.iter().position(|c| c.at == start && c.end == end);
                        if shift {
                            let c = candidate.cues.remove(existing.context("No matching cue")?);
                            cue_notice = Some(format!("Removed {kind} {} / Z undo", c.id));
                        } else {
                            ensure!(existing.is_none(), "Cue already exists");
                            let id = candidate.add_cue(start, end, "")?;
                            cue_notice = Some(format!("{kind} {id} / S save"));
                        }
                    }
                    Some(k @ (Keycode::PageUp | Keycode::PageDown)) => {
                        let mut targets: Vec<_> = m
                            .cues
                            .iter()
                            .filter(|c| c.at < v.len && c.end.is_none_or(|t| t <= v.len))
                            .collect();
                        targets.sort_by_key(|c| (c.at, c.end, c.id));
                        ensure!(!targets.is_empty(), "No cues in mix");
                        let i = match k {
                            Keycode::PageUp => targets
                                .partition_point(|c| c.at < pos)
                                .checked_sub(1)
                                .unwrap_or(targets.len() - 1),
                            _ => targets.partition_point(|c| c.at <= pos) % targets.len(),
                        };
                        let start = targets[i].at;
                        let c = targets
                            .iter()
                            .find(|c| c.at == start && c.end.is_some())
                            .copied()
                            .unwrap_or(targets[i]);
                        if let Some(end) = c.end {
                            v.marks = Cycle {
                                first: start,
                                last: end,
                            };
                            v.bar.looping = v.bar.looping && v.marks.length() >= 480;
                            player.cycle = v.bar.looping.then_some(v.marks);
                        } else if player
                            .cycle
                            .is_some_and(|r| !(r.first..r.last).contains(&start))
                        {
                            player.cycle = None;
                            v.bar.looping = false;
                        }
                        player.seek(start)?;
                        v.notice = format!(
                            "{} {}  {}",
                            if c.end.is_some() { "Region" } else { "Marker" },
                            c.id,
                            short(&c.name, 20)
                        );
                        return Ok(());
                    }
                    Some(Keycode::F11) if focus == 0 => {
                        let i = selected.context("Select a track for the new bus")?.0;
                        let id = &m.nodes[i].id;
                        let name = (1..=65)
                            .map(|k| format!("Bus-{k}"))
                            .find(|s| m.nodes.iter().all(|n| n.id != *s))
                            .context("No free bus name")?;
                        candidate.route(&["bus", &name, id])?;
                        selected = Some((candidate.nodes.len() - 1, 0));
                    }
                    Some(k @ (Keycode::F10 | Keycode::F12)) => {
                        let kind = if k == Keycode::F10 {
                            "regions"
                        } else {
                            "stems"
                        };
                        if player.playing {
                            player.toggle()?;
                        }
                        let stem = path.file_stem().unwrap().to_string_lossy();
                        let dir = (1..=9999)
                            .map(|i| path.with_file_name(format!("{stem}-{kind}-{i:03}")))
                            .find(|p| !p.exists())
                            .context("No free region directory")?;
                        if k == Keycode::F10 {
                            m.regions(path, &dir, plugins)?;
                        } else {
                            m.stems(path, &dir, plugins)?;
                        }
                        v.notice = format!("Saved {}", dir.file_name().unwrap().to_string_lossy());
                        return Ok(());
                    }
                    Some(Keycode::Z) => {
                        candidate = undo.last().context("nothing to undo")?.clone();
                        history = -1;
                    }
                    Some(Keycode::Y) => {
                        candidate = redo.last().context("nothing to redo")?.clone();
                        history = 1;
                    }
                    Some(Keycode::I) => {
                        v.notice = format!("MIDI {}", piano::export(&m, path)?);
                        return Ok(());
                    }
                    Some(Keycode::N) => {
                        candidate.midi_track("Keys")?;
                        selected = Some((candidate.nodes.len() - 1, 0));
                        focus = 4;
                    }
                    Some(k @ (Keycode::Up | Keycode::Down | Keycode::Delete))
                        if alt && focus != 3 =>
                    {
                        let g = &mut candidate.grid;
                        let tick = g.tick(g.quantize(pos));
                        let bpm = g.tempo(tick);
                        g.set(
                            tick,
                            match k {
                                Keycode::Delete => None,
                                Keycode::Up => Some((bpm + 1).min(400)),
                                _ => Some((bpm - 1).max(20)),
                            },
                        )?;
                    }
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
                        let dest = export(&m, path, plugins)?;
                        v.notice = format!("WAV {}", dest.file_name().unwrap().to_string_lossy());
                        return Ok(());
                    }
                    Some(Keycode::Space) => return player.toggle(),
                    Some(Keycode::Home) => {
                        player.playing = false;
                        return player.seek(0);
                    }
                    _ if focus == 3 && !matches!(e, Event::DropFile { .. }) => {
                        fx.handle(&e, &mut v.panel.rack)?;
                        if fx.adjusting() {
                            return Ok(());
                        }
                        fx = rack::History::default();
                        if v.panel
                            .rack
                            .slots
                            .iter()
                            .zip(&m.nodes)
                            .all(|(c, n)| *c == n.chain())
                        {
                            return Ok(());
                        }
                        candidate = v.panel.rack.apply(&m, &m.levels());
                    }
                    Some(Keycode::Left) => return player.seek(pos.saturating_sub(SECOND)),
                    Some(Keycode::Right) => return player.seek(pos + SECOND),
                    Some(k @ (Keycode::Equals | Keycode::Plus | Keycode::Minus)) => {
                        v.bar
                            .disk_zoom(if k == Keycode::Minus { -1 } else { 1 }, pos, v.len);
                        return Ok(());
                    }
                    Some(k @ (Keycode::Comma | Keycode::Period)) => {
                        v.bar.scroll(k == Keycode::Period);
                        return Ok(());
                    }
                    Some(Keycode::G) => candidate.grid.snap = if m.grid.snap == 0 { 2 } else { 0 },
                    _ if focus == 4 && !matches!(e, Event::DropFile { .. }) => {
                        if matches!(
                            e,
                            Event::MouseButtonDown {
                                x: 0..=145,
                                y: 524..=570,
                                ..
                            }
                        ) {
                            v.notice = format!("MIDI {}", piano::export(&m, path)?);
                            return Ok(());
                        }
                        match v
                            .panel
                            .roll
                            .edit_event(&e, scale, |pcm| player.audition(pcm))?
                        {
                            Response::Apply(Edit::Notes(i, p)) => {
                                candidate.nodes[i].source = crate::mix::Source::Midi(p);
                                selected = Some((i, 0));
                            }
                            Response::Apply(Edit::NewMidi) => {
                                candidate.midi_track("Keys")?;
                                selected = Some((candidate.nodes.len() - 1, 0));
                            }
                            _ => {
                                if let Event::MouseButtonDown {
                                    x: x @ 208..=1000,
                                    y: 79..=115,
                                    ..
                                } = e
                                {
                                    player.seek(scale.time(x as usize))?;
                                }
                                return Ok(());
                            }
                        }
                    }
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
                            if Path::new(filename)
                                .file_name()
                                .is_some_and(|s| s == "mix.patch.json")
                            {
                                let (next, i) = crate::study::mixer::candidate(
                                    &m,
                                    path,
                                    Path::new(filename),
                                    false,
                                )?;
                                candidate = next;
                                focus = 0;
                                selected = Some((i, 0));
                            } else if crate::study::is_patch(filename) {
                                let (updated, i) =
                                    crate::study::candidate(&m, Path::new(filename), false)?;
                                candidate = updated;
                                focus = 4;
                                selected = Some((i, 0));
                                proposal = Some(i);
                            } else {
                                candidate.import(path, Path::new(filename), 0)?;
                                focus = if crate::midi::is_midi(Path::new(filename)) {
                                    4
                                } else {
                                    0
                                };
                                selected = Some((candidate.nodes.len() - 1, 0));
                            }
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
                let mut push_history = || match history {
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
                };
                // Cue-only edits must never replace the DSP graph or interrupt playback.
                if candidate.cues != m.cues {
                    let mut audio_only = candidate.clone();
                    audio_only.cues.clone_from(&m.cues);
                    if audio_only.document()? == m.document()? {
                        let data = candidate.document()?;
                        recovery.write(&candidate)?;
                        v.cues.clone_from(&candidate.cues);
                        push_history();
                        m = candidate;
                        dirty = data != saved;
                        v.notice = cue_notice.unwrap_or_else(|| "Cues updated".into());
                        return Ok(());
                    }
                }
                // Plugin creation may take longer than the SDL queue. Keep
                // feeding the active graph until the replacement is ready.
                let mixer = if player.playing {
                    thread::scope(|scope| -> Result<Mixer> {
                        let build = scope.spawn(|| Mixer::open(path, &candidate, false, plugins));
                        while !build.is_finished() {
                            player.pump()?;
                            thread::sleep(Duration::from_millis(2));
                        }
                        build.join().ok().context("FX loader stopped")?
                    })?
                } else {
                    Mixer::open(path, &candidate, false, plugins)?
                };
                let mut next = View::load(&candidate, path, &mixer, Some(&v), plugins)?;
                next.panel.view = focus;
                if let Some(i) = proposal {
                    next.panel.roll.focus(&candidate, &candidate.nodes[i].id)?;
                }
                next.timeline.selected = selected
                    .filter(|(i, _)| *i < candidate.nodes.len())
                    .map(|(i, j)| (i, j.min(next.timeline.clips[i].len().saturating_sub(1))));
                next.top = v.top.min(candidate.nodes.len().saturating_sub(VISIBLE));
                if candidate.nodes.len() > m.nodes.len() {
                    next.top = candidate.nodes.len().saturating_sub(VISIBLE);
                    if recorded && let Some((i, _)) = selected {
                        next.top = next.top.min(i);
                    }
                }
                next.bar = v.bar;
                next.bar.grid = candidate.grid;
                let data = candidate.document()?;
                recovery.write(&candidate)?;
                let reader = ReadAhead::new(Source::Tracks(mixer))?;
                // An FX swap can change the tail length. Preserve the user’s
                // loop (including silence past a shortened tail).
                if focus == 3 && next.bar.looping {
                    next.marks = v.marks;
                }
                if next.bar.looping && next.marks != v.marks {
                    next.bar.looping = false;
                    player.cycle = None;
                    player.playing = false;
                }
                player.replace(reader, next.len, if recorded { player.pos() } else { pos })?;
                next.playing = player.playing;
                player.cue.grid = candidate.grid;
                push_history();
                m = candidate;
                dirty = data != saved;
                v = next;
                v.notice = if let Some(summary) = mic_result.filter(|_| !interrupted) {
                    summary
                } else {
                    if proposal.is_some() {
                        "Proposal / Space play / Z undo / S save copy"
                    } else if interrupted {
                        "Input interrupted / partial take saved"
                    } else if player.pending.is_some() {
                        "Preparing live change..."
                    } else if dirty {
                        "Edited / S save"
                    } else {
                        "Saved"
                    }
                    .into()
                };
                Ok(())
            })();
            if let Err(err) = action {
                eprintln!("{err:#}");
                if v.panel.view == 3 {
                    fx = rack::History::default();
                    v.panel.rack = rack::Rack::new(&m);
                    v.panel.rack.span = v.len;
                    v.panel.rack.discover(plugins)?;
                }
                v.notice = err.to_string();
            }
            repaint = true;
        }
        thread::sleep(Duration::from_millis(if take.is_some() { 2 } else { 8 }));
    }
}
