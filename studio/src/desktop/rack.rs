//! FX page. Display order refers to the mix, never the graph's execution order.
mod lane;
use super::{Panel, short};
use crate::{
    host::{COMP, EQ},
    insert::{self, Chain, Control, Insert},
    mix::{Mix, Source},
    playback::Player,
};
use anyhow::{Context, Result};
use sdl2::{audio::AudioDevice, event::Event, keyboard::Keycode, mouse::MouseButton};
use std::{path::Path, sync::Arc};
use volund::{
    dsp::{Compressor, Filter},
    view::{
        at,
        sheet::{FAINT, HINT, INK, MARKS, NAME, SOFT, Sheet, Side, UNIT},
    },
};

#[derive(Default, Clone)]
pub struct Rack {
    pub slots: Vec<Chain>,
    slot: usize,
    moving: bool,
    pub span: usize,
    lane: Option<&'static str>,
    drawing: Option<(Option<usize>, crate::automation::Point)>,
    destination: Option<usize>,
    tracks: Vec<usize>,
    selected: usize,
    top: usize,
    focus: usize,
    side: Vec<Option<String>>,
    bus: Vec<bool>,
    choices: Vec<Insert>,
}
#[derive(Default, Clone)]
pub struct History {
    drag: Option<(usize, usize, Chain)>,
    undo: Vec<Arc<(usize, usize, Chain)>>,
    redo: Vec<Arc<(usize, usize, Chain)>>,
}
const LEFT: f32 = 691.;
const RIGHT: f32 = 981.;
const Y: i32 = 190;
const STEP: i32 = 62;
fn log(k: &Control) -> bool {
    matches!(k.key, "frequency" | "q" | "attack" | "release" | "tone")
}
fn scale(k: &Control, v: f32) -> f32 {
    if log(k) {
        (v / k.min).ln() / (k.max / k.min).ln()
    } else {
        (v - k.min) / (k.max - k.min)
    }
}
fn value(k: &Control, x: f32) -> f32 {
    let t = x.clamp(0., 1.);
    let n = if log(k) {
        k.min * (k.max / k.min).powf(t)
    } else {
        k.min + t * (k.max - k.min)
    };
    let f = match k.key {
        "frequency" | "tone" => 1.,
        "q" => 100.,
        _ => 10.,
    };
    ((n * f).round() / f).clamp(k.min, k.max)
}
fn label(id: &str) -> &'static str {
    match id {
        COMP => "Compressor",
        EQ => "EQ",
        crate::host::BLADE => "First Blade",
        crate::host::PRODUCT => "Gain",
        crate::host::LATE => "Late",
        crate::host::DUCK => "Duck",
        _ => "Original",
    }
}
impl Rack {
    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        if !(224..664).contains(&x) || !(146..216).contains(&y) {
            return None;
        }
        let n = self.slots[self.selected].cells.len();
        let i = ((x - 224) / 110) as usize + if n > 4 && y >= 182 { 4 } else { 0 };
        (i < n).then_some(i)
    }
    pub fn cancel_drag(&mut self) {
        self.drawing = None;
        self.moving = false;
        self.destination = None;
    }

    pub fn new(m: &Mix) -> Self {
        let tracks: Vec<_> = (0..m.nodes.len()).collect();
        let selected = tracks
            .iter()
            .copied()
            .find(|&i| m.nodes[i].insert.is_some())
            .unwrap_or(tracks[0]);
        Self {
            slots: m.nodes.iter().map(|n| n.chain()).collect(),
            selected,
            bus: m
                .nodes
                .iter()
                .map(|n| matches!(n.source, Source::Bus))
                .collect(),
            side: m.nodes.iter().map(|n| n.sidechain.clone()).collect(),
            tracks,
            ..Default::default()
        }
    }
    pub fn discover(&mut self, paths: &[&str]) -> Result<()> {
        for path in paths {
            let device = Insert::from_path(Path::new(path))?;
            if matches!(device.product.as_str(), COMP | EQ) {
                self.choices.push(device);
            }
        }
        Ok(())
    }
    pub fn selected_row(&self) -> usize {
        self.selected
    }
    pub fn select(&mut self, panel: &[super::Row], name: &str) -> Result<()> {
        let (name, slot) = name.split_once(':').unwrap_or((name, "1"));
        let (slot, target) = slot
            .split_once(':')
            .map_or((slot, None), |(v, k)| (v, Some(k)));
        let pos = self
            .tracks
            .iter()
            .position(|&i| panel[i + 1].id == name)
            .context("unknown FX track")?;
        self.selected = self.tracks[pos];
        self.slot = slot
            .parse::<usize>()?
            .checked_sub(1)
            .context("invalid slot")?;
        anyhow::ensure!(
            self.slot < self.slots[self.selected].cells.len(),
            "invalid slot"
        );
        self.top = pos.saturating_sub(6);
        if let Some(k) = target {
            self.choose_lane(k)?;
        }
        Ok(())
    }
    pub fn apply(&self, m: &Mix, levels: &[f32]) -> Mix {
        let mut copy = m.clone();
        for ((n, g), slot) in copy.nodes.iter_mut().zip(levels).zip(&self.slots) {
            n.level = *g;
            n.set_chain(slot);
        }
        copy
    }

    pub fn draw(&self, to: &mut Sheet, p: &Panel) {
        to.text("TRACK / BUS", at(24., 113.), MARKS, SOFT, Side::Left);
        for (r, &i) in self.tracks.iter().skip(self.top).take(7).enumerate() {
            let y = 149. + r as f32 * 57.;
            if self.selected == i {
                to.line(at(10., y - 16.), at(10., y + 22.), 3., INK);
            }
            to.text(
                &short(&p.rows[i + 1].id, 17),
                at(24., y),
                NAME,
                if self.selected == i { INK } else { SOFT },
                Side::Left,
            );
            let kind = self.slots[i].cells[0]
                .as_ref()
                .map_or("Original", |s| label(&s.product));
            let count = self.slots[i].cells.len();
            let summary = if self.bus[i] {
                if self.slots[i].cells[0].is_none() {
                    "Bus   /   Empty".into()
                } else {
                    format!("Bus   /   {count} FX")
                }
            } else if count == 1 {
                kind.into()
            } else {
                format!("{count} inserts")
            };
            to.text(&summary, at(24., y + 18.), UNIT, SOFT, Side::Left);
        }
        to.line(at(198., 78.), at(198., 572.), 1., HINT);
        let chain = &self.slots[self.selected].cells;
        let insert = chain[self.slot].as_ref();
        for (i, item) in chain.iter().enumerate() {
            let x = 224. + (i % 4) as f32 * 110.;
            let y = if chain.len() <= 4 {
                188.
            } else {
                170. + (i / 4) as f32 * 30.
            };
            let name = match item.as_ref().map(|v| v.product.as_str()) {
                Some(COMP) => "Comp",
                Some(id) => label(id),
                None if self.bus[self.selected] => "Empty",
                None => "Original",
            };
            let off = self.slots[self.selected].bypassed(i);
            to.text(
                &format!("{}  {}{}", i + 1, name, if off { " / off" } else { "" }),
                at(x, y),
                NAME,
                if i == self.slot { INK } else { SOFT },
                Side::Left,
            );
            if self.moving && self.destination == Some(i) && i != self.slot {
                let line = if i < self.slot { x - 6. } else { x + 100. };
                to.line(at(line, y - 15.), at(line, y + 10.), 3., INK);
            }
            if i == self.slot {
                to.line(at(x, y + 9.), at(x + 86., y + 9.), 2., INK);
            }
        }
        for (name, x) in [
            ("+ Comp", 551.),
            ("+ EQ", 637.),
            ("<", 705.),
            (">", 747.),
            ("Remove", 784.),
        ] {
            to.text(name, at(x, 116.), NAME, SOFT, Side::Left);
        }
        let active = insert.map_or("", |v| v.product.as_str());
        for (n, id) in ["", COMP, EQ].iter().enumerate() {
            let x = 224. + n as f32 * 128.;
            let enabled = id.is_empty() || self.choices.iter().any(|v| v.product == *id);
            to.text(
                if id.is_empty() && self.bus[self.selected] {
                    "Clear bus FX"
                } else {
                    label(id)
                },
                at(x, 116.),
                NAME,
                if *id == active {
                    INK
                } else if enabled || !p.live {
                    SOFT
                } else {
                    HINT
                },
                Side::Left,
            );
            if *id == active {
                to.line(
                    at(x, 130.),
                    at(x + if *id == EQ { 28. } else { 92. }, 130.),
                    2.,
                    INK,
                );
            }
        }
        let source = if self.slot == 0 {
            self.side[self.selected].as_deref().unwrap_or("Main")
        } else {
            "Main"
        };
        to.text(
            &format!("Key   /   {}", short(source, 9)),
            at(982., 116.),
            UNIT,
            SOFT,
            Side::Right,
        );
        to.line(at(222., 145.), at(982., 145.), 1., HINT);
        if self.lane.is_some() {
            self.draw_lane(to);
        } else if let Some(ins) = insert {
            let controls = insert::controls(&ins.product).unwrap();

            for (i, k) in controls.iter().enumerate() {
                let v = ins.values[k.key];
                let y = (Y + i as i32 * STEP) as f32;
                let color = if i == self.focus { INK } else { SOFT };
                let title = match k.key {
                    "q" => "Q",
                    k => k,
                };
                to.text(title, at(LEFT, y - 4.), NAME, color, Side::Left);
                if ins.automation.contains_key(k.key) {
                    to.text("AUTO", at(805., y - 4.), MARKS, INK, Side::Left);
                }
                let readout = match k.key {
                    "ratio" => format!("{v:.1} : 1"),
                    "q" => format!("{v:.2}"),
                    "frequency" | "tone" => format!("{v:.0} Hz"),
                    _ => format!("{v:.1} {}", k.unit),
                };
                to.text(&readout, at(RIGHT, y - 4.), NAME, INK, Side::Right);
                let x = LEFT + (RIGHT - LEFT) * scale(k, v);
                to.line(at(LEFT, y + 14.), at(RIGHT, y + 14.), 3., HINT);
                to.line(at(LEFT, y + 14.), at(x, y + 14.), 3., color);
                to.line(at(x, y + 6.), at(x, y + 22.), 6., INK);
            }
            if matches!(active, EQ | COMP) {
                curve(to, ins);
            }
        } else {
            to.text(
                "Choose Compressor or EQ above to insert an effect.",
                at(224., 240.),
                NAME,
                SOFT,
                Side::Left,
            );
            to.text(
                "Supply the trusted CLAP files when opening the studio.",
                at(224., 268.),
                UNIT,
                SOFT,
                Side::Left,
            );
        }
        if !self.bus[self.selected] || insert.is_some() {
            let off = self.slots[self.selected].bypassed(self.slot);
            to.text(
                if off { "Bypass   ON" } else { "Bypass   OFF" },
                at(224., 552.),
                NAME,
                if off { INK } else { SOFT },
                Side::Left,
            );
        }
        self.lane_buttons(to);
        if self.lane.is_some() {
            to.text("Click to add    Drag to move    Right-click to delete    Up / down select FX parameter    Z / Y undo / redo    S save",at(24.,601.),UNIT,SOFT,Side::Left);
            return;
        }
        to.line(at(0., 572.), at(1024., 572.), 1., HINT);
        to.text("Drag slots to reorder    Double-click to reset    Arrows to adjust    Z / Y undo / redo    S save copy",at(24.,601.),UNIT,SOFT,Side::Left);
    }
}

