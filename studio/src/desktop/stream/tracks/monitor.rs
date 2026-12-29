//! Audition and microphone targets live only in the disk editor.
//! Re-resolve by ID on edits so removing a row cannot arm its neighbour.
use super::*;

#[derive(Clone, Copy, Default)]
pub(super) struct Monitor {
    pub solo: Option<usize>,
    pub arm: Option<usize>,
}

pub(super) enum Control {
    Solo(usize),
    Arm(usize),
}

impl View {
    pub(super) fn targets(&self, mix: &Mix) -> Monitor {
        let resolve = |i: usize| mix.nodes.iter().position(|n| n.id == self.labels[i].0);
        Monitor {
            solo: self.monitor.solo.and_then(resolve),
            arm: self.monitor.arm.and_then(resolve).filter(|&i| {
                let n = &mix.nodes[i];
                n.asset().is_ok()
                    && n.arrangement.frozen.is_none()
                    && n.arrangement.follow.is_none()
            }),
        }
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
                let selected = self.timeline.selected.map(|(i, _)| i);
                match key {
                    Keycode::J if keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD) => {
                        Some(Control::Solo(selected.or(self.monitor.solo)?))
                    }
                    Keycode::R if keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD) => {
                        Some(Control::Arm(selected.or(self.monitor.arm)?))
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
            || !(39..=65).contains(&((y as usize - TOP) % ROW))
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
        for (x, key, on) in [
            (112., "S", self.monitor.solo == Some(i)),
            (136., "R", self.monitor.arm == Some(i)),
        ] {
            if on {
                to.line(
                    at(x - 9., y + 25.),
                    at(x + 9., y + 25.),
                    20.,
                    if key == "R" { ALARM } else { INK },
                );
            }
            to.text(
                key,
                at(x - 4., y + 30.),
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
    solo: Option<usize>,
) -> Result<Mixer> {
    let open = || Mixer::monitored(path, mix, false, plugins, solo);
    if !player.playing {
        return open();
    }
    thread::scope(|scope| {
        let build = scope.spawn(open);
        while !build.is_finished() {
            player.pump()?;
            thread::sleep(Duration::from_millis(2));
        }
        build.join().ok().context("FX loader stopped")?
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
            (Some(1), 0.25),
            (Some(3), 0.25),
            (Some(2), 0.125),
            (None, 0.375),
        ] {
            let mut mixer = Mixer::monitored(&path, &m, true, &[], row)?;
            assert_eq!(mixer.read(0, 1025)?, vec![[value; 2]; 1025]);
            assert_eq!(mixer.read(512, 513)?, vec![[value; 2]; 513]);
        }
        assert_eq!(m.document()?, before);
        assert!(Mixer::monitored(&path, &m, false, &[], Some(4)).is_err());
        assert!(m.nodes[3].take_capacity(&path).is_err());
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
