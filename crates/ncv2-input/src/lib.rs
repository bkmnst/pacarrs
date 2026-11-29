//! Cabinet inputs for the ND-1 port.
//!
//! [`CabinetInputs`] is the platform-independent state of the arcade
//! controls.  [`CabinetInputs::ports`] encodes it exactly as the H8/3002
//! sees the hardware input ports in MAME's `namcond1` driver (`DSW` at
//! H8 `0xc00000`, `P1_P2` at `0xc00002`, all active-low).  The desktop
//! front end maps keyboard and gamepad events to [`Action`]s via
//! [`Bindings`].

use serde::{Deserialize, Serialize};

/// One cabinet control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    P1Up,
    P1Down,
    P1Left,
    P1Right,
    P1Button1,
    P1Button2,
    P1Button3,
    P1Start,
    P2Up,
    P2Down,
    P2Left,
    P2Right,
    P2Button1,
    P2Button2,
    P2Button3,
    P2Start,
    Coin1,
    Coin2,
    Service,
    Test,
}

impl Action {
    pub const ALL: [Action; 20] = [
        Action::P1Up,
        Action::P1Down,
        Action::P1Left,
        Action::P1Right,
        Action::P1Button1,
        Action::P1Button2,
        Action::P1Button3,
        Action::P1Start,
        Action::P2Up,
        Action::P2Down,
        Action::P2Left,
        Action::P2Right,
        Action::P2Button1,
        Action::P2Button2,
        Action::P2Button3,
        Action::P2Start,
        Action::Coin1,
        Action::Coin2,
        Action::Service,
        Action::Test,
    ];

    /// (port, bit mask) in MAME's `INPUT_PORTS_START( namcond1 )`;
    /// port 0 = `P1_P2`, port 1 = `DSW`.
    fn port_bit(self) -> (usize, u16) {
        match self {
            Action::P1Right => (0, 0x0001),
            Action::P1Left => (0, 0x0002),
            Action::P1Down => (0, 0x0004),
            Action::P1Up => (0, 0x0008),
            Action::P1Button1 => (0, 0x0010),
            Action::P1Button2 => (0, 0x0020),
            Action::P1Button3 => (0, 0x0040),
            Action::P1Start => (0, 0x0080),
            Action::P2Right => (0, 0x0100),
            Action::P2Left => (0, 0x0200),
            Action::P2Down => (0, 0x0400),
            Action::P2Up => (0, 0x0800),
            Action::P2Button1 => (0, 0x1000),
            Action::P2Button2 => (0, 0x2000),
            Action::P2Button3 => (0, 0x4000),
            Action::P2Start => (0, 0x8000),
            Action::Coin1 => (1, 0x1000),
            Action::Coin2 => (1, 0x2000),
            // PORT_SERVICE (test mode switch) and the service coin button.
            Action::Test => (1, 0x4000),
            Action::Service => (1, 0x8000),
        }
    }
}

/// Board DIP switches (SW1), MAME `DSW` bits 8-9, active-low.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DipSwitches {
    pub freeze: bool,
    pub test: bool,
}

/// Raw hardware port words as read by the H8/3002.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ports {
    pub p1_p2: u16,
    pub dsw: u16,
}

/// The state of every cabinet control.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CabinetInputs {
    pressed: u32,
}

impl CabinetInputs {
    fn index(action: Action) -> u32 {
        Action::ALL
            .iter()
            .position(|&a| a == action)
            .expect("listed") as u32
    }

    pub fn set(&mut self, action: Action, down: bool) {
        let bit = 1 << Self::index(action);
        if down {
            self.pressed |= bit;
        } else {
            self.pressed &= !bit;
        }
    }

    pub fn is_down(&self, action: Action) -> bool {
        self.pressed & (1 << Self::index(action)) != 0
    }

