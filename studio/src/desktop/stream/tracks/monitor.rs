//! Audition and microphone targets live only in the disk editor.
//! Re-resolve by ID on edits so removing a row cannot arm its neighbour.
use super::*;

#[derive(Clone, Default)]
pub(super) struct Monitor {
    pub solo: Vec<usize>,
    pub arm: Vec<usize>,
    // Explicit inputs stay put when an earlier row is disarmed.
    stereo: std::collections::BTreeSet<usize>,
    pins: std::collections::BTreeMap<usize, usize>,
}

pub(super) enum Control {
    Solo(usize),
    Arm(usize),
    Pin(usize, usize, bool),
    ClearSolo,
    ClearArm,
}

impl Monitor {
    /// (row, physical input), both zero-based, in take order.
    pub(super) fn routes(&self) -> Vec<(usize, usize)> {
        let mut free = (0..partial::MAX_INPUTS).filter(|&ch| !self.occupied(ch, None));
        self.arm
            .iter()
            .map(|&row| {
                let channel = self
                    .pins
                    .get(&row)
                    .copied()
                    .unwrap_or_else(|| free.next().unwrap());
                (row, channel)
            })
            .collect()
    }

    pub(super) fn sources(&self) -> Vec<(usize, [usize; 2])> {
        self.routes()
            .into_iter()
            .map(|(r, ch)| (r, [ch, ch + usize::from(self.stereo.contains(&r))]))
            .collect()
    }
    fn occupied(&self, ch: usize, except: Option<usize>) -> bool {
        self.pins.iter().any(|(&r, &first)| {
            Some(r) != except && (ch == first || self.stereo.contains(&r) && ch == first + 1)
        })
    }
    pub(super) fn assign(&mut self, row: usize, pin: Option<usize>, stereo: bool) -> Result<usize> {
        ensure!(
            !stereo || pin.is_some_and(|c| c.is_multiple_of(2)),
            "Choose a stereo pair 1-4"
        );
        if let Some(first) = pin {
            ensure!(first < partial::MAX_INPUTS, "Invalid input");
            for ch in first..=first + usize::from(stereo) {
                ensure!(
                    !self.occupied(ch, Some(row)),
                    "Input {} already pinned",
                    ch + 1
                );
            }
        }
        let used = self.arm.len() + self.stereo.len() + usize::from(!self.arm.contains(&row))
            - usize::from(self.stereo.contains(&row))
            + usize::from(stereo);
        ensure!(used <= partial::MAX_INPUTS, "Up to 8 inputs");
        if stereo {
            self.stereo.insert(row);
        } else {
            self.stereo.remove(&row);
        }
        if !self.arm.contains(&row) {
            self.arm.push(row);
        }
        if let Some(ch) = pin {
            self.pins.insert(row, ch);
        }
        Ok(self
            .routes()
            .into_iter()
            .find(|&(r, _)| r == row)
            .unwrap()
            .1)
    }
    pub(super) fn disarm(&mut self, row: usize) {
        self.arm.retain(|&r| r != row);
        self.pins.remove(&row);
        self.stereo.remove(&row);
    }
    pub(super) fn clear_arms(&mut self) {
        self.arm.clear();
        self.pins.clear();
        self.stereo.clear();
    }
}

impl View {
    pub(super) fn targets(&self, mix: &Mix) -> Monitor {
        let resolve = |i: usize| mix.nodes.iter().position(|n| n.id == self.labels[i].0);
        let mut monitor = Monitor {
            solo: self
                .monitor
                .solo
                .iter()
                .copied()
                .filter_map(resolve)
                .collect(),
            ..Default::default()
        };
        for &row in &self.monitor.arm {
            if let Some(i) = resolve(row) {
                let n = &mix.nodes[i];
                if n.asset().is_ok()
                    && n.arrangement.frozen.is_none()
                    && n.arrangement.follow.is_none()
                {
                    monitor.arm.push(i);
                    if let Some(&input) = self.monitor.pins.get(&row) {
                        monitor.pins.insert(i, input);
                        if self.monitor.stereo.contains(&row) {
                            monitor.stereo.insert(i);
                        }
                    }
                }
            }
        }
        monitor
    }