fn curve(to: &mut Sheet, s: &Insert) {
    let eq = s.product == EQ;
    let v = &s.values;
    let mut f: [Filter; 3] = Default::default();
    let mut compressor = Compressor::default();
    if eq {
        f[0].low_shelf(120., 0.707, v["low"]);
        f[1].bell(v["frequency"], v["q"], v["mid"]);
        f[2].high_shelf(8000., 0.707, v["high"]);
    } else {
        compressor.set(v["threshold"], v["ratio"], v["knee"]);
    }
    let x = |t: f32| 262. + 382. * t;
    let y = |t: f32| 460. - 230. * t.clamp(0., 1.);
    for i in 0..=4 {
        let t = i as f32 / 4.;
        let db = if eq { -24. + 48. * t } else { -60. + 60. * t };
        to.text(
            &format!("{db:.0}"),
            at(251., y(t) + 4.),
            MARKS,
            SOFT,
            Side::Right,
        );
        to.line(
            at(x(0.), y(t)),
            at(x(1.), y(t)),
            1.,
            if db == 0. { SOFT } else { HINT },
        );
    }
    let ticks = if eq {
        ["20", "100", "500", "2k", "10k", "20k"]
    } else {
        ["-60", "-48", "-36", "-24", "-12", "0"]
    };
    for (i, name) in ticks.into_iter().enumerate() {
        let t = if eq {
            ([1f32, 5., 25., 100., 500., 1000.][i]).log10() / 3.
        } else {
            i as f32 / 5.
        };
        to.line(at(x(t), 230.), at(x(t), 460.), 1., FAINT);
        to.text(name, at(x(t) - 6., 480.), MARKS, SOFT, Side::Left);
    }
    if !eq {
        to.line(at(x(0.), y(0.)), at(x(1.), y(1.)), 1., SOFT);
    }
    let mut last = None;
    for i in 0..=382 {
        let t = i as f32 / 382.;
        let result = if eq {
            let hz = 20. * 1000f32.powf(t);
            let gain: f32 = f.iter().map(|b| b.response(hz)).product();
            0.5 + 20. * gain.log10() / 48.
        } else {
            let input = t * 60. - 60.;
            t + (v["makeup"] - compressor.curve(input)) / 60.
        };
        let next = at(x(t), y(result));
        if let Some(previous) = last {
            to.line(previous, next, 2., INK);
        }
        last = Some(next);
    }
    to.text(
        if eq {
            "Frequency (Hz)   /   Gain (dB)"
        } else {
            "Input (dB)   /   Output (dB)"
        },
        at(262., 516.),
        UNIT,
        SOFT,
        Side::Left,
    );
}