    /// Resolve opposing directions the way a physical 8-way arcade lever
    /// would: it cannot report both, so neither is reported.
    pub fn without_opposing_directions(mut self) -> CabinetInputs {
        for (a, b) in [
            (Action::P1Up, Action::P1Down),
            (Action::P1Left, Action::P1Right),
            (Action::P2Up, Action::P2Down),
            (Action::P2Left, Action::P2Right),
        ] {
            if self.is_down(a) && self.is_down(b) {
                self.set(a, false);
                self.set(b, false);
            }
        }
        self
    }

    /// Encode as the active-low hardware ports.  `DSW` bits 0-7 are unused
    /// and read high.
    pub fn ports(&self, dips: DipSwitches) -> Ports {
        let mut words = [0xffffu16, 0xffff];
        for action in Action::ALL {
            if self.is_down(action) {
                let (port, mask) = action.port_bit();
                words[port] &= !mask;
            }
        }
        if dips.freeze {
            words[1] &= !0x0100;
        }
        if dips.test {
            words[1] &= !0x0200;
        }
        Ports {
            p1_p2: words[0],
            dsw: words[1],
        }
    }
}

/// A physical input on the host.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostInput {
    /// A physical keyboard key, by the front end's stable scancode name
    /// (e.g. `"ArrowUp"`, `"KeyZ"`, `"Digit5"`).
    Key(String),
    /// A gamepad button by name (e.g. `"South"`), on any connected pad
    /// mapped to `player` (1 or 2).
    PadButton { player: u8, button: String },
    /// A gamepad stick/d-pad direction.
    PadDirection { player: u8, direction: String },
}

/// Host-input to cabinet-control mapping, persisted in the settings file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredBindings")]
pub struct Bindings {
    pub map: Vec<(HostInput, Action)>,
}

const KEYBOARD: &[(&str, Action)] = &[
    ("ArrowUp", Action::P1Up),
    ("ArrowDown", Action::P1Down),
    ("ArrowLeft", Action::P1Left),
    ("ArrowRight", Action::P1Right),
    ("KeyZ", Action::P1Button1),
    ("KeyX", Action::P1Button2),
    ("KeyC", Action::P1Button3),
    ("Enter", Action::P1Start),
    ("Digit5", Action::Coin1),
    ("Digit9", Action::Service),
    ("F2", Action::Test),
];
const LEGACY_KEYBOARD: &[(&str, Action)] = &[
    ("ArrowUp", Action::P1Up),
    ("ArrowDown", Action::P1Down),
    ("ArrowLeft", Action::P1Left),
    ("ArrowRight", Action::P1Right),
    ("ControlLeft", Action::P1Button1),
    ("AltLeft", Action::P1Button2),
    ("Space", Action::P1Button3),
    ("Digit1", Action::P1Start),
    ("KeyR", Action::P2Up),
    ("KeyF", Action::P2Down),
    ("KeyD", Action::P2Left),
    ("KeyG", Action::P2Right),
    ("KeyA", Action::P2Button1),
    ("KeyS", Action::P2Button2),
    ("KeyQ", Action::P2Button3),
    ("Digit2", Action::P2Start),
    ("Digit5", Action::Coin1),
    ("Digit6", Action::Coin2),
    ("Digit9", Action::Service),
    ("F2", Action::Test),
];
fn keyboard_map<'a>(
    layout: &'a [(&'a str, Action)],
) -> impl Iterator<Item = (HostInput, Action)> + 'a {
    layout
        .iter()
        .map(|(key, action)| (HostInput::Key((*key).into()), *action))
}
#[derive(Deserialize)]
struct StoredBindings {
    map: Vec<(HostInput, Action)>,
}
impl From<StoredBindings> for Bindings {
    fn from(stored: StoredBindings) -> Self {
        let mut bindings = Self { map: stored.map };
        let keyboard_count = bindings
            .map
            .iter()
            .filter(|(i, _)| matches!(i, HostInput::Key(_)))
            .count();
        // Upgrade the complete old preset. Partial/custom keyboard maps stay intact.
        if keyboard_count == LEGACY_KEYBOARD.len()
            && keyboard_map(LEGACY_KEYBOARD).all(|entry| bindings.map.contains(&entry))
        {
            bindings
                .map
                .retain(|(i, _)| !matches!(i, HostInput::Key(_)));
            bindings.map.splice(0..0, keyboard_map(KEYBOARD));
        }
        for (player, coin) in [(1, Action::Coin1), (2, Action::Coin2)] {
            let select = HostInput::PadButton {
                player,
                button: "Select".into(),
            };
            let north = HostInput::PadButton {
                player,
                button: "North".into(),
            };
            let previous = (select, coin);
            if bindings.map.contains(&previous) {
                bindings.map.retain(|entry| entry != &previous);
                if !bindings.map.iter().any(|(i, _)| i == &north) {
                    bindings.map.push((north, coin));
                }
            }
        }
        bindings
    }
}