    pub(super) fn control(&self, e: &Event) -> Option<Control> {
        use sdl2::keyboard::Mod;
        match *e {
            Event::KeyDown {
                keycode: Some(key),
                keymod,
                repeat: false,
                ..
            } => {
                if !keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD) {
                    return None;
                }
                let selected = self.timeline.selected.map(|(i, _)| i);
                let clear = keymod.intersects(Mod::LSHIFTMOD | Mod::RSHIFTMOD);
                let digits = [
                    Keycode::Num1,
                    Keycode::Num2,
                    Keycode::Num3,
                    Keycode::Num4,
                    Keycode::Num5,
                    Keycode::Num6,
                    Keycode::Num7,
                    Keycode::Num8,
                ];
                if let Some(ch) = digits.iter().position(|&k| k == key) {
                    return Some(Control::Pin(
                        selected?,
                        if clear { 2 * ch } else { ch },
                        clear,
                    ));
                }
                match key {
                    Keycode::J if clear => Some(Control::ClearSolo),
                    Keycode::J => Some(Control::Solo(
                        selected.or(self.monitor.solo.last().copied())?,
                    )),
                    Keycode::R if clear => Some(Control::ClearArm),
                    Keycode::R => {
                        Some(Control::Arm(selected.or(self.monitor.arm.last().copied())?))
                    }
                    _ => None,
                }
            }
            Event::MouseButtonDown {
                mouse_btn: MouseButton::Left,
                x: x @ 100..=147,
                y,
                ..
            } if (TOP as i32..(TOP + VISIBLE * ROW) as i32).contains(&y)
                && (y as usize - TOP) % ROW < 39 =>
            {
                let i = self.top + (y as usize - TOP) / ROW;
                if i >= self.labels.len() {
                    return None;
                }
                Some(if x < 124 {
                    Control::Solo(i)
                } else {
                    Control::Arm(i)
                })
            }
            _ => None,
        }
    }
    pub(super) fn level_button(&self, x: i32, y: i32) -> Option<(usize, Keycode)> {
        if !(TOP as i32..(TOP + ROW * VISIBLE) as i32).contains(&y)
            || !(39..=58).contains(&((y as usize - TOP) % ROW))
        {
            return None;
        }
        let key = match x {
            18..=40 => Keycode::Down,
            77..=99 => Keycode::Up,
            _ => return None,
        };
        let i = self.top + (y as usize - TOP) / ROW;
        (i < self.labels.len()).then_some((i, key))
    }

    pub(super) fn draw_targets(&self, to: &mut Sheet, i: usize, y: f32) {
        let channel = self
            .monitor
            .routes()
            .into_iter()
            .find(|&(r, _)| r == i)
            .map(|(_, ch)| ch);
        if self.monitor.pins.contains_key(&i) {
            to.line(at(123., y + 39.), at(147., y + 39.), 2., ALARM);
        }
        let name = channel.map_or_else(
            || "R".to_string(),
            |c| {
                if self.monitor.stereo.contains(&i) {
                    format!("{}/{}", c + 1, c + 2)
                } else {
                    format!("R{}", c + 1)
                }
            },
        );
        for (x, key, on) in [
            (110., "S", self.monitor.solo.contains(&i)),
            (135., name.as_str(), channel.is_some()),
        ] {
            let half = if key == "S" { 9. } else { 12. };
            if on {
                to.line(
                    at(x - half, y + 25.),
                    at(x + half, y + 25.),
                    20.,
                    if key == "S" { INK } else { ALARM },
                );
            }
            to.text(
                key,
                at(x - 4. * key.len() as f32, y + 30.),
                UNIT,
                if on {
                    volund::view::sheet::GROUND
                } else {
                    SOFT
                },
                Side::Left,
            );
        }
    }
}

pub(super) fn build(
    player: &mut Stream,
    path: &Path,
    mix: &Mix,
    plugins: &[&str],
    solo: &[usize],
) -> Result<Mixer> {
    prepare(player, || Mixer::monitored(path, mix, false, plugins, solo))
}

