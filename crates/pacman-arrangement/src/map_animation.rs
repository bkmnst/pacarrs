//! Map animations (inferred), routines 0x9f182, 0x9f192 and 0x9f218.
//! The byte at the task's +66 pointer controls lifetime; +72 supplies the
//! geometry offset. Animation cursors and delays occupy +74..+78.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};
use tasks::fields::HANDLER;
/// Game phase.
const PHASE: u32 = 0x406ee2;
/// Frame counter.
const FRAMES: u32 = 0x406e66;
/// Lifetime-control byte pointer.
const CONTROL: u32 = 66;
/// Base geometry byte.
const BASE: u32 = 72;
/// Animation cursor and startup/lifetime word.
const CURSOR: u32 = 74;
const TIME: u32 = 76;
/// Animation delay byte.
const DELAY: u32 = 78;
/// Geometry byte animated by the table.
const GEOMETRY: u32 = 43;
/// Horizontal position word.
const X: u32 = 36;
/// Visibility word.
const VISIBLE: u32 = 52;
pub const HANDLERS: &[Native] = &[
    Native::new(0x9f1f2, depart),
    Native::new(0x9f182, wait),
    Native::new(0x9f192, animate),
    Native::new(0x9f218, expire),
];
/// Routine 0x9f182: count down before entering the repeating animation.
pub fn wait(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.w(t + TIME);
    m.ram.set_w(t + TIME, old.wrapping_sub(1));
    if old as i16 > 1 {
        return;
    }
    m.ram.set_l(t + HANDLER, 0x9f192);
    animate(m, p, t);
}
/// Routine 0x9f192: animate while the map byte remains active.
pub fn animate(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(PHASE) {
        8 => return,
        12 => {
            m.ram.set_l(t + HANDLER, 0x9f1f2);
            m.ram.set_w(t + X, m.ram.w(t + X).wrapping_sub(6));
            depart(m, p, t);
            return;
        }
        _ => (),
    }
    if m.ram.b(m.ram.l(t + CONTROL)) & 0xf8 == 0 {
        tasks::kill(&mut m.ram, t).unwrap();
        return;
    }
    // SUBQ's signed branch uses the pre-decrement value, including overflow.
    let old = m.ram.b(t + DELAY);
    m.ram.set_b(t + DELAY, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    m.ram.set_b(t + DELAY, 4);
    let mut index = m.ram.w(t + CURSOR);
    let reset = (p.b(0x9f206_u32.wrapping_add_signed(i32::from(index as i16))) as i8) < 0;
    let value = frame(p, &mut index);
    m.residue.d[1] = if reset {
        0
    } else {
        m.residue.d[1] & 0xffff0000
    };
    m.residue.d[1] |= u32::from(index.wrapping_add(1));
    m.ram
        .set_b(t + GEOMETRY, value.wrapping_add(m.ram.b(t + BASE)));
    m.ram.set_w(t + CURSOR, index.wrapping_add(1));
}
/// Routine 0x9f1f2: move out of the screen during the ending.
fn depart(m: &mut Machine, _: &Program, t: u32) {
    let x = m.ram.w(t + X).wrapping_sub(6);
    m.ram.set_w(t + X, x);
    if (x as i16) < -310 {
        tasks::kill(&mut m.ram, t).unwrap();
    }
}
/// Routine 0x9f206 table lookup, including its negative sentinel.
fn frame(p: &Program, index: &mut u16) -> u8 {
    let value = p.b(0x9f206_u32.wrapping_add_signed(i32::from(*index as i16)));
    if value as i8 >= 0 {
        value
    } else {
        *index = 0;
        p.b(0x9f206)
    }
}
/// Routine 0x9f218: animate, blink near expiry, then free the task.
pub fn expire(m: &mut Machine, p: &Program, t: u32) {
    let time = m.ram.w(t + CURSOR).wrapping_add(1);
    m.ram.set_w(t + CURSOR, time);
    if time as i16 > 210 {
        tasks::kill(&mut m.ram, t).unwrap();
        return;
    }
    if time as i16 > 170 {
        let visible = m.ram.w(FRAMES) & 1;
        m.ram.set_w(t + VISIBLE, visible);
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(visible);
    }
    let old = m.ram.b(t + DELAY);
    m.ram.set_b(t + DELAY, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    m.ram.set_b(t + DELAY, 3);
    let mut index = m.ram.w(t + TIME);
    let reset = (p.b(0x9f206_u32.wrapping_add_signed(i32::from(index as i16))) as i8) < 0;
    let value = frame(p, &mut index);
    m.residue.d[1] = if reset {
        0
    } else {
        m.residue.d[1] & 0xffff0000
    };
    m.residue.d[1] |= u32::from(index.wrapping_add(1));
    m.ram.set_w(t + TIME, index.wrapping_add(1));
    m.ram.set_b(t + GEOMETRY, value);
}
