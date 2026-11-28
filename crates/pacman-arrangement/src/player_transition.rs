//! Scripted player movement transitions (inferred), 0x95d1a..0x95e00.
use crate::{Native, program::Program, transformation};
use ncv2_core::system::{Machine, Residue};
/// Direction byte, pulse amplitude, script pointer and delay byte.
const DIRECTION: u32 = 64;
const PULSE: u32 = 96;
const SCRIPT: u32 = 120;
const DELAY: u32 = 78;
const INHERITED: Residue = Residue {
    d: [0, 0x80000000, 0, 0, 0, 0, 0, 0],
    ..Residue::NONE
};
pub const HANDLERS: &[Native] = &[
    Native {
        inherited: INHERITED,
        ..Native::new(0x95d1a, begin_y)
    },
    Native {
        inherited: INHERITED,
        ..Native::new(0x95d44, animate_y)
    },
    Native {
        inherited: INHERITED,
        ..Native::new(0x95dd6, begin_x)
    },
    Native {
        inherited: INHERITED,
        ..Native::new(0x95e00, animate_x)
    },
];
/// Routine 0x95d1a: begin a script that restores Y movement.
pub fn begin_y(m: &mut Machine, p: &Program, t: u32) {
    begin(m, p, t, false);
}
/// Routine 0x95dd6: begin a script that restores X movement.
pub fn begin_x(m: &mut Machine, p: &Program, t: u32) {
    begin(m, p, t, true);
}
/// Routines 0x95d1a/0x95dd6 share script selection and pulse adjustment.
fn begin(m: &mut Machine, p: &Program, t: u32, x: bool) {
    m.ram.set_w(t + PULSE, m.ram.w(t + PULSE).wrapping_sub(6));
    m.ram.set_l(t + 28, if x { 0x95e00 } else { 0x95d44 });
    let direction = m.ram.b(t + DIRECTION);
    let script = if x {
        if direction == 0 { 613790 } else { 613818 }
    } else if direction == 1 {
        613630
    } else {
        613602
    };
    m.ram.set_l(t + SCRIPT, script);
    m.ram.set_b(t + DELAY, 0);
    animate(m, p, t, x);
}
/// Routine 0x95d44: animate the Y transition.
pub fn animate_y(m: &mut Machine, p: &Program, t: u32) {
    animate(m, p, t, false);
}
/// Routine 0x95e00: animate the X transition.
pub fn animate_x(m: &mut Machine, p: &Program, t: u32) {
    animate(m, p, t, true);
}
/// Routines 0x95d44/0x95e00: pulse, read a four-byte record and restore motion.
fn animate(m: &mut Machine, p: &Program, t: u32, x: bool) {
    transformation::pulse(m, p, t);
    let old = m.ram.b(t + DELAY);
    m.ram.set_b(t + DELAY, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    let at = m.ram.l(t + SCRIPT);
    let code = p.b(at);
    if code != 0 {
        m.ram.set_b(t + 47, code);
        m.ram.set_b(t + if x { 43 } else { 41 }, p.b(at + 1));
        m.ram.set_b(t + if x { 41 } else { 43 }, p.b(at + 2));
        m.ram.set_b(t + DELAY, p.b(at + 3));
        m.ram.set_l(t + SCRIPT, at + 4);
        return;
    }
    m.ram.set_l(t + 28, 0x90b4e);
    let direction = m.ram.b(t + DIRECTION);
    m.ram.set_w(
        t + if x { 62 } else { 60 },
        if direction == if x { 2 } else { 3 } {
            1
        } else {
            65535
        },
    );
    m.ram.set_w(t + if x { 60 } else { 62 }, 0);
    m.ram.set_w(t + 82, 1024);
    m.ram.set_w(t + 58, 272);
}
