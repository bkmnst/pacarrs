//! Host cabinet state and the sub-CPU frame exchange.

use ncv2_core::system::{Machine, credits, frame};
use ncv2_input::{Action, CabinetInputs, DipSwitches};

#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    pub held: [u8; 2],
    pub coins: u8,
    pub service: bool,
}

impl From<CabinetInputs> for Controls {
    fn from(inputs: CabinetInputs) -> Self {
        let ports = inputs.ports(DipSwitches::default());
        // Hardware uses active-low controls, P1 in the low byte.
        Self {
            held: (!ports.p1_p2).to_le_bytes(),
            coins: ((!ports.dsw >> 12) & 3) as u8,
            service: inputs.is_down(Action::Service),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct InputMailbox {
    pub controls: Controls,
    previous_coins: u8,
    previous_service: bool,
}

impl frame::SubCpu for InputMailbox {
    fn exchange(&mut self, machine: &mut Machine) {
        let ram = &mut machine.ram;
        for (player, held) in self.controls.held.into_iter().enumerate() {
            let address = frame::SUB_INPUTS + 2 * player as u32;
            let pressed = held & !ram.b(address);
            ram.set_b(address, held);
            ram.set_b(address + 1, pressed);
        }
        let inserted = self.controls.coins & !self.previous_coins;
        for slot in 0..2 {
            if inserted & (1 << slot) != 0 {
                let address = credits::COIN_TOTALS + 2 * slot;
                ram.set_w(address, ram.w(address).wrapping_add(1));
            }
        }
        self.previous_coins = self.controls.coins;
        let service = self.controls.service && !self.previous_service;
        let status = ram.b(frame::SUB_STATUS) & !0x10;
        ram.set_b(frame::SUB_STATUS, status | (u8::from(service) << 4));
        self.previous_service = self.controls.service;
        ram.set_w(frame::HANDSHAKE, 0);
    }
}
