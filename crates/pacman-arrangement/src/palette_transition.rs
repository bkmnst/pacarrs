//! Palette transition task states (`0x9ee28..0x9f03c`).
//! Task-local field meanings are inferred from the arithmetic and accesses.

use crate::{Native, palette, program::Program};
use ncv2_core::system::{Machine, Residue, global, tasks};

/// Task palette group and fade level.
const GROUP: u32 = 42;
const LEVEL: u32 = 56;
/// Fade ramp byte and transition countdown.
const RAMP: u32 = 79;
const TIMER: u32 = 74;
/// Saved palette byte offset and target palette pointer.
const OFFSET: u32 = 92;
const TARGET: u32 = 116;
/// Number of arrived children and expected total.
const ARRIVED: u32 = 124;
const EXPECTED: u32 = 126;
/// Palette group indices in ROM and per-frame gate in RAM.
const GROUP_TABLE: u32 = 0x406b62;
const FRAME_GATE: u32 = 0x408054;
const SOURCE: u32 = 0x406800;
const OUTPUT: u32 = 0x409000;
const LEVELS: u32 = 0x406b00;

pub const HANDLERS: &[Native] = &[
    Native {
        inherited: Residue {
            d: [0, 0x80000000, 0, 0, 0, 0, 0, 0],
            ..Residue::NONE
        },
        ..Native::new(0x9ee28, blend)
    },
    Native::new(0x9eebe, fade),
];

/// Routine `0x9ef24`: update the shared fade ramp once per frame.
/// Killing the task still returns to the caller, which continues its writes.
pub fn refresh(machine: &mut Machine, program: &Program, task: u32) {
    if machine.ram.w(FRAME_GATE) != 0 {
        return;
    }
    let ramp = machine.ram.b(task + RAMP);
    let sign = machine.residue.d[1] >> 31 != 0;
    let r = &mut machine.ram;
    r.set_w(FRAME_GATE, 0xffff);
    palette::transform(r, ramp, 1, 0x406c1d, 0x4068b7, sign);
    if r.w(global(182)) == 0 {
        r.set_b(LEVELS + 3, 255);
    } else {
        for group in [0, 1, 3] {
            r.set_b(LEVELS + group, ramp);
        }
    }
    r.set_b(LEVELS + 2, ramp);
    let table = r.l(GROUP_TABLE);
    let mut last = 0;
    for i in 0..5 {
        last = program.b(table + i);
        r.set_b(LEVELS + u32::from(last), ramp);
    }
    let group = program.b(table + 5) as i8 as i16;
    // MOVE.W at 0x9efa6 precedes the second transform.
    machine.residue.d[3] = (machine.residue.d[3] & 0xffff0000) | u32::from(group as u16);
    let at = LEVELS.wrapping_add_signed(i32::from(group));
    r.set_b(at, 128);
    r.set_b(at + 16, 0);
    let offset = u32::from(group as u16) * 48;
    palette::transform(r, ramp, 6, 0x406b66 + offset, SOURCE + offset, false);
    for i in [6, 7, 32, 33, 34, 35] {
        last = program.b(table + i);
        r.set_b(LEVELS + u32::from(last), ramp);
    }
    machine.residue.d[1] = u32::from(last);
    machine.residue.d[2] = u32::from(ramp);
    if r.w(task + tasks::fields::CHILDREN) != 0 {
        return;
    }
    for i in 0..16 {
        r.set_b(LEVELS + i, 128);
        r.set_b(LEVELS + 16 + i, 0);
    }
    tasks::kill(r, task).expect("palette task can be killed");
}

/// Routine `0x9ee28`: finish the ramp, then blend after children arrive.
pub fn blend(machine: &mut Machine, program: &Program, task: u32) {
    let ramp = machine.ram.b(task + RAMP).wrapping_add(1);
    if ramp != 0 {
        let next = ramp.wrapping_add(4);
        let finished = next & 128 != 0;
        machine
            .ram
            .set_b(task + RAMP, if finished { 128 } else { next });
        if machine.ram.w(LEVELS + 2) != 0x8080 {
            refresh(machine, program, task);
        }
        if finished {
            machine.ram.set_b(task + RAMP, 255);
        }
    }
    let r = &mut machine.ram;
    if r.w(task + ARRIVED) != r.w(task + EXPECTED) {
        return;
    }
    let offset = i32::from(r.w(task + OFFSET) as i16);
    palette::interpolate(
        r,
        program,
        7,
        r.w(task + LEVEL) as u8,
        SOURCE.wrapping_add_signed(offset),
        r.l(task + TARGET),
        OUTPUT.wrapping_add_signed(offset),
    );
    let mask = 1u32 << (r.w(task + GROUP) & 31);
    machine.residue.d[1] = mask;
    r.set_w(global(72), r.w(global(72)) | mask as u16);
    let next = r.b(task + LEVEL + 1).wrapping_add(2);
    r.set_b(task + LEVEL + 1, next);
    if next >= 224 {
        r.set_w(task + LEVEL, 0);
        r.set_l(task + 28, 0x9eebe);
        r.set_w(task + TIMER, 1);
    }
}

/// Routine `0x9eebe`: fade the output palette, then die without children.
pub fn fade(machine: &mut Machine, _: &Program, task: u32) {
    let r = &mut machine.ram;
    let timer = r.w(task + TIMER).wrapping_sub(1);
    r.set_w(task + TIMER, timer);
    if (timer as i16) > 0 {
        return;
    }
    let next = r.w(task + LEVEL).wrapping_add(11);
    let level = 128u16.wrapping_sub(next >> 2);
    let level = if (level as i16) < 0 {
        0
    } else {
        r.set_w(task + LEVEL, next);
        level
    };
    let offset = r.w(task + GROUP).wrapping_mul(48).wrapping_add(21) as i16;
    palette::transform(
        r,
        level as u8,
        8,
        SOURCE.wrapping_add_signed(i32::from(offset)),
        OUTPUT.wrapping_add_signed(i32::from(offset)),
        machine.residue.d[1] >> 31 != 0,
    );
    let mask = 1u32 << (r.w(task + GROUP) & 31);
    machine.residue.d[1] = mask;
    r.set_w(global(72), r.w(global(72)) | mask as u16);
    if r.w(task + tasks::fields::CHILDREN) == 0 {
        tasks::kill(r, task).expect("palette task can be killed");
    }
}