impl Default for Bindings {
    /// Single-player physical keyboard layout; both gamepads retain player bindings.
    fn default() -> Self {
        let mut map: Vec<_> = keyboard_map(KEYBOARD).collect();
        for player in [1u8, 2] {
            let (up, down, left, right, b1, b2, b3, start) = if player == 1 {
                (
                    Action::P1Up,
                    Action::P1Down,
                    Action::P1Left,
                    Action::P1Right,
                    Action::P1Button1,
                    Action::P1Button2,
                    Action::P1Button3,
                    Action::P1Start,
                )
            } else {
                (
                    Action::P2Up,
                    Action::P2Down,
                    Action::P2Left,
                    Action::P2Right,
                    Action::P2Button1,
                    Action::P2Button2,
                    Action::P2Button3,
                    Action::P2Start,
                )
            };
            for (direction, action) in
                [("Up", up), ("Down", down), ("Left", left), ("Right", right)]
            {
                map.push((
                    HostInput::PadDirection {
                        player,
                        direction: direction.into(),
                    },
                    action,
                ));
                map.push((
                    HostInput::PadDirection {
                        player,
                        direction: format!("Stick{direction}"),
                    },
                    action,
                ));
            }
            for (button, action) in [("South", b1), ("East", b2), ("West", b3), ("Start", start)] {
                map.push((
                    HostInput::PadButton {
                        player,
                        button: button.into(),
                    },
                    action,
                ));
            }
        }
        map.push((
            HostInput::PadButton {
                player: 1,
                button: "North".into(),
            },
            Action::Coin1,
        ));
        map.push((
            HostInput::PadButton {
                player: 2,
                button: "North".into(),
            },
            Action::Coin2,
        ));
        Bindings { map }
    }
}

