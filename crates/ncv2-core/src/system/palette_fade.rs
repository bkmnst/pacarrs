//! Shared palette fades (`0x3590`, `0x35ea`, `0x3624`, `0x3652`,
//! `0x36dc`, `0x3726`). Verified fields: task +54 initialization flag,
//! +56 source palette, +58 destination, +60 step, +62 accumulator.
//! Global +72 marks dirty palettes; colours are written at 0x409000.
//! Fade-in deliberately retains the accumulator already in the task.

use super::{Machine, global, tasks};

const INITIALIZED: u32 = 54;
const SOURCE: u32 = 56;
const DESTINATION: u32 = 58;
const STEP: u32 = 60;
const FACTOR: u32 = 62;
const FULL: u16 = 0x4000;

/// Routine 0x3590 (including 0x35ea): scale 48 colour components.
/// The helper preserves all registers it uses.
pub fn scale(m: &mut Machine, program: &[u8], source: u16, destination: u16, factor: u16) {
    let group = u32::from(destination & 15);
    m.ram.set_w(global(72), m.ram.w(global(72)) | (1 << group));
    let source = (0x37fci32 + i32::from(source as i16) * 48) as usize;
    let factor = factor.wrapping_mul(4);
    for i in 0..24 {
        let high = u16::from(program[source + 2 * i]).wrapping_mul(factor);
        let low = u16::from(program[source + 2 * i + 1]).wrapping_mul(factor) >> 8;
        m.ram
            .set_w(0x409000 + group * 48 + i as u32 * 2, (high & 0xff00) | low);
    }
}

/// Routine 0x3624: spawn a fade toward zero. D0-D3 are preserved.
pub fn spawn_out(
    m: &mut Machine,
    parent: u32,
    source: u16,
    destination: u16,
    step: u16,
) -> Option<u32> {
    spawn(m, parent, source, destination, step, 0x36dc)
}

/// Routine 0x3652: spawn a fade toward 0x4000. D0-D3 are preserved.
pub fn spawn_in(
    m: &mut Machine,
    parent: u32,
    source: u16,
    destination: u16,
    step: u16,
) -> Option<u32> {
    spawn(m, parent, source, destination, step, 0x3726)
}

fn spawn(
    m: &mut Machine,
    parent: u32,
    source: u16,
    destination: u16,
    step: u16,
    handler: u32,
) -> Option<u32> {
    let child = tasks::spawn(&mut m.ram, parent, 2)?;
    m.residue.a[4] = child;
    m.ram.set_l(child + tasks::fields::HANDLER, handler);
    for (offset, value) in [(SOURCE, source), (DESTINATION, destination), (STEP, step)] {
        m.ram.set_w(child + offset, value);
    }
    Some(child)
}

/// Routine 0x36dc: decrement and clamp the factor, then retire at zero.
pub fn fade_out(m: &mut Machine, program: &[u8], task: u32) {
    step(m, program, task, false);
}

/// Routine 0x3726: increment and clamp the factor, then retire at 0x4000.
pub fn fade_in(m: &mut Machine, program: &[u8], task: u32) {
    step(m, program, task, true);
}

fn step(m: &mut Machine, program: &[u8], task: u32, rising: bool) {
    if m.ram.w(task + INITIALIZED) == 0 {
        if !rising {
            m.ram.set_w(task + FACTOR, FULL);
        }
        m.ram.set_w(task + INITIALIZED, 1);
    }
    let old = m.ram.w(task + FACTOR);
    let delta = m.ram.w(task + STEP);
    let value = if rising {
        let value = old.wrapping_add(delta);
        if (value.wrapping_sub(FULL) as i16) >= 0 {
            FULL
        } else {
            value
        }
    } else {
        let value = old.wrapping_sub(delta);
        if (value as i16) < 0 { 0 } else { value }
    };
    m.ram.set_w(task + FACTOR, value);
    let destination = m.ram.w(task + DESTINATION);
    scale(m, program, m.ram.w(task + SOURCE), destination, value >> 8);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(destination);
    m.residue.d[2] = (m.residue.d[2] & 0xffff0000) | u32::from(value >> 8);
    if value == if rising { FULL } else { 0 } {
        tasks::kill(&mut m.ram, task).expect("palette fade has no children");
    }
}