impl History {
    pub fn adjusting(&self) -> bool {
        self.drag.is_some()
    }
    pub fn idle_motion(&self, e: &Event, r: &Rack) -> bool {
        if r.moving || r.drawing.is_some() {
            return false;
        }
        self.drag.is_none() && matches!(e, Event::MouseMotion { .. })
    }

    fn finish(&mut self, r: &Rack) {
        if let Some((row, _, before)) = self.drag.take()
            && r.slots[row] != before
        {
            self.undo.push(Arc::new((row, r.slot, before)));
            self.redo.clear();
        }
    }
    pub fn handle(&mut self, e: &Event, r: &mut Rack) -> Result<bool> {
        let row = r.selected;
        if r.moving {
            match *e {
                Event::MouseMotion { x, y, .. } => {
                    r.destination = r.hit(x, y);
                    return Ok(true);
                }
                Event::MouseButtonUp {
                    mouse_btn: MouseButton::Left,
                    x,
                    y,
                    ..
                } => {
                    r.cancel_drag();
                    if let Some(to) = r.hit(x, y)
                        && to != r.slot
                    {
                        let mut next = r.slots[row].clone();
                        next.move_to(r.slot, to);
                        next.validate(r.side[row].is_some())?;
                        self.undo.push(Arc::new((
                            row,
                            r.slot,
                            std::mem::replace(&mut r.slots[row], next),
                        )));
                        self.redo.clear();
                        r.slot = to;
                    }
                    return Ok(true);
                }
                Event::KeyDown {
                    keycode: Some(Keycode::Escape),
                    ..
                } => {
                    r.cancel_drag();
                    return Ok(true);
                }
                Event::Window {
                    win_event: sdl2::event::WindowEvent::FocusLost,
                    ..
                }
                | Event::MouseButtonDown { .. }
                | Event::KeyDown { .. } => r.cancel_drag(),
                _ => {}
            }
        }
        if matches!(
            e,
            Event::MouseButtonDown { .. }
                | Event::KeyDown { .. }
                | Event::MouseButtonUp { .. }
                | Event::Window {
                    win_event: sdl2::event::WindowEvent::FocusLost,
                    ..
                }
        ) {
            self.finish(r);
        }
        match e {
            Event::KeyDown {
                keycode: Some(Keycode::Escape),
                ..
            } => {}
            Event::MouseButtonDown { .. }
            | Event::KeyDown { .. }
            | Event::Window {
                win_event: sdl2::event::WindowEvent::FocusLost,
                ..
            } => r.drawing = None,
            _ => {}
        }
        if self.lane_event(r, e)? {
            return Ok(true);
        }
        match *e {
            Event::MouseWheel { y, .. } => {
                r.top = r
                    .top
                    .saturating_add_signed(-(y as isize))
                    .min(r.tracks.len().saturating_sub(7));
            }
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x,
                y,
                clicks,
                ..
            } if y >= 78 => {
                if (0..198).contains(&x) && (120..519).contains(&y) {
                    if let Some(&i) = r.tracks.get(r.top + ((y - 120) / 57) as usize) {
                        r.selected = i;
                        r.slot = 0;
                        r.focus = 0;
                        r.lane = None;
                    }
                } else if (215..346).contains(&x) && (525..571).contains(&y) {
                    let mut next = r.slots[row].clone();
                    next.bypass(r.slot, !next.bypassed(r.slot), r.bus[row])?;
                    self.undo.push(Arc::new((
                        row,
                        r.slot,
                        std::mem::replace(&mut r.slots[row], next),
                    )));
                    self.redo.clear();
                } else if let Some(i) = r.hit(x, y) {
                    r.slot = i;
                    r.focus = 0;
                    r.lane = None;
                    r.moving = r.slots[row].cells.len() > 1;
                    r.destination = Some(i);
                } else if (224..857).contains(&x) && y <= 145 {
                    let mut next = r.slots[row].clone();
                    let mut slot = r.slot;
                    let mut cells = next.cells.len();
                    match x {
                        224..=351 => {
                            next.bypass_original = false;
                            if r.bus[row] {
                                next.cells = vec![None];
                            } else {
                                next.cells[0] = None;
                            }
                            slot = 0;
                        }
                        352..=687 => {
                            let product = if x < 480 || (551..637).contains(&x) {
                                COMP
                            } else {
                                EQ
                            };
                            if x >= 551 && !(r.bus[row] && next.cells[0].is_none()) {
                                anyhow::ensure!(cells < insert::MAX_SLOTS, "Chain full");
                                slot = cells;
                                next.cells.push(None);
                            }
                            if next.cells[slot]
                                .as_ref()
                                .is_none_or(|v| v.product != product)
                            {
                                next.cells[slot] = Some(
                                    r.choices
                                        .iter()
                                        .find(|s| s.product == product)
                                        .context("Supply the CLAP at open")?
                                        .clone(),
                                );
                            }
                        }
                        688..=773 => {
                            let to = if x < 731 {
                                slot.saturating_sub(1)
                            } else {
                                (slot + 1).min(cells - 1)
                            };
                            next.move_to(slot, to);
                            slot = to;
                        }
                        _ => {
                            next.remove(slot);
                            cells = next.cells.len();
                            slot = slot.min(cells - 1);
                        }
                    }
                    if next.cells[0].is_some() {
                        next.bypass_original = false;
                    }
                    next.validate(r.side[row].is_some())?;
                    if next != r.slots[row] {
                        self.undo.push(Arc::new((
                            row,
                            r.slot,
                            std::mem::replace(&mut r.slots[row], next),
                        )));
                        self.redo.clear();
                    }
                    r.slot = slot;
                    r.focus = 0;
                    r.lane = None;
                } else if (LEFT - 10. ..=RIGHT + 10.).contains(&(x as f32))
                    && y >= Y - 21
                    && let Some(s) = &r.slots[row].cells[r.slot]
                {
                    let i = ((y - Y + 21) / STEP) as usize;
                    if let Some(k) = insert::controls(&s.product)?.get(i) {
                        r.focus = i;
                        self.drag = Some((row, i, r.slots[row].clone()));
                        let s = r.slots[row].cells[r.slot].as_mut().unwrap();
                        let v = if clicks > 1 {
                            k.default
                        } else {
                            value(k, (x as f32 - LEFT) / (RIGHT - LEFT))
                        };
                        *s.values.get_mut(k.key).unwrap() = v;
                    }
                }
            }
            Event::MouseMotion { x, .. } => {
                let Some((row, i, _)) = self.drag else {
                    return Ok(false);
                };
                let s = r.slots[row].cells[r.slot].as_mut().unwrap();
                let k = &insert::controls(&s.product)?[i];
                *s.values.get_mut(k.key).unwrap() = value(k, (x as f32 - LEFT) / (RIGHT - LEFT));
            }
            Event::KeyDown {
                keycode: Some(key @ (Keycode::Z | Keycode::Y)),
                repeat: false,
                ..
            } => {
                let (from, to) = if key == Keycode::Z {
                    (&mut self.undo, &mut self.redo)
                } else {
                    (&mut self.redo, &mut self.undo)
                };
                if let Some(entry) = from.pop() {
                    let (i, slot, old) = Arc::unwrap_or_clone(entry);
                    to.push(Arc::new((
                        i,
                        r.slot.min(r.slots[i].cells.len() - 1),
                        std::mem::replace(&mut r.slots[i], old),
                    )));
                    let current = r.lane.filter(|_| r.selected == i && r.slot == slot);
                    r.selected = i;
                    r.slot = slot;
                    r.focus = 0;
                    r.lane = None;
                    if let Some(key) = current {
                        let _ = r.choose_lane(key);
                    }
                    let pos = r.tracks.iter().position(|&row| row == i).unwrap();
                    r.top = r.top.clamp(pos.saturating_sub(6), pos);
                }
            }
            Event::KeyDown {
                keycode: Some(key @ (Keycode::Up | Keycode::Down | Keycode::Left | Keycode::Right)),
                ..
            } => {
                let Some(s) = &r.slots[row].cells[r.slot] else {
                    return Ok(true);
                };
                let knobs = insert::controls(&s.product)?;
                if knobs.is_empty() {
                    return Ok(true);
                }
                if key == Keycode::Up {
                    r.focus = r.focus.saturating_sub(1);
                } else if key == Keycode::Down {
                    r.focus = (r.focus + 1).min(knobs.len() - 1);
                } else {
                    let k = &knobs[r.focus];
                    let old = s.values[k.key];
                    let delta = match k.key {
                        "q" => 0.01,
                        "frequency" | "tone" => 1.,
                        _ => 0.1,
                    };
                    let step = if key == Keycode::Left { -delta } else { delta };
                    let new = (((old + step) / delta).round() * delta).clamp(k.min, k.max);
                    if new != old {
                        self.undo
                            .push(Arc::new((row, r.slot, r.slots[row].clone())));
                        let s = r.slots[row].cells[r.slot].as_mut().unwrap();
                        self.redo.clear();
                        *s.values.get_mut(k.key).unwrap() = new;
                    }
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

// The current graph keeps playing during validation and file I/O. Install the
// replacement only after it catches up to the active cursor.
pub fn sync(
    old: &Rack,
    p: &mut Panel,
    mix: &Mix,
    (path, plugins): (&Path, &[&str]),
    device: &mut AudioDevice<Player>,
    engine: &mut super::engine::Engine,
) -> Result<()> {
    let row = p.rack.selected;
    let next = &p.rack.slots[row];
    if old.slots[row] == *next {
        return Ok(());
    }
    let prior = &old.slots[row].cells;
    let slot = p.rack.slot;
    if old.slots[row].trim == next.trim
        && prior.len() == next.cells.len()
        && prior
            .iter()
            .zip(&next.cells)
            .enumerate()
            .all(|(i, (a, b))| i == slot || a == b)
        && let (Some(a), Some(b)) = (&prior[slot], &next.cells[slot])
        && a.automation == b.automation
        && a.automation.is_empty()
        && a.sha256 == b.sha256
        && a.bypassed == b.bypassed
    {
        if b.bypassed {
            return Ok(());
        }
        for (i, k) in insert::controls(&b.product)?.iter().enumerate() {
            if a.values[k.key] != b.values[k.key] {
                let text = format!("{} {}", b.values[k.key], k.unit);
                device.lock().graph.as_mut().unwrap().parameter(
                    &mut engine.active,
                    row,
                    slot,
                    i,
                    text.trim_end(),
                )?;
                if let Some(seek) = &mut engine.seek {
                    seek.parameter(row, slot, i, text.trim_end());
                }
            }
        }
        return Ok(());
    }
    let copy = p.rack.apply(mix, &p.levels);
    p.len = engine.replace(&copy, path, plugins, device)?;
    p.rack.span = p.len;
    Ok(())
}
