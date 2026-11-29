use ncv2_input::{Bindings, CabinetInputs, HostInput};
use sdl3::{
    gamepad::{Axis, Button, Gamepad},
    keyboard::Scancode,
};
use std::collections::HashSet;

pub fn scancode_name(key: Scancode) -> String {
    match key {
        Scancode::Up => "ArrowUp".into(),
        Scancode::Down => "ArrowDown".into(),
        Scancode::Left => "ArrowLeft".into(),
        Scancode::Right => "ArrowRight".into(),
        Scancode::LCtrl => "ControlLeft".into(),
        Scancode::RCtrl => "ControlRight".into(),
        Scancode::LAlt => "AltLeft".into(),
        Scancode::RAlt => "AltRight".into(),
        Scancode::LShift => "ShiftLeft".into(),
        Scancode::RShift => "ShiftRight".into(),
        Scancode::LGui => "MetaLeft".into(),
        Scancode::RGui => "MetaRight".into(),
        Scancode::Return => "Enter".into(),
        _ => {
            let name = key.name().to_owned();
            if name.len() == 1 && name.as_bytes()[0].is_ascii_alphabetic() {
                format!("Key{}", name.to_uppercase())
            } else if name.len() == 1 && name.as_bytes()[0].is_ascii_digit() {
                format!("Digit{name}")
            } else {
                match name.as_str() {
                    " " => "Space".into(),
                    "Keypad 0" => "Numpad0".into(),
                    "Keypad 1" => "Numpad1".into(),
                    "Keypad 2" => "Numpad2".into(),
                    "Keypad 3" => "Numpad3".into(),
                    "Keypad 4" => "Numpad4".into(),
                    "Keypad 5" => "Numpad5".into(),
                    "Keypad 6" => "Numpad6".into(),
                    "Keypad 7" => "Numpad7".into(),
                    "Keypad 8" => "Numpad8".into(),
                    "Keypad 9" => "Numpad9".into(),
                    "Keypad Enter" => "NumpadEnter".into(),
                    "Keypad +" => "NumpadAdd".into(),
                    "Keypad -" => "NumpadSubtract".into(),
                    "Keypad *" => "NumpadMultiply".into(),
                    "Keypad /" => "NumpadDivide".into(),
                    "Keypad ." => "NumpadDecimal".into(),
                    ";" => "Semicolon".into(),
                    "=" => "Equal".into(),
                    "," => "Comma".into(),
                    "-" => "Minus".into(),
                    "." => "Period".into(),
                    "/" => "Slash".into(),
                    "`" => "Backquote".into(),
                    "[" => "BracketLeft".into(),
                    "]" => "BracketRight".into(),
                    "\\" => "Backslash".into(),
                    "'" => "Quote".into(),
                    _ => name,
                }
            }
        }
    }
}

/// Select/Back is reserved for the host menu and never enters cabinet inputs.
pub fn pause_button(mut down: impl FnMut(Button) -> bool) -> bool {
    down(Button::Back)
}

pub fn resolve(
    bindings: &Bindings,
    keys: &HashSet<HostInput>,
    pads: &[(usize, Gamepad)],
    directions: &[[i8; 2]; 2],
) -> CabinetInputs {
    let mut held: Vec<_> = keys.iter().cloned().collect();
    for (slot, pad) in pads {
        report_pad(
            &mut held,
            *slot as u8 + 1,
            directions[*slot],
            |button| pad.button(button),
            |axis| pad.axis(axis),
        );
    }
    bindings.resolve(&held)
}