// The current graph keeps feeding SDL while the worker decodes the bank or
// builds the next mixer. Only the UI thread commits a validated replacement.
pub(super) fn prepare<T: Send>(
    player: &mut Stream,
    open: impl FnOnce() -> Result<T> + Send,
) -> Result<T> {
    if !player.playing {
        return open();
    }
    thread::scope(|scope| {
        let build = scope.spawn(open);
        while !build.is_finished() {
            player.pump()?;
            thread::sleep(Duration::from_millis(2));
        }
        build.join().ok().context("Audio loader stopped")?
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_inputs_survive_removal_and_never_share_a_channel() -> Result<()> {
        let mut m = Monitor::default();
        m.assign(1, None, false)?;
        m.assign(2, None, false)?;
        m.assign(3, Some(0), false)?;
        m.assign(4, Some(7), false)?;
        assert_eq!(m.routes(), [(1, 1), (2, 2), (3, 0), (4, 7)]);
        assert!(m.assign(5, Some(7), false).is_err());
        assert!(m.assign(5, Some(8), false).is_err());
        m.disarm(1);
        assert_eq!(m.routes(), [(2, 1), (3, 0), (4, 7)]);
        m.disarm(3);
        assert_eq!(m.routes(), [(2, 0), (4, 7)]);
        for i in 10..16 {
            m.assign(i, None, false)?;
        }
        assert!(m.assign(16, None, false).is_err());
        m.clear_arms();
        assert_eq!(m.assign(3, None, false)?, 0);
        Ok(())
    }
    #[test]
    fn stereo_pair_reserves_both_sides_atomically() -> Result<()> {
        let mut m = Monitor::default();
        m.assign(2, None, false)?;
        m.assign(1, Some(0), true)?;
        assert_eq!(m.sources(), [(2, [2, 2]), (1, [0, 1])]);
        assert!(m.assign(3, Some(1), false).is_err());
        assert!(m.assign(3, Some(7), true).is_err());
        m.assign(4, Some(6), true)?;
        m.assign(5, Some(4), true)?;
        m.assign(6, None, false)?;
        let before = m.sources();
        assert!(m.assign(7, None, false).is_err());
        assert_eq!(m.sources(), before);
        m.assign(1, Some(0), false)?;
        assert_eq!(m.sources()[0], (2, [1, 1]));
        Ok(())
    }
    #[test]
    fn solo_taps_tracks_and_buses_after_level_without_touching_exports() -> Result<()> {
        let d = tempfile::tempdir()?;
        let path = d.path().join("session.json");
        let mut m = Mix::empty();
        m.enable_disk();
        m.add_audio(&path, "A", &[[0.25; 2]; 1025], 0)?;
        m.add_audio(&path, "B", &[[0.5; 2]; 1025], 0)?;
        m.add_audio(&path, "C", &[[0.125; 2]; 1025], 0)?;
        m.route(&["bus", "Band", "A", "B"])?;
        m.nodes[1].level = 0.5;
        m.nodes[3].level = 0.5;
        let before = m.document()?;
        for (row, value) in [
            (vec![1], 0.25),
            (vec![3], 0.25),
            (vec![2], 0.125),
            (vec![0, 1], 0.5),
            (vec![1, 3], 0.25),
            (vec![3, 2, 0], 0.375),
            (vec![], 0.375),
        ] {
            let mut mixer = Mixer::monitored(&path, &m, true, &[], &row)?;
            assert_eq!(mixer.read(0, 1025)?, vec![[value; 2]; 1025]);
            assert_eq!(mixer.read(512, 513)?, vec![[value; 2]; 513]);
        }
        assert_eq!(m.document()?, before);
        assert!(Mixer::monitored(&path, &m, false, &[], &[4]).is_err());
        assert!(m.nodes[3].take_capacity(&path).is_err());
        Ok(())
    }

    #[test]
    fn live_fader_ramps_and_keeps_the_automation_multiplier() -> Result<()> {
        let d = tempfile::tempdir()?;
        let path = d.path().join("session.json");
        let mut mix = Mix::empty();
        mix.enable_disk();
        mix.add_audio(&path, "Row", &[[0.5; 2]; 2048], 0)?;
        crate::automation::put(
            &mut mix.nodes[0].trim,
            crate::automation::Point {
                frame: 0,
                value: 0.5,
            },
        );
        let mut mixer = Mixer::open(&path, &mix, true, &[])?;
        assert_eq!(mixer.read(0, 512)?, vec![[0.25; 2]; 512]);
        mixer.faders[0].store(0.0f32.to_bits(), std::sync::atomic::Ordering::Relaxed);
        let pcm = mixer.read(512, 512)?;
        assert!(pcm[..128].windows(2).all(|p| p[1][0] < p[0][0]));
        assert_eq!(pcm[127..], [[0.; 2]; 385]);
        mixer.faders[0].store(1.0f32.to_bits(), std::sync::atomic::Ordering::Relaxed);
        assert_eq!(mixer.read(1024, 512)?[127..], [[0.25; 2]; 385]);
        assert_eq!(mix.nodes[0].level, 1.);
        Ok(())
    }
    #[test]
    fn armed_loop_keeps_passes_routing_and_audio_outside_the_punch() -> Result<()> {
        let d = tempfile::tempdir()?;
        let path = d.path().join("session.json");
        let mut m = Mix::empty();
        m.enable_disk();
        m.add_audio(&path, "A", &[[0.25; 2]; 3000], 0)?;
        m.route(&["bus", "Band", "A"])?;
        m.nodes[0].level = 0.5;
        let mut recording = Mix::empty();
        recording.add_audio(
            &path,
            "input",
            &[
                vec![[0.125; 2]; 700],
                vec![[0.5; 2]; 700],
                vec![[1.; 2]; 120],
            ]
            .concat(),
            0,
        )?;
        let asset = recording.nodes[0].asset()?;
        assert_eq!(m.nodes[0].take_capacity(&path)?, 63);
        assert!(m.nodes[0].record_lanes(&path, 511, 700, asset)?);
        assert_eq!(m.nodes[0].arrangement.lanes.len(), 4);
        assert_eq!(m.nodes[0].arrangement.lanes[3].clips[0].frames, 120);
        assert_eq!(m.nodes[0].take_capacity(&path)?, 59);
        m.publish_new(&path)?;
        let mut loaded = Mix::read(&path)?;
        assert_eq!(loaded.nodes.len(), 2);
        assert_eq!(loaded.nodes[0].output.as_deref(), Some("Band"));
        let mut mixer = Mixer::open(&path, &loaded, true, &[])?;
        let mut expected = vec![[0.125; 2]; 3000];
        expected[511..1211].fill([0.25; 2]);
        assert_eq!(mixer.read(0, 3000)?, expected);
        loaded.use_lane(&path, 0, 0, None)?;
        assert_eq!(
            Mixer::open(&path, &loaded, true, &[])?.read(0, 3000)?,
            vec![[0.125; 2]; 3000]
        );
        Ok(())
    }

    #[test]
    fn protected_fade_retains_manual_take_and_capacity_is_bounded() -> Result<()> {
        let d = tempfile::tempdir()?;
        let path = d.path().join("session.json");
        let mut m = Mix::empty();
        m.enable_disk();
        m.add_audio(&path, "A", &[[0.25; 2]; 1024], 0)?;
        m.add_audio(&path, "B", &[[0.5; 2]; 640], 0)?;
        let asset = m.nodes[1].asset()?;
        let n = &mut m.nodes[0];
        n.edit(&path, &["fade", "1", "400", "0"])?;
        let before = n.clips(&path)?;
        assert!(!n.record_lanes(&path, 100, 640, asset)?);
        assert_eq!(n.clips(&path)?, before);
        assert_eq!(n.arrangement.lanes.len(), 2);
        assert_eq!(n.arrangement.lanes[1].clips[0].asset, Some(asset));
        assert!(n.record_lanes(&path, 0, 10, asset).is_err());
        assert_eq!(n.arrangement.lanes.len(), 2);
        m.check(&path)?;
        Ok(())
    }
}
