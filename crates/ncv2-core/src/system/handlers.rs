//! The system's own tasks (handlers shared by every game).

use ncv2_rom::RomSet;

use super::{Machine, PartialTasks, credits, sprites, tasks, video};
use crate::program::DataError;
use crate::sound::SoundChannels;

/// Root task, steady state (`0x26e8`): step the system random generator.
pub const ROOT_IDLE: u32 = 0x26e8;
/// VDP shadow task (`0x271a`).
pub const SHADOW_TASK: u32 = 0x271a;
/// Sprite builder (`0x13fd6`).
pub const SPRITE_BUILDER: u32 = 0x13fd6;
/// Coins and credits (`0x14172`).
pub const COIN_TASK: u32 = 0x14172;

/// Native system task handlers.
#[derive(Debug, Clone)]
pub struct SystemTasks {
    pub sound: SoundChannels,
    program: std::sync::Arc<[u8]>,
}

impl SystemTasks {
    pub fn new(roms: &RomSet) -> Result<SystemTasks, DataError> {
        super::verify_rom(roms)?;
        Ok(SystemTasks {
            sound: SoundChannels::extract(roms)?,
            program: roms.maincpu.clone().into(),
        })
    }
}

impl PartialTasks for SystemTasks {
    fn try_run(&mut self, machine: &mut Machine, handler: u32, task: u32) -> bool {
        match handler {
            0x36dc => super::palette_fade::fade_out(machine, &self.program, task),
            0x3726 => super::palette_fade::fade_in(machine, &self.program, task),
            ROOT_IDLE => {
                tasks::random(&mut machine.ram);
            }
            SHADOW_TASK => {
                video::build_shadow(&mut machine.ram);
                let low = if machine.ram.w(super::global(156)) == 0 {
                    ((machine.ram.w(super::global(102)) & 7)
                        | ((machine.ram.w(super::global(104)) & 7) << 4))
                        << 8
                } else {
                    machine.ram.w(super::global(172))
                };
                machine.residue.d[1] = (machine.residue.d[1] & 0xffff0000) | u32::from(low);
                // MOVE.W #1,D3 at 0x278c survives both affine branches.
                machine.residue.d[3] = (machine.residue.d[3] & 0xffff0000) | 1;
                machine.residue.d[4] = (machine.residue.d[4] & 0xffff0000) | 7;
                machine.residue.d[7] = 0;
            }
            SPRITE_BUILDER => sprites::build_with_residue(machine),
            COIN_TASK => credits::coin_task(machine, &self.sound, task),
            _ => return false,
        }
        true
    }

    fn try_hook(&mut self, _machine: &mut Machine, _hook: u32) -> bool {
        false
    }
}
