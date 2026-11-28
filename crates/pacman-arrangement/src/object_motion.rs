//! Object arrival, synchronization and departure (`0x9f03c..0x9f17a`).
//! The purpose of these animation states is inferred from their movement.
//! Positions are 16.16 fixed point; comparisons use their integer words.

use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};

/// Integer Y and X, respectively; fractional words follow each.
const Y: u32 = 32;
const X: u32 = 36;
/// Arrival destination coordinates.
const TARGET_Y: u32 = 66;
const TARGET_X: u32 = 68;
/// Signed movement magnitude, scaled by the direction vector.
const SPEED: u32 = 58;
/// Signed direction components.
const VECTOR_Y: u32 = 80;
const VECTOR_X: u32 = 82;
/// Countdown shared by animation states.
const TIMER: u32 = 74;
/// Selects the direction of departure and arrival bobbing.
const DIRECTION: u32 = 54;
/// Visibility word.
const VISIBLE: u32 = 52;
/// Parent's count of arrived children and expected total.
const ARRIVED: u32 = 124;
const EXPECTED: u32 = 126;

pub const HANDLERS: &[Native] = &[
    Native::new(0x9f03c, approach),
    Native::new(0x9f0c6, settle),
    Native::new(0x9f0f0, wait),
    Native::new(0x9f10e, drift),
    Native::new(0x9f132, depart),
];

/// Routine `0x9f03c`: move toward the destination and decelerate nearby.
pub fn approach(machine: &mut Machine, _: &Program, task: u32) {
    machine.residue.d[3] = 6; // MOVEQ shift count at 0x9f03c.
    let r = &mut machine.ram;
    let speed = i32::from(r.w(task + SPEED) as i16);
    let dy = (speed * i32::from(r.w(task + VECTOR_Y) as i16)) >> 6;
    let dx = (speed * i32::from(r.w(task + VECTOR_X) as i16)) >> 6;
    r.set_l(task + Y, r.l(task + Y).wrapping_sub(dy as u32) & 0xffffff);
    r.set_l(task + X, r.l(task + X).wrapping_sub(dx as u32));
    let delta = r.w(task + Y).wrapping_sub(r.w(task + TARGET_Y));
    if delta.wrapping_sub(32).overflowing_add(64).1 {
        let speed = r.w(task + SPEED).wrapping_sub(128);
        r.set_w(task + SPEED, if (speed as i16) < 256 { 256 } else { speed });
    } else {
        r.set_w(task + SPEED, r.w(task + SPEED).wrapping_sub(16));
    }
    let near_y = delta.wrapping_sub(2).overflowing_add(4).1;
    let near_x = r
        .w(task + X)
        .wrapping_sub(r.w(task + TARGET_X))
        .wrapping_sub(3)
        .overflowing_add(6)
        .1;
    if near_y && near_x {
        r.set_w(task + X, r.w(task + TARGET_X));
        r.set_w(task + Y, r.w(task + TARGET_Y));
        r.set_l(task + 28, 0x9f0c6);
        r.set_w(task + TIMER, 5);
    }
    machine.residue.d[1] = dy as u32;
}

/// Routine `0x9f0c6`: bob for six calls, then notify the parent.
pub fn settle(machine: &mut Machine, _: &Program, task: u32) {
    let r = &mut machine.ram;
    let timer = r.w(task + TIMER).wrapping_sub(1);
    r.set_w(task + TIMER, timer);
    if (timer as i16) < 0 {
        let parent = r.l(task + tasks::fields::PARENT);
        r.set_w(parent + ARRIVED, r.w(parent + ARRIVED).wrapping_add(1));
        r.set_l(task + 28, 0x9f0f0);
    } else {
        let delta = if r.w(task + DIRECTION) == 0 {
            2
        } else {
            0xfffe
        };
        r.set_w(task + Y, r.w(task + Y).wrapping_add(delta));
    }
}

/// Routine `0x9f0f0`: wait for all siblings, then start drifting.
pub fn wait(machine: &mut Machine, program: &Program, task: u32) {
    let r = &mut machine.ram;
    let parent = r.l(task + tasks::fields::PARENT);
    if r.w(parent + EXPECTED) != r.w(parent + ARRIVED) {
        return;
    }
    r.set_l(task + 28, 0x9f10e);
    r.set_w(task + TIMER, 48);
    drift(machine, program, task);
}

/// Routine `0x9f10e`: move X on alternate calls, then start departure.
pub fn drift(machine: &mut Machine, _: &Program, task: u32) {
    let r = &mut machine.ram;
    if r.w(task + TIMER) & 1 != 0 {
        r.set_w(task + X, r.w(task + X).wrapping_add(1));
    }
    let timer = r.w(task + TIMER).wrapping_sub(1);
    r.set_w(task + TIMER, timer);
    if (timer as i16) <= 0 {
        r.set_l(task + 28, 0x9f132);
        r.set_w(task + SPEED, 64);
    }
}

/// Routine `0x9f132`: accelerate offscreen, flickering at higher speeds.
pub fn depart(machine: &mut Machine, _: &Program, task: u32) {
    let r = &mut machine.ram;
    let speed = r.w(task + SPEED);
    if (speed as i16) > 640 {
        r.set_b(
            task + VISIBLE + 1,
            if r.w(task + VISIBLE) == 0 { 255 } else { 0 },
        );
    }
    r.set_w(task + SPEED, speed.wrapping_add(80));
    let step = (i32::from(speed as i16) as u32) << 8;
    let done = if r.w(task + DIRECTION) == 0 {
        r.set_l(task + Y, r.l(task + Y).wrapping_sub(step));
        (r.w(task + Y) as i16) < 0
    } else {
        r.set_l(task + Y, r.l(task + Y).wrapping_add(step));
        (r.w(task + Y) as i16) > 264
    };
    if done {
        tasks::kill(&mut machine.ram, task).expect("object task can be killed");
    }
}
