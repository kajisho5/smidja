//! Track navigation never modifies the session, undo stack or playhead.
use super::*;

impl View {
    pub(super) fn select_row(&mut self, row: usize) {
        self.top = row.min(self.labels.len().saturating_sub(VISIBLE));
        self.selection.clear();
        self.timeline.selected = Some((row, 0));
        self.insert_here = None;
        self.notice = format!("Track {} / {}", row + 1, self.labels[row].0);
    }
}

#[derive(Default)]
pub(super) struct Jump(Option<String>);

impl Jump {
    // Consume keys while entering a number, particularly Esc and Backspace,
    // which otherwise close the window or delete the selected clip.
    pub(super) fn handle(&mut self, event: &Event, view: &mut View) -> bool {
        use sdl2::keyboard::Mod;
        let Event::KeyDown {
            keycode: Some(key),
            keymod,
            repeat,
            ..
        } = *event
        else {
            if (matches!(
                event,
                Event::MouseButtonDown { .. } | Event::DropFile { .. } | Event::Quit { .. }
            )) && self.0.take().is_some()
            {
                view.notice = "Track jump cancelled".into();
            }
            return false;
        };
        if repeat {
            return self.0.is_some();
        }
        let count = view.labels.len();
        if key == Keycode::G && keymod.intersects(Mod::LCTRLMOD | Mod::RCTRLMOD) {
            self.0 = Some(String::new());
        } else if let Some(number) = self.0.as_mut() {
            match key {
                Keycode::Escape => {
                    self.0 = None;
                    view.notice = "Track jump cancelled".into();
                    return true;
                }
                Keycode::Return | Keycode::KpEnter => {
                    let n = number.parse::<usize>().unwrap_or(0);
                    if (1..=count).contains(&n) {
                        self.0 = None;
                        view.select_row(n - 1);
                    } else {
                        number.clear();
                        view.notice = format!("Enter track 1-{count}    Esc cancel");
                    }
                    return true;
                }
                Keycode::Backspace => {
                    number.pop();
                }
                _ => {
                    let digits = [
                        (Keycode::Num0, Keycode::Kp0),
                        (Keycode::Num1, Keycode::Kp1),
                        (Keycode::Num2, Keycode::Kp2),
                        (Keycode::Num3, Keycode::Kp3),
                        (Keycode::Num4, Keycode::Kp4),
                        (Keycode::Num5, Keycode::Kp5),
                        (Keycode::Num6, Keycode::Kp6),
                        (Keycode::Num7, Keycode::Kp7),
                        (Keycode::Num8, Keycode::Kp8),
                        (Keycode::Num9, Keycode::Kp9),
                    ];
                    if number.len() < 3
                        && let Some(i) = digits.iter().position(|&(a, b)| key == a || key == b)
                    {
                        number.push((b'0' + i as u8) as char);
                    }
                }
            }
        } else {
            return false;
        }
        view.notice = format!(
            "Track 1-{count}   {}_    Enter / Esc",
            self.0.as_deref().unwrap()
        );
        true
    }
}

#[cfg(test)]
#[test]
fn numbered_jump_targets_only_the_requested_row() -> Result<()> {
    use sdl2::keyboard::Mod;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("mix.json");
    let mut mix = Mix::empty();
    mix.enable_disk();
    for _ in 0..crate::mix::MAX_NODES {
        mix.add_audio(&path, "row", &[[0.; 2]; 1025], 0)?;
    }
    let mixer = Mixer::open(&path, &mix, true, &[])?;
    let mut view = View::load(&mix, &path, &mixer, None, &[])?;
    let event = |key| Event::KeyDown {
        timestamp: 0,
        window_id: 1,
        keycode: Some(key),
        scancode: None,
        keymod: if matches!(key, Keycode::G | Keycode::R | Keycode::J) {
            Mod::LCTRLMOD
        } else {
            Mod::NOMOD
        },
        repeat: false,
    };
    let mut jump = Jump::default();
    for row in 0..mix.nodes.len() {
        assert!(jump.handle(&event(Keycode::G), &mut view));
        for digit in (row + 1).to_string().bytes() {
            assert!(jump.handle(&event(Keycode::from_i32(digit.into()).unwrap()), &mut view));
        }
        assert!(jump.handle(&event(Keycode::Return), &mut view));
        assert!((view.top..view.top + VISIBLE).contains(&row));
        assert_eq!(view.timeline.selected, Some((row, 0)));
        assert!(
            matches!(view.control(&event(Keycode::J)), Some(monitor::Control::Solo(i)) if i==row)
        );
        assert!(
            matches!(view.control(&event(Keycode::R)), Some(monitor::Control::Arm(i)) if i==row)
        );
        let y = (TOP + (row - view.top) * ROW + 50) as i32;
        assert_eq!(view.level_button(27, y), Some((row, Keycode::Down)));
        assert_eq!(view.level_button(86, y), Some((row, Keycode::Up)));
        assert_eq!(view.level_button(112, y), None);
        let mute = event(Keycode::M);
        assert!(!jump.handle(&mute, &mut view));
        let Response::Apply(Edit::Command(i, args)) =
            view.timeline
                .handle(&mute, view.top + 1, view.bar.scale(view.len), 0)
        else {
            panic!("missing mute command")
        };
        assert_eq!(i, row);
        assert_eq!(args, ["mute", "on"]);
    }
    for key in [
        Keycode::G,
        Keycode::Kp0,
        Keycode::KpEnter,
        Keycode::Num1,
        Keycode::Escape,
    ] {
        assert!(jump.handle(&event(key), &mut view));
    }
    assert_eq!(view.timeline.selected, Some((mix.nodes.len() - 1, 0)));
    Ok(())
}
