//! Continue prompt objects (0x94c5e..0x94d92), inferred from their countdown parent.
//! Task +58 is speed, +62 deceleration, +68 the stopping coordinate, +74/+76
//! animation clocks, +116 exit speed. Parent +98 requests exit; phase 8 holds.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};

/// Task continuation address.
const HANDLER: u32 = 28;
/// Parent controller pointer.
const PARENT: u32 = 12;
/// Fixed-point horizontal position.
const X: u32 = 36;
/// Sprite offset animated by the prompt.
const X_OFFSET: u32 = 42;
/// Sprite code word.
const CODE: u32 = 46;
/// Current speed and per-frame deceleration.
const SPEED: u32 = 58;
const DECEL: u32 = 62;
/// Stopping horizontal coordinate.
const STOP: u32 = 68;
/// Animation delay and table index.
const TIMER: u32 = 74;
const FRAME: u32 = 76;
/// Speed restored when the prompt exits.
const EXIT_SPEED: u32 = 116;
/// Parent countdown digit and exit flag.
const DIGIT: u32 = 88;
const LEAVE: u32 = 98;
/// Continue scene phase.
const PHASE: u32 = 0x406ee2;

pub const HANDLERS: &[Native] = &[
    Native::new(0x94c5e, enter),
    Native::new(0x94c8c, animate),
    Native::new(0x94d0a, exit),
    Native::new(0x94d2c, digit_enter),
    Native::new(0x94d5a, digit),
];
/// Routine 0x94c5e: decelerate a letter and start its idle animation.
pub fn enter(m: &mut Machine, p: &Program, t: u32) {
    if approach(m, t) {
        m.ram.set_l(t + HANDLER, 0x94c8c);
        animate(m, p, t);
    }
}
/// Routines 0x94c5e / 0x94d2c: fixed-point motion and word deceleration.
fn approach(m: &mut Machine, t: u32) -> bool {
    let speed = m.ram.w(t + SPEED);
    let pos = m.ram.l(t + X).wrapping_sub(u32::from(speed) << 8);
    m.ram.set_l(t + X, pos);
    let decelerated = speed.wrapping_sub(m.ram.w(t + DECEL));
    let next = if decelerated as i16 >= 0 {
        decelerated
    } else {
        0
    };
    m.residue.d[1] = if decelerated as i16 >= 0 {
        (m.residue.d[1] & 0xffff0000) | u32::from(next)
    } else {
        0
    };
    m.ram.set_w(t + SPEED, next);
    (m.ram.w(t + X) as i16) <= m.ram.w(t + STOP) as i16
}
/// Routine 0x94c8c: animate until the parent or game phase requests exit.
pub fn animate(m: &mut Machine, p: &Program, t: u32) {
    let old_timer = m.ram.w(t + TIMER);
    let timer = old_timer.wrapping_sub(1);
    m.ram.set_w(t + TIMER, timer);
    if old_timer as i16 > 1 {
        return;
    }
    m.ram.set_w(t + TIMER, 4);
    let index = m.ram.w(t + FRAME);
    m.ram.set_w(t + FRAME, index.wrapping_add(2));
    let mut size = p.w(0x94cdc_u32.wrapping_add_signed(i32::from(index as i16)));
    if (size as i16) < 0 {
        m.ram.set_w(t + FRAME, 2);
        size = p.w(0x94cdc);
    }
    m.ram.set_w(t + X_OFFSET, size);
    leave_if_requested(m, t);
}
/// Routine 0x94ccc / 0x94d84: switch to accelerating exit motion.
fn leave_if_requested(m: &mut Machine, t: u32) {
    let parent = m.ram.l(t + PARENT);
    if m.ram.w(parent + LEAVE) != 0 || m.ram.w(PHASE) != 8 {
        m.ram.set_l(t + HANDLER, 0x94d0a);
        m.ram.set_w(t + SPEED, m.ram.w(t + EXIT_SPEED));
    }
}
/// Routine 0x94d0a: accelerate off screen and remove the object.
pub fn exit(m: &mut Machine, _: &Program, t: u32) {
    let speed = u32::from(m.ram.w(t + SPEED)) << 8;
    m.ram.set_l(t + X, m.ram.l(t + X).wrapping_sub(speed));
    m.ram.set_w(t + SPEED, m.ram.w(t + SPEED).wrapping_add(12));
    if m.ram.w(t + X) as i16 <= -310 {
        tasks::kill(&mut m.ram, t).unwrap();
    }
}
/// Routine 0x94d2c: decelerate the countdown digit into place.
pub fn digit_enter(m: &mut Machine, p: &Program, t: u32) {
    if approach(m, t) {
        m.ram.set_l(t + HANDLER, 0x94d5a);
        digit(m, p, t);
    }
}
/// Routine 0x94d5a: reflect the parent's current countdown digit.
pub fn digit(m: &mut Machine, _: &Program, t: u32) {
    let parent = m.ram.l(t + PARENT);
    let value = (m.ram.w(parent + DIGIT) as i16).max(0) as u16;
    m.ram.set_w(t + CODE, value.wrapping_add(192));
    leave_if_requested(m, t);
}
