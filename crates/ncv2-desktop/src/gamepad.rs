//! Gamepad input through gilrs.  The first two pads seen are players 1
//! and 2.  D-pad directions are reported as `Up`/`Down`/`Left`/`Right`
//! and left-stick directions as `StickUp`/... so both can be bound.

use std::collections::HashSet;

use gilrs::{Axis, Button, EventType, GamepadId, Gilrs};
use ncv2_input::{HostInput, StickGate, StickMode};

pub struct Gamepads {
    gilrs: Gilrs,
    players: [Option<GamepadId>; 2],
    sticks: [[f32; 2]; 2],
    gates: [StickGate; 2],
    mode: StickMode,
    deadzone: f32,
}

impl Gamepads {
    pub fn new(mode: StickMode, deadzone: f32) -> Option<Gamepads> {
        match Gilrs::new() {
            Ok(gilrs) => Some(Gamepads {
                gilrs,
                players: [None; 2],
                sticks: [[0.0; 2]; 2],
                gates: [StickGate::default(), StickGate::default()],
                mode,
                deadzone,
            }),
            Err(e) => {
                eprintln!("gamepads unavailable: {e}");
                None
            }
        }
    }

    fn player(&mut self, id: GamepadId) -> Option<u8> {
        let slot = self
            .players
            .iter()
            .position(|&pad| pad == Some(id))
            .or_else(|| self.players.iter().position(Option::is_none))?;
        self.players[slot] = Some(id);
        Some(slot as u8 + 1)
    }

    /// Drain pending events into the held host inputs.
    pub fn poll(&mut self, held: &mut HashSet<HostInput>) {
        while let Some(event) = self.gilrs.next_event() {
            if matches!(event.event, EventType::Disconnected) {
                if let Some(slot) = self.players.iter().position(|&pad| pad == Some(event.id)) {
                    self.players[slot] = None;
                    self.sticks[slot] = [0.0; 2];
                    self.gates[slot] = StickGate::default();
                    let player = slot as u8 + 1;
                    held.retain(|input| match input {
                        HostInput::PadButton { player: owner, .. }
                        | HostInput::PadDirection { player: owner, .. } => *owner != player,
                        HostInput::Key(_) => true,
                    });
                }
                continue;
            }
            let Some(player) = self.player(event.id) else {
                continue;
            };
            let direction = |name: &str| HostInput::PadDirection {
                player,
                direction: name.to_owned(),
            };
            let mut report = |input, down| {
                if down {
                    held.insert(input);
                } else {
                    held.remove(&input);
                }
            };
            match event.event {
                EventType::ButtonPressed(button, _) | EventType::ButtonReleased(button, _) => {
                    let down = matches!(event.event, EventType::ButtonPressed(..));
                    let input = match button {
                        Button::DPadUp => direction("Up"),
                        Button::DPadDown => direction("Down"),
                        Button::DPadLeft => direction("Left"),
                        Button::DPadRight => direction("Right"),
                        other => HostInput::PadButton {
                            player,
                            button: format!("{other:?}"),
                        },
                    };
                    report(input, down);
                }
                EventType::AxisChanged(axis @ (Axis::LeftStickX | Axis::LeftStickY), value, _) => {
                    let slot = usize::from(player - 1);
                    self.sticks[slot][usize::from(axis == Axis::LeftStickY)] = value;
                    let [x, y] = self.sticks[slot];
                    let [x, y] = self.gates[slot].update(x, -y, self.mode, self.deadzone);
                    for (name, down) in [
                        ("StickLeft", x < 0),
                        ("StickRight", x > 0),
                        ("StickUp", y < 0),
                        ("StickDown", y > 0),
                    ] {
                        report(direction(name), down);
                    }
                }
                _ => {}
            }
        }
    }
}
