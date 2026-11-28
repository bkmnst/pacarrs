//! Round-start delays and sound cue (`0x9e79a..0x9e8b4`, inferred).

use crate::{Native, program::Program, task};
use ncv2_core::{
    sound,
    system::{Machine, global},
};

/// Countdown and saved handler shared by these delay states.
const TIMER: u32 = 40;
const SAVED: u32 = 32;
/// Round number.
const ROUND: u32 = 0x406ee4;

pub const HANDLERS: &[Native] = &[Native::new(0x9e79a, cue), Native::new(0x9e84a, finish)];

/// Routine `0x9e79a`: restore the saved state and play a round-start cue.
pub fn cue(machine: &mut Machine, program: &Program, task: u32) {
    let r = &mut machine.ram;
    let timer = r.w(task + TIMER).wrapping_sub(1);
    r.set_w(task + TIMER, timer);
    if timer != 0 {
        return;
    }
    r.set_l(task + 28, r.l(task + SAVED));
    let code = if r.w(ROUND) == 1 { 384 } else { 385 };
    r.set_w(task + 50, code);
    if r.b(global(195)) & 1 == 0 {
        let channels = sound::SoundChannels::from_table(std::array::from_fn(|i| {
            program.b(0x1481e + i as u32)
        }));
        sound::request(r, &channels, code | 0x4000);
    }
    r.set_l(task + SAVED, r.l(task + 28));
    r.set_l(task + 28, 0x9e84a);
    r.set_w(task + TIMER, 12);
}

/// Routine `0x9e84a`: enable play and optionally spawn the demo task.
pub fn finish(machine: &mut Machine, program: &Program, current: u32) {
    let r = &mut machine.ram;
    let timer = r.w(current + TIMER).wrapping_sub(1);
    r.set_w(current + TIMER, timer);
    if timer != 0 {
        return;
    }
    r.set_l(current + 28, 0x97350);
    r.set_w(global(212), 1);
    if r.w(global(182)) != 0 {
        let parent = r.l(current + 12);
        task::spawn(machine, program, parent, 2, 0x87d42, 0x9e89c);
    }
}