impl Bindings {
    /// Cabinet state for a set of currently held host inputs; an action is
    /// down if any input bound to it is held.
    pub fn resolve<'a>(&self, held: impl IntoIterator<Item = &'a HostInput>) -> CabinetInputs {
        let mut inputs = CabinetInputs::default();
        for input in held {
            for action in self.actions_for(input) {
                inputs.set(action, true);
            }
        }
        inputs.without_opposing_directions()
    }

    pub fn actions_for<'a>(&'a self, input: &'a HostInput) -> impl Iterator<Item = Action> + 'a {
        self.map
            .iter()
            .filter(move |(i, _)| i == input)
            .map(|(_, a)| *a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_ports_read_high() {
        let ports = CabinetInputs::default().ports(DipSwitches::default());
        assert_eq!(
            ports,
            Ports {
                p1_p2: 0xffff,
                dsw: 0xffff
            }
        );
    }

    #[test]
    fn pressed_controls_pull_bits_low() {
        let mut inputs = CabinetInputs::default();
        inputs.set(Action::P1Left, true);
        inputs.set(Action::P2Start, true);
        inputs.set(Action::Coin1, true);
        let ports = inputs.ports(DipSwitches {
            freeze: false,
            test: true,
        });
        assert_eq!(ports.p1_p2, 0x7ffd);
        assert_eq!(ports.dsw, 0xedff);
        inputs.set(Action::P1Left, false);
        assert!(!inputs.is_down(Action::P1Left));
    }

    #[test]
    fn every_action_has_a_distinct_bit() {
        let mut seen = std::collections::HashSet::new();
        for action in Action::ALL {
            assert!(seen.insert(action.port_bit()), "{action:?}");
        }
    }

    #[test]
    fn opposing_directions_cancel() {
        let mut inputs = CabinetInputs::default();
        inputs.set(Action::P1Left, true);
        inputs.set(Action::P1Right, true);
        inputs.set(Action::P1Up, true);
        let resolved = inputs.without_opposing_directions();
        assert!(!resolved.is_down(Action::P1Left) && !resolved.is_down(Action::P1Right));
        assert!(resolved.is_down(Action::P1Up));
    }

    #[test]
    fn resolve_ors_all_sources() {
        let bindings = Bindings::default();
        let key = HostInput::Key("ArrowLeft".into());
        let pad = HostInput::PadDirection {
            player: 1,
            direction: "StickLeft".into(),
        };
        assert!(bindings.resolve([&key, &pad]).is_down(Action::P1Left));
        assert!(bindings.resolve([&pad]).is_down(Action::P1Left));
        assert_eq!(bindings.resolve([]), CabinetInputs::default());
    }

    #[test]
    fn old_preset_migrates_without_changing_custom_pad_binding() {
        #[derive(Serialize, Deserialize)]
        struct File {
            bindings: Bindings,
        }
        let old_keys = [
            ("ArrowUp", Action::P1Up),
            ("ArrowDown", Action::P1Down),
            ("ArrowLeft", Action::P1Left),
            ("ArrowRight", Action::P1Right),
            ("ControlLeft", Action::P1Button1),
            ("AltLeft", Action::P1Button2),
            ("Space", Action::P1Button3),
            ("Digit1", Action::P1Start),
            ("KeyR", Action::P2Up),
            ("KeyF", Action::P2Down),
            ("KeyD", Action::P2Left),
            ("KeyG", Action::P2Right),
            ("KeyA", Action::P2Button1),
            ("KeyS", Action::P2Button2),
            ("KeyQ", Action::P2Button3),
            ("Digit2", Action::P2Start),
            ("Digit5", Action::Coin1),
            ("Digit6", Action::Coin2),
            ("Digit9", Action::Service),
            ("F2", Action::Test),
        ];
        let custom = (
            HostInput::PadButton {
                player: 2,
                button: "RightShoulder".into(),
            },
            Action::P2Button3,
        );
        let mut bindings = Bindings::default();
        bindings
            .map
            .retain(|(i, _)| !matches!(i, HostInput::Key(_)));
        bindings.map.extend(
            old_keys
                .into_iter()
                .map(|(k, a)| (HostInput::Key(k.into()), a)),
        );
        for (input, _) in &mut bindings.map {
            if let HostInput::PadButton { button, .. } = input
                && button == "North"
            {
                *button = "Select".into();
            }
        }
        bindings.map.push(custom.clone());
        let upgraded: File = toml::from_str(&toml::to_string(&File { bindings }).unwrap()).unwrap();
        let mut expected = Bindings::default();
        expected.map.push(custom);
        assert_eq!(upgraded.bindings.map.len(), expected.map.len());
        for entry in expected.map {
            assert!(upgraded.bindings.map.contains(&entry));
        }
    }
    #[test]
    fn custom_keyboard_is_preserved_and_new_defaults_have_no_p2_keys() {
        #[derive(Serialize, Deserialize)]
        struct File {
            bindings: Bindings,
        }
        let custom = Bindings {
            map: vec![(HostInput::Key("KeyV".into()), Action::P1Button1)],
        };
        let loaded: File = toml::from_str(
            &toml::to_string(&File {
                bindings: custom.clone(),
            })
            .unwrap(),
        )
        .unwrap();
        assert_eq!(loaded.bindings, custom);
        for (input, action) in Bindings::default().map {
            if matches!(input, HostInput::Key(_)) {
                assert!(!matches!(
                    action,
                    Action::P2Up
                        | Action::P2Down
                        | Action::P2Left
                        | Action::P2Right
                        | Action::P2Button1
                        | Action::P2Button2
                        | Action::P2Button3
                        | Action::P2Start
                        | Action::Coin2
                ));
            }
        }
    }

    #[test]
    fn bindings_round_trip_through_toml() {
        #[derive(Serialize, Deserialize)]
        struct Wrapper {
            bindings: Bindings,
        }
        let text = toml::to_string(&Wrapper {
            bindings: Bindings::default(),
        })
        .unwrap();
        let back: Wrapper = toml::from_str(&text).unwrap();
        assert_eq!(back.bindings, Bindings::default());
        let key = HostInput::Key("Digit5".into());
        assert_eq!(
            back.bindings.actions_for(&key).collect::<Vec<_>>(),
            vec![Action::Coin1]
        );
    }
}

/// Analog stick directional policy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StickMode {
    #[default]
    #[serde(rename = "4way")]
    FourWay,
    #[serde(rename = "8way")]
    EightWay,
}

