//! The disk editor uses the same clip gestures and mutation rules as Timeline.
mod fader;
mod monitor;
mod navigation;
mod waves;
use super::*;
use crate::mix::items::Asset;
use crate::mix::multitrack::Mixer;
use anyhow::Context;
use arrange::{Edit, Response, Timeline};
use transport::Bar;
type Peaks = std::collections::BTreeMap<Asset, Arc<(usize, Vec<f32>)>>;

#[derive(Clone)]
struct View {
    monitor: monitor::Monitor,
    timeline: Timeline,
    cues: Vec<crate::mix::cues::Cue>,
    selection: std::collections::BTreeSet<(usize, usize)>,
    insert_here: Option<usize>,
    panel: Panel,
    labels: Vec<(String, f32)>,
    peaks: Peaks,
    bases: Vec<Option<Asset>>,
    bar: Bar,
    len: usize,
    top: usize,
    notice: String,
    playing: bool,
    marks: Cycle,
    click: bool,
    count: bool,
    recording: bool,
    checking: bool,
    mic_level: microphone::Level,
    inputs: microphone::Levels,
    screen: bool,
    help: bool,
    taps: Vec<Arc<std::sync::atomic::AtomicU32>>,
    faders: Vec<Arc<std::sync::atomic::AtomicU32>>,
    writing: Option<(usize, f32)>,
    lanes: Option<(usize, usize)>,
    swipe: Option<(usize, usize)>,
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
        let peaks = old.map(|v| v.peaks.clone()).unwrap_or_default();
        let bases = m.nodes.iter().map(|n| n.asset().ok()).collect();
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
            monitor: old.map_or_else(Default::default, |v| v.targets(m)),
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
            selection: Default::default(),
            insert_here: None,
            timeline: Timeline::load(m, path)?,
            peaks,
            bases,
            labels: m.nodes.iter().map(|n| (n.id.clone(), n.level)).collect(),
            bar: Bar::default(),
            len,
            top: 0,
            notice: "Drop files   / Help   O Fixed lanes".into(),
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
            checking: false,
            mic_level: Default::default(),
            inputs: Default::default(),
            screen: false,
            help: false,
            taps: mixer.taps.clone(),
            faders: mixer.faders.clone(),
            writing: None,
            lanes: None,
            swipe: None,
        };
        v.bar.grid = m.grid;
        v.timeline.selected = Some((0, 0));
        Ok(v)
    }
    fn draw_clips(
        &self,
        to: &mut Sheet,
        scale: transport::Scale,
        i: usize,
        y: f32,
        clips: &[crate::mix::arrange::Clip],
    ) {
        for (j, c) in clips.iter().enumerate() {
            let l = scale.pixel(c.start).max(X as i32) as f32;
            let r = scale.pixel(c.end()).min(1000) as f32;
            if r > l + 3. {
                if self.lanes.is_none() && self.selection.contains(&(i, j)) {
                    to.line(at(l, y + 2.), at(r, y + 2.), 3., ALARM);
                }
                let shade = if c.mute || self.timeline.layout[i].mute {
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
                let Some(wave) = c.asset.or(self.bases[i]).and_then(|a| self.peaks.get(&a)) else {
                    continue;
                };
                let (step, peaks) = wave.as_ref();
                for x in (l as usize + 1)..r as usize {
                    let source = |px: usize| {
                        (scale.start + (px - X) * scale.span / super::super::WIDTH)
                            .clamp(c.start, c.end())
                            - c.start
                            + c.offset
                    };
                    let (a, b) = (source(x), source(x + 1));
                    let (a, b) = if c.reverse {
                        let end = 2 * c.offset + c.frames;
                        (end - b, end - a)
                    } else {
                        (a, b)
                    };
                    let a = a / step;
                    let b = b.div_ceil(*step);
                    if a >= b {
                        continue;
                    }
                    let h = peaks[a..b].iter().copied().fold(0., f32::max);
                    let h = (h * c.amplitude()).min(1.).sqrt() * 19.;
                    to.line(
                        at(x as f32, y + 45. - h),
                        at(x as f32, y + 45. + h.max(1.)),
                        1.,
                        INK.times(shade),
                    );
                }
                if r - l > 130. {
                    to.text(
                        &format!(
                            "{} {}{}{}",
                            clock(c.frames),
                            if r - l > 205. {
                                c.gain.map_or(String::new(), |g| format!("x{g:.3} "))
                            } else {
                                String::new()
                            },
                            if c.reverse { "REV " } else { "" },
                            if c.mute { "M" } else { "" }
                        ),
                        at(l + 10., y + 22.),
                        UNIT,
                        SOFT,
                        Side::Left,
                    );
                }
            }
        }
    }
    fn draw_lanes(&self, to: &mut Sheet, scale: transport::Scale, i: usize, index: usize) {
        let lanes = &self.timeline.layout[i].lanes;
        let top = index / (VISIBLE - 1) * (VISIBLE - 1);
        to.text("COMP", at(24., 148.), TITLE, INK, Side::Left);
        to.text(
            &short(&self.labels[i].0, 17),
            at(24., 172.),
            NAME,
            SOFT,
            Side::Left,
        );
        self.draw_clips(to, scale, i, TOP as f32, &self.timeline.clips[i]);
        for (j, lane) in lanes.iter().enumerate().skip(top).take(VISIBLE - 1) {
            let y = (TOP + (j - top + 1) * ROW) as f32;
            to.line(at(0., y), at(1000., y), 1., HINT);
            let color = if index == j { ALARM } else { SOFT };
            to.text(
                &format!("Lane {} / {}", j + 1, lanes.len()),
                at(24., y + 28.),
                UNIT,
                color,
                Side::Left,
            );
            to.text(
                &short(&lane.name, 16),
                at(24., y + 52.),
                NAME,
                INK,
                Side::Left,
            );
            self.draw_clips(to, scale, i, y, &lane.clips);
            // Show where the comp references the same take and source frames.
            for c in &self.timeline.clips[i] {
                let x = scale.pixel(c.start).max(X as i32);
                let end = scale.pixel(c.end()).min(1000);
                if x < end
                    && lane.clips.iter().any(|s| {
                        s.asset == c.asset
                            && c.start >= s.start
                            && c.end() <= s.end()
                            && c.reverse == s.reverse
                            && s.offset_for(c.start, c.end()) == c.offset
                    })
                {
                    to.line(at(x as f32, y + 69.), at(end as f32, y + 69.), 3., INK);
                }
            }
            if index == j {
                let (a, b) = self.swipe.unwrap_or((self.marks.first, self.marks.last));
                let left = scale.pixel(a.min(b)).clamp(X as i32, 1000) as f32;
                let right = scale.pixel(a.max(b)).clamp(X as i32, 1000) as f32;
                to.line(at(left, y + 6.), at(right, y + 6.), 3., ALARM);
                to.line(at(left, y + 6.), at(left, y + 68.), 2., ALARM);
                to.line(at(right, y + 6.), at(right, y + 68.), 2., ALARM);
            }
        }
        to.text("Swipe a lane to copy a range     Up / Down  Select     Enter  Use lane     Shift + Enter  In to Out",at(25.,601.),NAME,INK,Side::Left);
        to.text(
            "O  Tracks     Space  Play     Z / Y  Undo / Redo     S  Save copy",
            at(25., 648.),
            NAME,
            SOFT,
            Side::Left,
        );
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
fn shortcuts(to: &mut Sheet) {
    to.text(
        "Tracks    /    Keyboard shortcuts",
        at(25., 44.),
        TITLE,
        INK,
        Side::Left,
    );
    to.text(
        "Shift+F3 Add lane    O Lanes    Ctrl+T Touch    Ctrl+L Latch    Ctrl+F Follow    Esc Back",
        at(994., 44.),
        UNIT,
        SOFT,
        Side::Right,
    );
    to.text("Ctrl+G  Go to track    /    Ctrl+Home or End  First or last    /    Ctrl+Page Up or Down  Move 6 rows    /    Ctrl+1-8  Pin input", at(25., 663.), UNIT, SOFT, Side::Left);
    for (i, (title, bindings)) in [
        (
            "Select and edit",
            [
                ("A", "Insert next WAV drop at cursor"),
                ("Q   /   Shift + Q", "Mark clip   /   Clear marks"),
                ("Ctrl + A   /   Q", "Mark all audio   /   One row"),
                ("Alt + Q", "Mark clips using the same WAV"),
                ("Shift + Left / Right", "Move marks by 10 ms"),
                ("Shift + D   /   Delete", "Copy marks   /   Remove marks"),
                ("U   /   V", "Mute clip   /   Reverse"),
                ("Shift + J", "Glue consecutive marks"),
            ],
        ),
        (
            "Record and comp",
            [
                ("K   /   C", "Click   /   Count in"),
                ("R   /   B", "Microphone   /   MIDI record"),
                ("F5   /   F6", "Set In   /   Out"),
                ("L", "Loop on or off"),
                ("Shift + R", "Punch In to Out with loop off"),
                ("Shift + T", "Hear only this pass of a loop"),
                ("F2", "Set comp destination"),
                ("F3", "Copy In to Out from this take"),
            ],
        ),
        (
            "Mix and route",
            [
                ("M   /   Up / Down", "Mute track   /   Adjust volume"),
                ("Ctrl + Up / Down", "Write trim at playhead"),
                ("F1", "Freeze or thaw while paused"),
                ("F11   /   Shift + F11", "Add bus   /   Add return"),
                ("H", "Use selected bus for sends"),
                ("W", "Create send or toggle pre/post"),
                ("Shift + Up / Down", "Adjust send gain"),
                ("Shift + W", "Remove send"),
            ],
        ),
        (
            "Navigate and save",
            [
                ("Space   /   Home", "Play or pause   /   Stop"),
                ("X   /   D", "Split   /   Duplicate clip"),
                (";   /   '", "Pitch down / up one semitone"),
                ("Shift + ;   /   '", "Shorten / lengthen by 10%"),
                ("F7   /   F8", "Add marker   /   Add region"),
                ("Z   /   Y", "Undo   /   Redo"),
                ("S   /   E", "Save a copy   /   Export WAV"),
                ("F10   /   F12", "Render regions   /   Stems"),
            ],
        ),
    ]
    .iter()
    .enumerate()
    {
        let x = 25. + 494. * (i % 2) as f32;
        let y = 96. + 294. * (i / 2) as f32;
        to.line(at(x, y - 24.), at(x + 470., y - 24.), 1., HINT);
        to.text(title, at(x, y + 3.), TITLE, INK, Side::Left);
        for (j, (keys, label)) in bindings.iter().enumerate() {
            let row = y + 37. + j as f32 * 29.;
            to.text(keys, at(x, row), NAME, INK, Side::Left);
            to.text(label, at(x + 178., row), NAME, SOFT, Side::Left);
        }
    }
}

impl Piece for View {
    fn size(&self) -> (f32, f32) {
        (W as f32, H as f32)
    }
    fn draw(&self, to: &mut Sheet) {
        if self.help {
            shortcuts(to);
            return;
        }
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
        if self.checking || self.recording {
            microphone::draw_inputs(to, &self.inputs);
        } else {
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
        }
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
            if self.checking {
                "Input"
            } else if self.recording {
                "REC  R"
            } else {
                "Mic  R"
            },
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
            if !(self.checking || self.recording) || x >= 800. {
                to.text(text, at(x, 40.), TITLE, INK, Side::Left);
            }
        }
        if self.checking || self.recording {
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
        let mut status = String::new();
        for (key, rows) in [("S", &self.monitor.solo), ("R", &self.monitor.arm)] {
            match rows.as_slice() {
                [] => (),
                [i] => status.push_str(&format!(" {key}{}", i + 1)),
                more => status.push_str(&format!(" {key}x{}", more.len())),
            }
        }
        if status.is_empty() {
            status.push_str("  48 kHz")
        }
        to.text(
            &format!(
                "{}-{} / {} {status}",
                self.top + 1,
                (self.top + VISIBLE).min(self.labels.len()),
                self.labels.len()
            ),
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
        if let Some((i, index)) = self.lanes {
            self.draw_lanes(to, scale, i, index);
            return;
        }
        for (i, (name, level)) in self.labels.iter().enumerate().skip(self.top).take(VISIBLE) {
            let y = (TOP + (i - self.top) * ROW) as f32;
            to.line(at(0., y), at(W as f32, y), 1., HINT);
            to.text(&short(name, 9), at(25., y + 30.), NAME, INK, Side::Left);
            self.draw_targets(to, i, y);
            self.draw_fader(to, i, y);
            to.text("-", at(25., y + 53.), NAME, INK, Side::Left);
            to.text("+", at(84., y + 53.), NAME, INK, Side::Left);
            to.text(
                &format!("{level:.2}"),
                at(45., y + 53.),
                UNIT,
                SOFT,
                Side::Left,
            );
            if self.timeline.layout[i].follow.is_some() {
                to.text("BPM", at(109., y + 53.), UNIT, ALARM, Side::Left);
            }
            if !self.timeline.layout[i].lanes.is_empty() {
                to.text(
                    &format!("L{}", self.timeline.layout[i].lanes.len()),
                    at(109., y + 53.),
                    UNIT,
                    ALARM,
                    Side::Left,
                );
            }
            if self.timeline.layout[i].frozen.is_some() {
                to.text("FRZ", at(109., y + 53.), UNIT, SOFT, Side::Left);
            }
            if let Some(part) = self.panel.roll.part(i) {
                for n in &part.notes {
                    let x = scale.pixel(self.bar.grid.frame(n.at)).max(X as i32);
                    let right = scale.pixel(self.bar.grid.frame(n.end())).min(1000);
                    if x < 1000 && right >= x {
                        let yy = y + 55. - (n.key as f32 - 40.).clamp(0., 40.);
                        to.line(at(x as f32, yy), at(right.max(x + 1) as f32, yy), 3., INK);
                    }
                }
                to.text("MIDI", at(109., y + 53.), UNIT, SOFT, Side::Left);
            }
            self.draw_clips(to, scale, i, y, &self.timeline.clips[i]);
            self.timeline.draw(to, i + 1, y, scale);
            if let Some((row, value)) = self.writing
                && row == i
            {
                let x = X as f32 + value * 396.;
                to.line(at(X as f32, y + 65.), at(x, y + 65.), 4., ALARM);
                to.line(at(x, y + 5.), at(x, y + 68.), 2., ALARM);
            }
            let lane = &self.panel.rack.slots[i].trim;
            if !lane.is_empty() {
                let xy = |frame, value: f32| at(scale.pixel(frame) as f32, y + 68. - value * 15.);
                let end = scale.start + scale.span;
                let mut prev = xy(scale.start, crate::automation::gain(lane, scale.start));
                for p in lane
                    .iter()
                    .filter(|p| (scale.start..=end).contains(&p.frame))
                {
                    let pos = xy(p.frame, p.value);
                    to.line(prev, pos, 1.5, ALARM);
                    to.line(at(pos.x, pos.y - 2.), at(pos.x, pos.y + 2.), 4., ALARM);
                    prev = pos;
                }
                to.line(
                    prev,
                    xy(end, crate::automation::gain(lane, end)),
                    1.5,
                    ALARM,
                );
            }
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
            to.text("A WAV   Q Select   X Split   Ctrl+J Solo   Ctrl+R Arm   Ctrl+1-8 Mono   Ctrl+Shift+1-4 Stereo   Ctrl+I Check   Shift+R Punch",at(24.,599.),UNIT,SOFT,Side::Left);
        }
        to.line(at(0., 618.), at(W as f32, 618.), 1., HINT);
        to.text(
            "/ Shortcuts     Space Play     +/- Zoom     F7 Marker     F8 Region     F10 Regions     F11 Bus     F12 Stems",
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
        "Lanes" => {
            let i = m
                .nodes
                .iter()
                .position(|n| target.is_none_or(|id| id == n.id) && !n.arrangement.lanes.is_empty())
                .context("select a comp track")?;
            v.lanes = Some((i, 0));
            0
        }
        "Shortcuts" => {
            v.help = true;
            0
        }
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
        _ => bail!("expected Timeline, Shortcuts, Piano or FX"),
    };
    v.prepare_page(path)?;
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
    inputs: Vec<Input>,
    row: usize,
    start: usize,
    last: usize,
    interrupted: bool,
    // The transport is monotone. The event clock is local to each pass.
    passes: Vec<Vec<Part>>,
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
        let capacity = crate::mix::MAX_NODES - v.labels.len();
        ensure!(
            player.cycle.is_none() || capacity > 0,
            "Loop recording needs a free track"
        );
        ensure!(last > g.tick(start), "Recording range too short");
        let blank = part.recording(g.tick(start));
        let inputs = Input::ports(blank)?;
        if inputs.len() > 1 || player.cycle.is_some() {
            ensure!(
                capacity >= inputs.len(),
                "Need one free track per MIDI port"
            );
        }
        let keyboards = inputs
            .iter()
            .map(Input::keyboard)
            .collect::<Result<Vec<_>>>()?;
        player.activate();
        player.keyboard = Some(keyboards);
        player.end = max;
        player.seek(start)?;
        player.cue.arm(start);
        player.playing = true;
        Ok(Self {
            row: *row,
            passes: vec![vec![]; inputs.len()],
            inputs,
            start,
            last,
            interrupted: false,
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
            while self.lap < lap {
                // Reserve a complete pass for every port before entering the next lap.
                for (input, passes) in self.inputs.iter_mut().zip(&mut self.passes) {
                    match input.take.wrap(g.tick(c.first), self.last, g) {
                        Ok(part) if !part.notes.is_empty() => {
                            passes.push(part);
                            self.capacity -= 1;
                        }
                        Ok(_) => {}
                        Err(e) => {
                            eprintln!("MIDI loop: {e}");
                            self.interrupted = true;
                            return true;
                        }
                    }
                }
                self.lap += 1;
                if self.capacity < self.inputs.len() {
                    return true;
                }
            }
            c.map(elapsed)
        } else {
            elapsed
        };
        self.end_tick = g.tick(pos).min(self.last);
        let t =
            (player.running && player.lead_left() == 0).then(|| self.end_tick.min(self.last - 1));
        let voice = v.panel.roll.current().unwrap().1.voice;
        for (input, keyboard) in self
            .inputs
            .iter_mut()
            .zip(player.keyboard.as_mut().unwrap())
        {
            if let Err(e) = input.drain(t, |ch, msg| keyboard.message(voice, ch, msg)) {
                eprintln!("MIDI input stopped: {e}");
                self.interrupted = true;
            }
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
        let multi = self.inputs.len() > 1;
        if !multi && player.cycle.is_none() {
            let input = self.inputs.pop().unwrap();
            ensure!(input.take.count() > 0, "No notes recorded");
            let layer = input.take.finish(self.end_tick, g)?;
            candidate.nodes[self.row].source =
                crate::mix::Source::Midi(v.panel.roll.current().unwrap().1.overdub(layer, g)?);
            return Ok(self.row);
        }
        let mut selected = None;
        let keep_partial = self.capacity >= self.inputs.len();
        for (port, (input, mut passes)) in self.inputs.into_iter().zip(self.passes).enumerate() {
            let active = passes.len().saturating_sub(1);
            if keep_partial && input.take.count() > 0 {
                passes.push(input.take.finish(self.end_tick, g)?);
            }
            if passes.is_empty() {
                continue;
            }
            selected.get_or_insert(candidate.nodes.len() + active);
            let group = if passes.len() > 1 {
                Some(getrandom::u64()? >> 11)
            } else {
                None
            };
            let name = if multi {
                format!("Port-{}", port + 1)
            } else {
                "Loop".to_owned()
            };
            for (i, part) in passes.into_iter().enumerate() {
                let mut row = candidate.nodes[self.row].clone();
                candidate.midi_track(&name)?;
                let dst = candidate.nodes.last_mut().unwrap();
                row.id = dst.id.clone();
                row.source = crate::mix::Source::Midi(part);
                row.arrangement.mute = i != active;
                row.arrangement.take_group = group;
                *dst = row;
            }
        }
        selected.context("No notes recorded")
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
    let page = v.start_page(path)?;
    let mut jump = navigation::Jump::default();
    let mut waveforms = waves::Loader::default();
    if !recovery.notice().is_empty() {
        v.notice = recovery.notice().into()
    }
    let mut player = Stream::new(Source::Tracks(mixer), &sdl, 0, v.len)?;
    let window = video_output(&sdl)?
        .window(
            &format!("SMIDJA   /   {}", path.display()),
            W as u32,
            H as u32,
        )
        .position_centered()
        .build()?;
    // Cache the page without the cursor in the native window format.
    let mut page_pixels = None;
    let mut events = sdl.event_pump().map_err(Error::msg)?;
    let mut undo: Vec<Mix> = vec![];
    let mut redo: Vec<Mix> = vec![];
    let mut fx = rack::History::default();
    let mut repaint = true;
    let mut shown_cursor = None;
    let mut warned = false;
    let mut previous = 0;
    let mut take: Option<Take> = None;
    let mut mic: Option<microphone::Mic> = None;
    let mut check: Option<microphone::Check> = None;
    let mut swapped = 0;
    let mut send_target: Option<String> = None;
    let mut writing: Option<write::Pass> = None;
    let mut drag: Option<usize> = None;
    let mut comp_target: Option<String> = None;
    player.cue.grid = m.grid;
    v.peaks = page
        .join()
        .map_err(|_| anyhow::anyhow!("waveform worker failed"))??;
    let mut wake = None;
    loop {
        let auto_stop = take.as_mut().is_some_and(|t| t.poll(&v, &mut player));
        player.pump()?;
        let auto_stop = auto_stop || mic.as_mut().is_some_and(|m| m.poll(&player));
        if let Some(c) = &mut check {
            match c.poll() {
                Ok(Some(level)) => {
                    repaint |= level != v.mic_level || c.inputs != v.inputs;
                    v.mic_level = level;
                    v.inputs = c.inputs;
                }
                Err(e) => {
                    v.notice = e.to_string();
                    check = None;
                    v.checking = false;
                    repaint = true;
                }
                Ok(None) => {}
            }
        }
        if let Some(rec) = &mic
            && (v.mic_level != rec.level || v.inputs != rec.inputs)
        {
            v.mic_level = rec.level;
            v.inputs = rec.inputs;
            repaint = true;
        }
        if take.is_some() || mic.is_some() {
            let lead = player.lead_left();
            let msg = if lead > 0 {
                format!("Count in   {:.1} s", lead as f32 / RATE as f32)
            } else if let Some(t) = &take {
                format!(
                    "MIDI {} ports  {} notes   Take {}  B stop",
                    t.inputs.len(),
                    t.inputs.iter().map(|i| i.take.count()).sum::<usize>(),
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
            v.notice = format!("Old audio active / {e}");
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
        let x = v.bar.scale(v.len).pixel(pos);
        let cursor = (!v.help && v.panel.view != 3 && (X as i32..=1000).contains(&x)).then_some(x);
        repaint = waveforms.update(&mut v, path, repaint)?;
        let redraw = repaint;
        if repaint {
            let mut pixels = v.pixels();
            let format = window
                .surface(&events)
                .map_err(Error::msg)?
                .pixel_format_enum();
            let mut src = sdl2::surface::Surface::from_data(
                &mut pixels,
                W as u32,
                H as u32,
                (W * 4) as u32,
                PixelFormatEnum::ABGR8888,
            )
            .map_err(Error::msg)?;
            src.set_blend_mode(sdl2::render::BlendMode::None)
                .map_err(Error::msg)?;
            let mut page = src.convert_format(format).map_err(Error::msg)?;
            page.set_blend_mode(sdl2::render::BlendMode::None)
                .map_err(Error::msg)?;
            page_pixels = Some(page);
            drop(src);
            player.screen.view(
                Arc::new(pixels),
                v.bar.scale(v.len),
                v.panel.view == 3 || v.help,
            );
            repaint = false;
        }
        if redraw || shown_cursor != Some(cursor) {
            let page = page_pixels.as_ref().unwrap();
            let mut surface = window.surface(&events).map_err(Error::msg)?;
            let mut dirty = [Rect::new(0, 0, 1, 1); 2];
            let mut count = 0;
            if redraw {
                page.blit(None, &mut surface, None).map_err(Error::msg)?;
            } else if let Some(Some(x)) = shown_cursor {
                let old = Rect::new(x, 109, 2, 463);
                page.blit(old, &mut surface, old).map_err(Error::msg)?;
                dirty[count] = old;
                count += 1;
            }
            if let Some(x) = cursor {
                let line = Rect::new(x, 109, 2, 463);
                surface
                    .fill_rect(line, Color::RGB(255, 100, 65))
                    .map_err(Error::msg)?;
                dirty[count] = line;
                count += 1;
            }
            if redraw {
                surface.update_window()
            } else {
                surface.update_window_rects(&dirty[..count])
            }
            .map_err(Error::msg)?;
            shown_cursor = Some(cursor);
        }
        // Keep edits frozen until the complete take is validated and committed.
        for e in (auto_stop || (writing.is_some() && !player.playing))
            .then_some(Event::Quit { timestamp: 0 })
            .into_iter()
            .chain(wake.take())
            .chain(events.poll_iter())
        {
            if invalidates_view(&e) {
                repaint = true;
            }
            if check.is_some() {
                let start = matches!(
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
                );
                let exit = matches!(
                    e,
                    Event::Quit { .. }
                        | Event::Window {
                            win_event: sdl2::event::WindowEvent::Close,
                            ..
                        }
                );
                if start
                    || exit
                    || matches!(
                        e,
                        Event::KeyDown {
                            keycode: Some(Keycode::I | Keycode::Escape | Keycode::Space),
                            repeat: false,
                            ..
                        } | Event::MouseButtonDown {
                            x: 908..=1012,
                            y: 0..=76,
                            ..
                        }
                    )
                {
                    check = None;
                    v.checking = false;
                    v.notice = "Input check stopped".into();
                    repaint = true;
                    if !start && !exit {
                        continue;
                    }
                } else {
                    continue;
                }
            }
            let mut released = None;
            if let Some(i) = drag {
                repaint = true;
                match e {
                    Event::MouseMotion { x, .. } => {
                        v.preview_gain(&player, i, x);
                        continue;
                    }
                    Event::MouseButtonUp {
                        mouse_btn: MouseButton::Left,
                        x,
                        ..
                    } => {
                        v.preview_gain(&player, i, x);
                        drag = None;
                        let value = v.labels[i].1;
                        v.labels[i].1 = m.nodes[i].level;
                        if value == m.nodes[i].level {
                            v.reset_gain(&player, i, value);
                            continue;
                        }
                        released = Some((i, value));
                    }
                    Event::Quit { .. }
                    | Event::Window {
                        win_event: sdl2::event::WindowEvent::FocusLost,
                        ..
                    }
                    | Event::KeyDown {
                        keycode: Some(Keycode::Escape),
                        ..
                    } => {
                        v.reset_gain(&player, i, m.nodes[i].level);
                        drag = None;
                        v.notice = "Fader cancelled".into();
                        if !matches!(e, Event::Quit { .. }) {
                            continue;
                        }
                    }
                    _ => continue,
                }
            }
            let mut completed = None;
            if let Some(pass) = &mut writing {
                let frame = player.pos().min(v.len - 1);
                match e {
                    Event::KeyDown {
                        keycode: Some(Keycode::Escape),
                        ..
                    } => {
                        writing = None;
                        player.automating = false;
                        v.writing = None;
                        v.notice = "Trim pass cancelled".into();
                        repaint = true;
                        continue;
                    }
                    Event::MouseMotion { x, .. } if !pass.held => {
                        pass.update(frame, x);
                        let val = pass.points.last().unwrap().value;
                        v.writing = Some((pass.row, val));
                        v.notice = format!(
                            "{} {:.2} / Esc cancel",
                            if pass.latch { "Latch" } else { "Touch" },
                            val
                        );
                        repaint = true;
                        continue;
                    }
                    Event::MouseButtonUp {
                        mouse_btn: MouseButton::Left,
                        ..
                    } if pass.latch => {
                        pass.held = true;
                        v.notice = "Latched / Space to finish".into();
                        repaint = true;
                        continue;
                    }
                    Event::MouseButtonDown {
                        mouse_btn: MouseButton::Left,
                        ..
                    } => {
                        pass.held = false;
                        continue;
                    }
                    Event::MouseButtonUp {
                        mouse_btn: MouseButton::Left,
                        ..
                    } => {}
                    Event::Quit { .. }
                    | Event::KeyDown {
                        keycode: Some(Keycode::Space),
                        repeat: false,
                        ..
                    } => {
                        if player.playing {
                            player.toggle()?;
                        }
                    }
                    _ => continue,
                }
                completed = writing.take();
                player.automating = false;
                v.writing = None;
            }
            if v.panel.view == 0 && take.is_none() && mic.is_none() {
                if !v.help && v.lanes.is_none() && completed.is_none() && jump.handle(&e, &mut v) {
                    warned = false;
                    repaint = true;
                    continue;
                }
                if matches!(
                    e,
                    Event::KeyDown {
                        keycode: Some(Keycode::Slash),
                        repeat: false,
                        ..
                    }
                ) || (v.help
                    && matches!(
                        e,
                        Event::KeyDown {
                            keycode: Some(Keycode::Escape),
                            ..
                        }
                    ))
                {
                    v.help = !v.help;
                    repaint = true;
                    continue;
                }
                if v.help && !capture::quit(&e) {
                    if matches!(
                        e,
                        Event::KeyDown {
                            keycode: Some(Keycode::Space),
                            repeat: false,
                            ..
                        }
                    ) {
                        player.toggle()?;
                    }
                    continue;
                }
            }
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
            } else if completed.is_none() && capture::quit(&e) && player.screen.active() {
                player.tap();
                v.notice = player.screen.finish().unwrap_or_else(|e| e.to_string());
                repaint = true;
                continue;
            } else if completed.is_none() && capture::quit(&e) {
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
            if completed.is_none()
                && v.panel.view == 0
                && !v.help
                && v.lanes.is_none()
                && take.is_none()
                && mic.is_none()
                && let Some((row, x)) = v.fader_at(&e)
            {
                drag = Some(row);
                v.selection.clear();
                v.insert_here = None;
                v.preview_gain(&player, row, x);
                repaint = true;
                continue;
            }
            let pos = player.pos();
            let scale = v.bar.scale(v.len);
            if v.panel.view == 3 && fx.idle_motion(&e, &v.panel.rack) {
                continue;
            }
            if v.lanes.is_none() && v.panel.view == 0 && matches!(e, Event::MouseMotion { .. }) {
                if matches!(
                    v.timeline.handle(&e, v.top + 1, scale, pos),
                    Response::Redraw
                ) {
                    repaint = true;
                }
                continue;
            }
            let action = (|| -> Result<()> {
                if completed.is_none()
                    && mic.is_none()
                    && take.is_none()
                    && v.panel.view == 0
                    && v.lanes.is_none()
                    && let Some(control) = v.control(&e)
                {
                    use monitor::Control;
                    match control {
                        Control::Arm(i) if v.monitor.arm.contains(&i) => {
                            v.monitor.disarm(i);
                            v.notice = if v.monitor.arm.is_empty() {
                                "Mic to new tracks".into()
                            } else {
                                format!("{} inputs / check R numbers", v.monitor.arm.len())
                            };
                        }
                        Control::Arm(i) | Control::Pin(i, _, _) => {
                            let count = m.nodes[i].take_capacity(path)?;
                            let pin = if let Control::Pin(_, ch, _) = control {
                                Some(ch)
                            } else {
                                None
                            };
                            let channel = v.monitor.assign(
                                i,
                                pin,
                                matches!(control, Control::Pin(_, _, true)),
                            )?;
                            v.notice = format!(
                                "{} {} to {} / {count} lanes",
                                if matches!(control, Control::Pin(_, _, true)) {
                                    "Stereo from"
                                } else if pin.is_some() {
                                    "Pinned"
                                } else {
                                    "Input"
                                },
                                channel + 1,
                                i + 1
                            );
                        }
                        Control::ClearArm => {
                            v.monitor.clear_arms();
                            v.notice = "Mic to new tracks".into();
                        }
                        Control::Solo(_) | Control::ClearSolo => {
                            let mut solo = v.monitor.solo.clone();
                            if let Control::Solo(i) = control {
                                if let Some(j) = solo.iter().position(|&r| r == i) {
                                    solo.remove(j);
                                } else {
                                    solo.push(i);
                                }
                            } else {
                                solo.clear();
                            }
                            let mixer = monitor::build(&mut player, path, &m, plugins, &solo)?;
                            let taps = mixer.taps.clone();
                            let faders = mixer.faders.clone();
                            player.replace(ReadAhead::new(Source::Tracks(mixer))?, v.len, pos)?;
                            v.taps = taps;
                            v.faders = faders;
                            v.notice = if solo.is_empty() {
                                "Master".into()
                            } else {
                                format!("Solo {} / Ctrl+Shift+J clear", solo.len())
                            };
                            v.monitor.solo = solo;
                        }
                    }
                    if let Control::Solo(i) | Control::Arm(i) | Control::Pin(i, _, _) = control {
                        v.timeline.selected = Some((i, 0));
                        v.selection.clear();
                        v.insert_here = None;
                    }
                    return Ok(());
                }
                let mut candidate = m.clone();
                let mut selected = v.timeline.selected;
                let mut history = 0;
                let key = match &e {
                    Event::MouseButtonDown {
                        mouse_btn: MouseButton::Left,
                        x,
                        y,
                        ..
                    } if v.panel.view == 0
                        && v.lanes.is_none()
                        && completed.is_none()
                        && *y >= TOP as i32 =>
                    {
                        v.level_button(*x, *y).map(|(i, key)| {
                            selected = Some((i, 0));
                            key
                        })
                    }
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
                let ctrl = matches!(e,Event::KeyDown{keymod,..} if keymod.intersects(sdl2::keyboard::Mod::LCTRLMOD|sdl2::keyboard::Mod::RCTRLMOD));
                let mut focus = v.panel.view;
                let mut proposal = None;
                let mut recorded = false;
                let mut interrupted = false;
                let mut mic_result = None;
                let mut cue_notice = None;
                let mut edit_notice = None;
                let shift = matches!(e,Event::KeyDown{keymod,..} if keymod.intersects(sdl2::keyboard::Mod::LSHIFTMOD|sdl2::keyboard::Mod::RSHIFTMOD));
                let mut lane_view = v.lanes;
                let mut adopt = None;
                if let Some((i, j)) = v.lanes {
                    let count = m.nodes[i].arrangement.lanes.len();
                    let t = |x: i32| scale.time(x.clamp(X as i32, 1000) as usize).min(v.len);
                    match e {
                        Event::MouseButtonDown {
                            mouse_btn: MouseButton::Left,
                            x,
                            y,
                            ..
                        } if (192..572).contains(&y) => {
                            let lane =
                                j / (VISIBLE - 1) * (VISIBLE - 1) + (y as usize - TOP) / ROW - 1;
                            if lane < count {
                                v.lanes = Some((i, lane));
                                if x >= X as i32 {
                                    v.swipe = Some((t(x), t(x)));
                                }
                            }
                            return Ok(());
                        }
                        Event::MouseMotion { x, .. } => {
                            if let Some((_, b)) = &mut v.swipe {
                                *b = t(x);
                            }
                            return Ok(());
                        }
                        Event::MouseButtonUp {
                            mouse_btn: MouseButton::Left,
                            x,
                            ..
                        } if v.swipe.is_some() => {
                            let (a, _) = v.swipe.take().unwrap();
                            let b = t(x);
                            if a == b {
                                return Ok(());
                            }
                            adopt = Some((i, j, Some((a.min(b), a.max(b)))));
                        }
                        _ => match key {
                            Some(Keycode::O | Keycode::T) => {
                                v.lanes = None;
                                v.swipe = None;
                                v.notice = "Tracks".into();
                                return Ok(());
                            }
                            Some(k @ (Keycode::Up | Keycode::Down)) => {
                                v.swipe = None;
                                v.lanes = Some((
                                    i,
                                    if k == Keycode::Up {
                                        j.saturating_sub(1)
                                    } else {
                                        (j + 1).min(count - 1)
                                    },
                                ));
                                return Ok(());
                            }
                            Some(Keycode::Return) => {
                                adopt = Some((i, j, shift.then_some((v.marks.first, v.marks.last))))
                            }
                            Some(
                                Keycode::Z
                                | Keycode::Y
                                | Keycode::Space
                                | Keycode::Home
                                | Keycode::S
                                | Keycode::E
                                | Keycode::F5
                                | Keycode::F6
                                | Keycode::Left
                                | Keycode::Right
                                | Keycode::Minus
                                | Keycode::Equals
                                | Keycode::Plus
                                | Keycode::Comma
                                | Keycode::Period,
                            ) => {}
                            _ => return Ok(()),
                        },
                    }
                }
                match key {
                    _ if released.is_some() => {
                        let (i, value) = released.unwrap();
                        candidate.nodes[i].level = value;
                        edit_notice = Some(format!("Level {}   {value:.2} / Z undo", i + 1));
                    }
                    _ if completed.is_some() => {
                        let pass = completed.take().unwrap();
                        candidate.nodes[pass.row].trim = pass.commit(pos, v.len)?;
                        edit_notice =
                            Some(format!("Trim pass / {} points / Z undo", pass.points.len()));
                    }
                    _ if adopt.is_some() => {
                        let (i, j, range) = adopt.unwrap();
                        candidate.use_lane(path, i, j, range)?;
                        selected = Some((i, 0));
                        edit_notice = Some(format!("Lane {} to comp / Z undo", j + 1));
                    }
                    _ if mic.is_some() => {
                        v.recording = false;
                        let (i, lost, meter, applied) =
                            mic.take()
                                .unwrap()
                                .finish(&mut player, v.len, &mut candidate, path)?;
                        selected = Some((i, 0));
                        focus = 0;
                        interrupted = lost;
                        mic_result = Some(if !applied {
                            "Take in lanes / O to comp".to_owned()
                        } else if meter.full_scale > 0 {
                            format!("CLIP / {} frames / S save", meter.full_scale)
                        } else if meter.peak < 0.0001 {
                            "Quiet take / Check microphone".to_owned()
                        } else {
                            format!("Mic peak {:.1} dBFS / S save", 20. * meter.peak.log10())
                        });
                        recorded = true;
                    }
                    Some(k @ (Keycode::T | Keycode::L)) if ctrl && focus == 0 && take.is_none() => {
                        ensure!(
                            player.playing && !v.bar.looping && player.pending.is_none(),
                            "Play without loop before writing"
                        );
                        let i = selected.context("Select track")?.0;
                        let latch = k == Keycode::L;
                        player.automating = true;
                        player
                            .reader
                            .range(player.next, player.horizon(), player.chunk(), None)?;
                        writing = Some(write::Pass::begin(
                            i,
                            pos.min(v.len - 1),
                            &m.nodes[i].trim,
                            latch,
                            v.taps[i].clone(),
                        ));
                        v.notice = if latch {
                            "Latch / Move mouse / Space stop"
                        } else {
                            "Touch / Move mouse / Click end"
                        }
                        .into();
                        return Ok(());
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
                    Some(Keycode::I) if ctrl && focus == 0 && take.is_none() => {
                        ensure!(
                            !player.playing && player.preview.is_none(),
                            "Stop playback first"
                        );
                        let c = microphone::Check::open(&sdl, &v.monitor.sources())?;
                        v.inputs = c.inputs;
                        v.mic_level = Default::default();
                        v.checking = true;
                        check = Some(c);
                        v.notice = "Input check   R start   Esc stop".into();
                        return Ok(());
                    }
                    Some(Keycode::R | Keycode::J) if ctrl && take.is_none() => {
                        bail!("Select a row in Tracks first");
                    }
                    Some(Keycode::R) if take.is_none() => {
                        mic = Some(microphone::Mic::begin(
                            &sdl,
                            path,
                            &m,
                            &v.monitor.sources(),
                            &mut player,
                            shift.then_some(v.marks),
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
                        if player.cycle.is_some() || candidate.nodes.len() > m.nodes.len() {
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
                    Some(Keycode::O) if focus == 0 => {
                        let i = selected.context("Select comp row")?.0;
                        if shift {
                            let group = m.nodes[i]
                                .arrangement
                                .take_group
                                .context("Select loop recording")?;
                            candidate.choose_take(i)?;
                            for (j, n) in m.nodes.iter().enumerate() {
                                if j != i && n.arrangement.take_group == Some(group) {
                                    candidate.add_lane(path, i, j)?;
                                }
                            }
                            ensure!(
                                !candidate.nodes[i].arrangement.lanes.is_empty(),
                                "No alternate passes"
                            );
                            lane_view = Some((i, 0));
                        } else {
                            ensure!(
                                !m.nodes[i].arrangement.lanes.is_empty(),
                                "Use F2 and Shift+F3 to add lanes"
                            );
                            v.lanes = Some((i, 0));
                            v.notice = "Fixed lanes / Swipe to comp".into();
                            return Ok(());
                        }
                    }
                    Some(Keycode::F) if ctrl && focus == 0 => {
                        let i = selected.context("Select audio row")?.0;
                        let on = m.nodes[i].arrangement.follow.is_none();
                        candidate.follow(path, i, on)?;
                        edit_notice = Some(
                            if on {
                                "Tempo follow on"
                            } else {
                                "Tempo follow off"
                            }
                            .to_owned(),
                        );
                    }
                    Some(Keycode::T) if shift && focus == 0 => {
                        candidate.choose_take(selected.context("Select a take")?.0)?;
                    }
                    Some(k @ (Keycode::A | Keycode::Q)) if focus == 0 && ctrl => {
                        let row = if k == Keycode::Q {
                            Some(selected.context("Select a track")?.0)
                        } else {
                            None
                        };
                        v.selection.clear();
                        for (i, clips) in v.timeline.clips.iter().enumerate() {
                            if row.is_some_and(|r| r != i)
                                || v.bases[i].is_none()
                                || m.nodes[i].arrangement.frozen.is_some()
                            {
                                continue;
                            }
                            for (j, c) in clips.iter().enumerate() {
                                if !shift || (c.start < v.marks.last && c.end() > v.marks.first) {
                                    v.selection.insert((i, j));
                                }
                            }
                        }
                        v.notice = format!("{} marked / Shift+Q clear", v.selection.len());
                        return Ok(());
                    }
                    Some(Keycode::A) if focus == 0 => {
                        let i = selected.context("Select an audio row")?.0;
                        m.nodes[i].asset()?;
                        v.insert_here = (v.insert_here != Some(i)).then_some(i);
                        v.notice = if v.insert_here.is_some() {
                            "Drop WAV to insert / A cancel"
                        } else {
                            "Drop to new track"
                        }
                        .into();
                        return Ok(());
                    }
                    Some(k @ (Keycode::Semicolon | Keycode::Quote)) if focus == 0 => {
                        ensure!(!player.playing, "Pause for pitch or stretch");
                        let (i, j) = selected.context("Select one audio clip")?;
                        let frames = m.nodes[i]
                            .clips(path)?
                            .get(j)
                            .context("Select one clip")?
                            .frames;
                        let up = k == Keycode::Quote;
                        let (duration, pitch) = if shift {
                            (
                                if up {
                                    frames * 11 / 10
                                } else {
                                    frames * 9 / 10
                                },
                                0.,
                            )
                        } else {
                            (frames, if up { 1. } else { -1. })
                        };
                        candidate.stretch(path, i, j, duration, pitch)?;
                    }
                    Some(Keycode::F1) if focus == 0 => {
                        ensure!(!player.playing, "Pause to freeze or thaw");
                        let i = selected.context("Select track")?.0;
                        if m.nodes[i].arrangement.frozen.is_some() {
                            candidate.thaw(path, i)?;
                        } else {
                            candidate.freeze(path, i, plugins)?;
                        }
                        selected = Some((i, 0));
                    }
                    Some(Keycode::F2) if focus == 0 => {
                        let i = selected.context("Select comp destination")?.0;
                        m.nodes[i].asset()?;
                        comp_target = Some(m.nodes[i].id.clone());
                        v.notice = format!("Comp to {} / F3 apply", short(&m.nodes[i].id, 16));
                        return Ok(());
                    }
                    Some(Keycode::F3) if focus == 0 => {
                        let id = comp_target.as_ref().context("Choose destination with F2")?;
                        let target = m
                            .nodes
                            .iter()
                            .position(|n| n.id == *id)
                            .context("Missing comp destination")?;
                        let source = selected.context("Select source take")?.0;
                        if shift {
                            candidate.add_lane(path, target, source)?;
                            lane_view =
                                Some((target, candidate.nodes[target].arrangement.lanes.len() - 1));
                        } else {
                            candidate.comp(path, target, source, v.marks.first, v.marks.last)?;
                        }
                        let j = candidate.nodes[target]
                            .clips(path)?
                            .iter()
                            .position(|c| c.start == v.marks.first)
                            .unwrap_or(0);
                        selected = Some((target, j));
                    }
                    Some(Keycode::J) if focus == 0 && shift => {
                        ensure!(!player.playing, "Pause to glue");
                        let &(i, first) =
                            v.selection.first().context("Mark adjacent clips with Q")?;
                        let &(last_row, last) = v.selection.last().unwrap();
                        ensure!(
                            last_row == i && last + 1 - first == v.selection.len(),
                            "Mark adjacent clips on one track"
                        );
                        candidate.glue(path, i, first, last)?;
                        selected = Some((i, first));
                    }
                    Some(Keycode::Q) if focus == 0 && shift => {
                        v.selection.clear();
                        v.notice = "Selection cleared".into();
                        return Ok(());
                    }
                    Some(Keycode::Q) if focus == 0 => {
                        let (i, j) = selected.context("Select an item")?;
                        let base = m.nodes[i].asset()?;
                        ensure!(j < v.timeline.clips[i].len(), "Select an item");
                        if alt {
                            let asset = v.timeline.clips[i][j].asset.unwrap_or(base);
                            v.selection.clear();
                            for (r, clips) in v.timeline.clips.iter().enumerate() {
                                for (slot, c) in clips.iter().enumerate() {
                                    if c.asset.or(v.bases[r]) == Some(asset) {
                                        v.selection.insert((r, slot));
                                    }
                                }
                            }
                        } else if !v.selection.insert((i, j)) {
                            v.selection.remove(&(i, j));
                        }
                        v.notice = format!("{} marked / Shift+Q clear", v.selection.len());
                        return Ok(());
                    }
                    Some(k)
                        if focus == 0
                            && (matches!(k, Keycode::U | Keycode::V)
                                || (shift
                                    && matches!(
                                        k,
                                        Keycode::Left | Keycode::Right | Keycode::D
                                    ))
                                || (!shift
                                    && !v.selection.is_empty()
                                    && matches!(k, Keycode::Delete | Keycode::Backspace))) =>
                    {
                        let group: Vec<_> = if v.selection.is_empty() {
                            vec![selected.context("Select an item")?]
                        } else {
                            v.selection.iter().copied().collect()
                        };
                        let (op, amount) = match k {
                            Keycode::U => ("mute", "toggle".to_string()),
                            Keycode::V => ("reverse", String::new()),
                            Keycode::Left => ("move", "-480".to_string()),
                            Keycode::Right => ("move", "480".to_string()),
                            Keycode::D => {
                                ensure!(
                                    group.iter().all(|&(i, j)| j < v.timeline.clips[i].len()),
                                    "Select audio clips"
                                );
                                let a = group
                                    .iter()
                                    .map(|&(i, j)| v.timeline.clips[i][j].start)
                                    .min()
                                    .unwrap();
                                let b = group
                                    .iter()
                                    .map(|&(i, j)| v.timeline.clips[i][j].end())
                                    .max()
                                    .unwrap();
                                ("copy", (b - a).to_string())
                            }
                            _ => ("delete", String::new()),
                        };
                        candidate.items(path, &group, op, &amount)?;
                    }
                    Some(k @ (Keycode::P | Keycode::F4 | Keycode::T)) => {
                        v.insert_here = None;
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
                    Some(
                        k @ (Keycode::Home | Keycode::End | Keycode::PageUp | Keycode::PageDown),
                    ) if ctrl && focus == 0 && v.lanes.is_none() => {
                        let last = v.labels.len() - 1;
                        let current = selected.map_or(v.top, |(i, _)| i);
                        let i = match k {
                            Keycode::Home => 0,
                            Keycode::End => last,
                            Keycode::PageUp => current.saturating_sub(VISIBLE),
                            _ => (current + VISIBLE).min(last),
                        };
                        v.select_row(i);
                        return Ok(());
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
                    Some(Keycode::H) if focus == 0 => {
                        let i = selected.context("Select a bus")?.0;
                        ensure!(
                            matches!(m.nodes[i].source, crate::mix::Source::Bus),
                            "Select a bus"
                        );
                        send_target = Some(m.nodes[i].id.clone());
                        v.notice = format!("To {} / select source + W", short(&m.nodes[i].id, 12));
                        return Ok(());
                    }
                    Some(k @ (Keycode::W | Keycode::Up | Keycode::Down))
                        if focus == 0 && (k == Keycode::W || (shift && !alt)) =>
                    {
                        let i = selected.context("Select source track")?.0;
                        let id = &m.nodes[i].id;
                        let dest = send_target.as_ref().context("Choose bus with H")?;
                        let send = m.nodes[i].sends.iter().find(|s| s.to == *dest);
                        if k == Keycode::W {
                            if shift {
                                candidate.route(&["send", id, dest, "remove"])?;
                            } else if let Some(send) = send {
                                candidate.route(&[
                                    "tap",
                                    id,
                                    dest,
                                    if send.pre { "post" } else { "pre" },
                                ])?;
                            } else {
                                candidate.route(&["send", id, dest, "0.25"])?;
                            }
                        } else {
                            let level = send.context("Create send with W")?.level;
                            let level =
                                (level + if k == Keycode::Up { 0.05 } else { -0.05 }).clamp(0., 4.);
                            candidate.route(&["send", id, dest, &level.to_string()])?;
                        }
                        edit_notice = Some(
                            match candidate.nodes[i].sends.iter().find(|s| s.to == *dest) {
                                Some(send) => format!(
                                    "{} > {}  {} {:.2}",
                                    short(id, 9),
                                    short(dest, 9),
                                    if send.pre { "PRE" } else { "POST" },
                                    send.level
                                ),
                                None => "Send removed / Z undo".to_string(),
                            },
                        );
                    }
                    Some(Keycode::F11) if focus == 0 => {
                        let i = selected.context("Select a track for the new bus")?.0;
                        let id = &m.nodes[i].id;
                        let name = (1..=crate::mix::MAX_NODES)
                            .map(|k| format!("Bus-{k}"))
                            .find(|s| m.nodes.iter().all(|n| n.id != *s))
                            .context("No free bus name")?;
                        if shift {
                            candidate.route(&["aux", &name, id, "0.25"])?;
                            edit_notice = Some(format!("{} POST 0.25 / W toggle", name));
                            send_target = Some(name);
                        } else {
                            candidate.route(&["bus", &name, id])?;
                            selected = Some((candidate.nodes.len() - 1, 0));
                        }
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
                        if candidate
                            .nodes
                            .iter()
                            .any(|n| n.arrangement.follow.is_some())
                        {
                            ensure!(!player.playing, "Pause to render tempo change");
                            candidate.conform(path)?;
                        }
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
                    Some(k @ (Keycode::Up | Keycode::Down)) if ctrl && focus == 0 => {
                        let i = selected.context("Select track to write trim")?.0;
                        let at = pos.min(v.len.saturating_sub(1));
                        let value = crate::automation::write_trim(
                            &mut candidate.nodes[i].trim,
                            at,
                            if k == Keycode::Up { 0.05 } else { -0.05 },
                        )?;
                        edit_notice = Some(format!("Trim {value:.2} at {at} / Z undo"));
                    }
                    Some(k @ (Keycode::Up | Keycode::Down)) => {
                        let i = selected.context("select a track")?.0;
                        let gain = &mut candidate.nodes[i].level;
                        *gain = (*gain + if k == Keycode::Up { 0.05 } else { -0.05 }).clamp(0., 4.);
                    }
                    _ => match &e {
                        Event::DropFile { filename, .. } => {
                            let bank = crate::midi::soundfont::accepts(Path::new(filename));
                            if player.playing && !bank {
                                player.toggle()?;
                            }
                            if bank {
                                ensure!(focus == 4, "Drop SF2, SF3 or SFZ in Piano");
                                let (i, part) = monitor::prepare(&mut player, || {
                                    v.panel.roll.attach(filename)
                                })?;
                                candidate.nodes[i].source = crate::mix::Source::Midi(part);
                                selected = Some((i, 0));
                                edit_notice = Some("Bank / V builtin / Z undo".into());
                            } else if Path::new(filename)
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
                            } else if let Some(i) = v.insert_here.filter(|_| focus == 0) {
                                let frame = v.bar.grid.quantize(pos).min(v.len);
                                candidate.place_audio(
                                    path,
                                    i,
                                    Path::new(filename),
                                    frame,
                                    "insert",
                                )?;
                                let j = candidate.nodes[i]
                                    .clips(path)?
                                    .iter()
                                    .position(|c| c.start == frame)
                                    .unwrap_or(0);
                                selected = Some((i, j));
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
                let mixer = monitor::build(
                    &mut player,
                    path,
                    &candidate,
                    plugins,
                    &v.targets(&candidate).solo,
                )?;
                let mut next = View::load(&candidate, path, &mixer, Some(&v), plugins)?;
                next.lanes = lane_view.and_then(|(i, j)| {
                    candidate
                        .nodes
                        .get(i)?
                        .arrangement
                        .lanes
                        .len()
                        .checked_sub(1)
                        .map(|last| (i, j.min(last)))
                });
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
                }
                if recorded && let Some((i, _)) = next.timeline.selected {
                    next.top = next.top.clamp((i + 1).saturating_sub(VISIBLE), i);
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
                v.notice =
                    if let Some(summary) = edit_notice.or(mic_result).filter(|_| !interrupted) {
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
                if let Some((i, _)) = released {
                    v.reset_gain(&player, i, m.nodes[i].level);
                }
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
        // SDL wakes immediately on input. Never sleep through queue priming,
        // previews, waveform completion or any live transport work.
        if !repaint
            && !player.playing
            && player.preview.is_none()
            && player.pending.is_none()
            && !v.screen
            && check.is_none()
            && !waveforms.busy()
            && take.is_none()
            && mic.is_none()
            && writing.is_none()
            && drag.is_none()
            && (player.next == player.horizon() || player.buffered() >= player.chunk() * 3)
        {
            wake = events.wait_event_timeout(200);
        } else {
            thread::sleep(Duration::from_millis(if take.is_some() { 2 } else { 8 }));
        }
    }
}