fn report_pad(
    held: &mut Vec<HostInput>,
    player: u8,
    [x, y]: [i8; 2],
    mut button_down: impl FnMut(Button) -> bool,
    mut axis_value: impl FnMut(Axis) -> i16,
) {
    for (name, down) in [
        ("Left", button_down(Button::DPadLeft)),
        ("Right", button_down(Button::DPadRight)),
        ("Up", button_down(Button::DPadUp)),
        ("Down", button_down(Button::DPadDown)),
        ("StickLeft", x < 0),
        ("StickRight", x > 0),
        ("StickUp", y < 0),
        ("StickDown", y > 0),
    ] {
        if down {
            held.push(HostInput::PadDirection {
                player,
                direction: name.into(),
            });
        }
    }
    for (name, button) in [
        ("South", Button::South),
        ("East", Button::East),
        ("West", Button::West),
        ("North", Button::North),
        ("Start", Button::Start),
        ("Guide", Button::Guide),
        ("Mode", Button::Guide),
        ("LeftShoulder", Button::LeftShoulder),
        ("LeftTrigger", Button::LeftShoulder),
        ("RightShoulder", Button::RightShoulder),
        ("RightTrigger", Button::RightShoulder),
        ("LeftThumb", Button::LeftStick),
        ("RightThumb", Button::RightStick),
    ] {
        if button_down(button) {
            held.push(HostInput::PadButton {
                player,
                button: name.into(),
            });
        }
    }
    for (button, axis) in [
        ("LeftTrigger2", Axis::TriggerLeft),
        ("RightTrigger2", Axis::TriggerRight),
    ] {
        if axis_value(axis) > 16384 {
            held.push(HostInput::PadButton {
                player,
                button: button.into(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ncv2_input::Action;
    #[test]
    fn select_alone_controls_menu_and_is_not_a_coin() {
        for button in [Button::Start, Button::Guide, Button::South] {
            assert!(!pause_button(|b| b == button));
        }
        assert!(pause_button(|b| b == Button::Back));
        for player in [1, 2] {
            let mut held = vec![];
            report_pad(&mut held, player, [0, 0], |b| b == Button::Back, |_| 0);
            assert_eq!(Bindings::default().resolve(&held), CabinetInputs::default());
            report_pad(&mut held, player, [0, 0], |b| b == Button::North, |_| 0);
            assert!(Bindings::default().resolve(&held).is_down(if player == 1 {
                Action::Coin1
            } else {
                Action::Coin2
            }));
        }
    }
    #[test]
    fn pad_faces_and_custom_binding_for_both_players() {
        for (player, actions) in [
            (1, [Action::P1Button1, Action::P1Button2, Action::P1Button3]),
            (2, [Action::P2Button1, Action::P2Button2, Action::P2Button3]),
        ] {
            for (button, action) in [Button::South, Button::East, Button::West]
                .into_iter()
                .zip(actions)
            {
                let mut held = vec![];
                report_pad(&mut held, player, [0, 0], |b| b == button, |_| 0);
                assert!(Bindings::default().resolve(&held).is_down(action));
            }
            let mut held = vec![];
            report_pad(&mut held, player, [0, 0], |b| b == Button::North, |_| 0);
            let custom = Bindings {
                map: vec![(
                    HostInput::PadButton {
                        player,
                        button: "North".into(),
                    },
                    Action::Service,
                )],
            };
            assert!(custom.resolve(&held).is_down(Action::Service));
        }
    }
    #[test]
    fn keyboard_p1_and_custom_bindings() {
        let mut bindings = Bindings::default();
        for (key, action) in [
            (Scancode::Up, Action::P1Up),
            (Scancode::Down, Action::P1Down),
            (Scancode::Left, Action::P1Left),
            (Scancode::Right, Action::P1Right),
            (Scancode::Z, Action::P1Button1),
            (Scancode::X, Action::P1Button2),
            (Scancode::C, Action::P1Button3),
            (Scancode::Return, Action::P1Start),
        ] {
            assert!(
                resolve(
                    &bindings,
                    &HashSet::from([HostInput::Key(scancode_name(key))]),
                    &[],
                    &[[0; 2]; 2]
                )
                .is_down(action)
            );
        }
        for key in [
            Scancode::LCtrl,
            Scancode::LAlt,
            Scancode::Space,
            Scancode::_1,
            Scancode::_2,
            Scancode::R,
            Scancode::F,
            Scancode::D,
            Scancode::G,
            Scancode::A,
            Scancode::S,
            Scancode::Q,
        ] {
            assert_eq!(
                resolve(
                    &bindings,
                    &HashSet::from([HostInput::Key(scancode_name(key))]),
                    &[],
                    &[[0; 2]; 2]
                ),
                CabinetInputs::default()
            );
        }
        bindings.map = vec![(HostInput::Key("KeyQ".into()), Action::P1Start)];
        let state = resolve(
            &bindings,
            &HashSet::from([HostInput::Key(scancode_name(Scancode::Q))]),
            &[],
            &[[0; 2]; 2],
        );
        assert!(state.is_down(Action::P1Start));
        assert!(!state.is_down(Action::P2Button3));
    }
}