/// Stateful dominant-axis gate. A 15% advantage is needed to change axes.
#[derive(Debug, Default)]
pub struct StickGate {
    horizontal: Option<bool>,
}
impl StickGate {
    /// Returns [horizontal, vertical] in -1..=1; positive Y points down.
    pub fn update(&mut self, x: f32, y: f32, mode: StickMode, deadzone: f32) -> [i8; 2] {
        let deadzone = if deadzone.is_finite() {
            deadzone.clamp(0.0, 1.0)
        } else {
            0.35
        };
        if !x.is_finite() || !y.is_finite() || x.abs().max(y.abs()) <= deadzone {
            self.horizontal = None;
            return [0, 0];
        }
        let direction = |v: f32| {
            if v.abs() <= deadzone {
                0
            } else if v > 0.0 {
                1
            } else {
                -1
            }
        };
        if mode == StickMode::EightWay {
            return [direction(x), direction(y)];
        }
        let horizontal = match self.horizontal {
            Some(true) if x.abs() > deadzone && y.abs() <= x.abs() * 1.15 => true,
            Some(false) if y.abs() > deadzone && x.abs() <= y.abs() * 1.15 => false,
            _ => x.abs() >= y.abs(),
        };
        self.horizontal = Some(horizontal);
        if horizontal {
            [direction(x), 0]
        } else {
            [0, direction(y)]
        }
    }
}

#[cfg(test)]
mod stick_tests {
    use super::*;
    #[test]
    fn deadzone_diagonal_and_hysteresis() {
        let mut gate = StickGate::default();
        assert_eq!(gate.update(0.2, -0.3, StickMode::FourWay, 0.35), [0, 0]);
        assert_eq!(gate.update(0.8, -0.8, StickMode::FourWay, 0.35), [1, 0]);
        assert_eq!(gate.update(0.78, -0.81, StickMode::FourWay, 0.35), [1, 0]);
        assert_eq!(gate.update(0.6, -0.9, StickMode::FourWay, 0.35), [0, -1]);
        assert_eq!(gate.update(0.8, -0.8, StickMode::EightWay, 0.35), [1, -1]);
        assert_eq!(gate.update(0.0, 0.0, StickMode::FourWay, 0.35), [0, 0]);
        assert_eq!(gate.update(-0.9, 0.5, StickMode::FourWay, 0.35), [-1, 0]);
        assert_eq!(gate.update(0.36, 0.34, StickMode::FourWay, 0.35), [1, 0]);
        assert_eq!(gate.update(0.34, 0.36, StickMode::FourWay, 0.35), [0, 1]);
    }
}
