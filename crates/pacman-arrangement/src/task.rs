//! Task helpers shared by the Arrangement's handlers.

use ncv2_core::system::Machine;
use ncv2_core::system::tasks::{self, fields};

use crate::program::Program;
use crate::vdp;

/// Handler that does nothing (`0x8426a`, a bare `rts`): where a task is
/// parked after [`overflow`].
pub const PARKED: u32 = 0x8426a;
/// The parked task's previous handler.
pub const PARKED_HANDLER: u32 = 124;
/// Message drawn by [`overflow`].
const OVERFLOW_TEXT: u32 = 0x8426c;

/// Routine `0x84234`: no free task block.  Draw the error message and park
/// the task that tried to spawn.
pub fn overflow(machine: &mut Machine, program: &Program, task: u32) {
    vdp::set(machine, 0, 24);
    vdp::set(machine, 1, 12);
    vdp::text_up(machine, program, OVERFLOW_TEXT);
    let ram = &mut machine.ram;
    ram.set_l(task + PARKED_HANDLER, ram.l(task + fields::HANDLER));
    ram.set_l(task + fields::HANDLER, PARKED);
}

/// Spawn a child of `parent` (routine `0x3350`) with handler `handler` and
/// the 8-byte name stored in the program at `name`.  On overflow the
/// original jumps to `0x84234` and the calling handler ends: `None`.
pub fn spawn(
    machine: &mut Machine,
    program: &Program,
    parent: u32,
    kind: u16,
    handler: u32,
    name: u32,
) -> Option<u32> {
    let Some(block) = tasks::spawn(&mut machine.ram, parent, kind) else {
        overflow(machine, program, parent);
        return None;
    };
    let ram = &mut machine.ram;
    ram.set_l(block + fields::HANDLER, handler);
    for (i, &byte) in program.bytes(name, 8).iter().enumerate() {
        ram.set_b(block + fields::NAME + i as u32, byte);
    }
    Some(block)
}
