//! Ending object movement (inferred), 0x983e6..0x98564.
//! +66/+68 are destination coordinates, +58 speed, +80/+82 direction
//! factors. The second phase gathers children at Y=128 before launching them.
use crate::{Native, program::Program};
use ncv2_core::system::Machine;
use ncv2_core::system::sprites::fields::{X, Y};
use ncv2_core::system::tasks::fields::{HANDLER, PARENT};
/// Speed, velocity components, target coordinates, timer and launch index.
const SPEED: u32 = 58;
const DY: u32 = 60;
const DX: u32 = 62;
const TARGET_Y: u32 = 66;
const TARGET_X: u32 = 68;
const TIMER: u32 = 74;
const COUNT: u32 = 76;
const INDEX: u32 = 120;
const FACTOR_Y: u32 = 80;
const FACTOR_X: u32 = 82;
const FACING: u32 = 44;
pub const HANDLERS: &[Native] = &[
    Native::new(0x9815c, begin),
    Native::new(0x981b6, create_pair),
    Native::new(0x983e6, approach),
    Native::new(0x98466, bob),
    Native::new(0x98488, wait),
    Native::new(0x984b0, gather),
    Native::new(0x98536, launch),
    Native::new(0x98564, fly),
];
/// Routine 0x983e6: approach a target, slow down and snap on arrival.
pub fn approach(m: &mut Machine, _: &Program, t: u32) {
    m.residue.d[3] = 6; // 0x983e6 MOVEQ #6.
    let speed = i32::from(m.ram.w(t + SPEED) as i16);
    let dy = (speed * i32::from(m.ram.w(t + FACTOR_Y) as i16)) >> 6;
    let dx = (speed * i32::from(m.ram.w(t + FACTOR_X) as i16)) >> 6;
    m.residue.d[1] = dy as u32;
    m.ram
        .set_l(t + Y, m.ram.l(t + Y).wrapping_sub(dy as u32) & 0xffffff);
    m.ram.set_l(t + X, m.ram.l(t + X).wrapping_sub(dx as u32));
    let y = m.ram.w(t + Y);
    let target_y = m.ram.w(t + TARGET_Y);
    if y.wrapping_sub(target_y).wrapping_sub(8) > 65519 {
        let speed = m.ram.w(t + SPEED).wrapping_sub(256);
        m.ram
            .set_w(t + SPEED, if (speed as i16) < 256 { 256 } else { speed });
    }
    if y.wrapping_sub(target_y).wrapping_sub(2) > 65531
        && m.ram
            .w(t + X)
            .wrapping_sub(m.ram.w(t + TARGET_X))
            .wrapping_sub(2)
            > 65531
    {
        m.ram.set_w(t + X, m.ram.w(t + TARGET_X));
        m.ram.set_w(t + Y, target_y);
        m.ram.set_l(t + HANDLER, 0x98466);
        m.ram.set_w(t + TIMER, 16);
    }
}
/// Routine 0x98466: drift every other frame before waiting.
pub fn bob(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.w(t + TIMER);
    if old & 1 == 0 {
        m.ram.set_w(t + X, m.ram.w(t + X).wrapping_add(1));
    }
    let next = old.wrapping_sub(1);
    m.ram.set_w(t + TIMER, next);
    if next as i16 >= 0 {
        return;
    }
    m.ram.set_l(t + HANDLER, 0x98488);
    m.ram.set_w(t + TIMER, 36);
    wait(m, p, t);
}
/// Routine 0x98488: choose a direction toward the gathering point.
pub fn wait(m: &mut Machine, p: &Program, t: u32) {
    let next = m.ram.w(t + TIMER).wrapping_sub(1);
    m.ram.set_w(t + TIMER, next);
    if next as i16 >= 0 {
        return;
    }
    m.ram.set_l(t + HANDLER, 0x984b0);
    let below = (m.ram.w(t + Y).wrapping_sub(128) as i16) < 0;
    m.ram.set_w(t + DY, if below { 5 } else { 65531 });
    gather(m, p, t);
}
/// Routine 0x984b0: gather at Y=128, reserving a parent's launch slot.
pub fn gather(m: &mut Machine, _: &Program, t: u32) {
    let speed = m.ram.w(t + DY);
    let y = m.ram.w(t + Y).wrapping_add(speed);
    m.ram.set_w(t + Y, y);
    if (speed as i16 >= 0 && y as i16 >= 128) || ((speed as i16) < 0 && y as i16 <= 128) {
        let parent = m.ram.l(t + PARENT);
        let index = m.ram.w(parent + COUNT);
        m.ram.set_w(t + INDEX, index);
        m.ram.set_w(parent + COUNT, index.wrapping_add(1));
        m.ram.set_l(t + HANDLER, 0x98536);
        m.ram.set_w(t + Y, 128);
    }
}
/// Routine 0x98536: launch all eleven gathered children.
pub fn launch(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(m.ram.l(t + PARENT) + COUNT) != 11 {
        return;
    }
    m.ram.set_l(t + HANDLER, 0x98564);
    let index = m.ram.w(t + INDEX).wrapping_mul(2) as i16;
    m.ram.set_w(
        t + DY,
        p.w(0x9850a_u32.wrapping_add_signed(i32::from(index))),
    );
    m.ram.set_w(
        t + DX,
        p.w(0x98520_u32.wrapping_add_signed(i32::from(index))),
    );
    m.ram.set_w(t + FACING, 0);
    fly(m, p, t);
}
/// Routine 0x98564: integrate velocity, damp Y and accelerate X.
pub fn fly(m: &mut Machine, _: &Program, t: u32) {
    let dy = i32::from(m.ram.w(t + DY) as i16);
    let dx = i32::from(m.ram.w(t + DX) as i16);
    m.ram
        .set_l(t + Y, m.ram.l(t + Y).wrapping_add((dy << 8) as u32));
    m.ram
        .set_l(t + X, m.ram.l(t + X).wrapping_add((dx << 8) as u32));
    let damped = (dy * 125) >> 7;
    m.residue.d[1] = damped as u32;
    m.ram.set_w(t + DY, damped as u16);
    m.ram.set_w(t + DX, m.ram.w(t + DX).wrapping_sub(44));
    let timer = m.ram.w(t + TIMER).wrapping_add(1);
    m.ram.set_w(t + TIMER, timer);
    if timer & 7 == 0 {
        m.ram
            .set_w(t + FACING, m.ram.w(t + FACING).wrapping_add(1) & 3);
    }
    if (m.ram.w(t + X) as i16) < -360 {
        m.ram.set_w(t + X, (-360i16) as u16);
    }
}

/// Routine 0x9815c: initialize the palette and paired stream of ending objects.
pub fn begin(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_l(0x406f30, 0);
    let descriptor = m.ram.l(0x406b62);
    let group = if descriptor < 0x100000 {
        p.b(descriptor + 5)
    } else {
        m.ram.b(descriptor + 5)
    };
    let source = 0x406b66 + u32::from(group) * 48 + 0x12;
    for i in 0..27 {
        m.ram.set_b(0x406872 + i, m.ram.b(source + i));
    }
    m.ram.set_b(0x406b02, 255);
    m.ram.set_w(t + 120, 36);
    m.ram.set_w(t + 124, 132);
    m.ram.set_w(t + TIMER, 0);
    m.ram.set_w(t + COUNT, 0);
    m.ram.set_l(t + HANDLER, 0x981b6);
    create_pair(m, p, t);
}
/// Routine 0x981b6: spawn the next two characters in the ending stream.
pub fn create_pair(m: &mut Machine, p: &Program, t: u32) {
    let old = m.ram.w(t + TIMER);
    m.ram.set_w(t + TIMER, old.wrapping_sub(1));
    if old as i16 > 1 {
        return;
    }
    m.ram.set_w(t + TIMER, 3);
    let index = m.ram.w(t + COUNT);
    m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(index);
    m.ram.set_w(0x40809e, 0);
    for (table, target_field, start, name) in [
        (0x98154u32, 120, 248u16, 0x98268),
        (0x9827e, 124, 8, 0x98320),
    ] {
        let code = p.b(table.wrapping_add_signed(i32::from(index as i16)));
        if code == 0 {
            continue;
        }
        m.ram.set_w(0x40809e, m.ram.w(0x40809e).wrapping_add(1));
        let Some(c) = ncv2_core::system::tasks::spawn(&mut m.ram, t, 3) else {
            crate::task::overflow(m, p, t);
            return;
        };
        let target = m.ram.w(t + target_field);
        m.ram.set_l(c + HANDLER, 0x983e6);
        m.ram.set_b(c + 47, code);
        for (field, value) in [
            (TARGET_Y, target),
            (TARGET_X, (-120i16) as u16),
            (SPEED, 1536),
            (52, 8),
            (40, 8),
            (42, 8),
            (44, 1),
            (50, 2),
            (Y, start),
            (X, (-312i16) as u16),
        ] {
            m.ram.set_w(c + field, value);
        }
        let dy = target.wrapping_sub(start);
        let dx = 192u16;
        let angle = ncv2_core::system::angles::angle(p.bytes(0, 0x100000), dy, dx);
        m.ram.set_w(c + 122, angle);
        let (dy, dx) = ncv2_core::system::angles::direction(p.bytes(0, 0x100000), angle);
        m.ram.set_w(c + FACTOR_Y, dy);
        m.ram.set_w(c + FACTOR_X, dx);
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(dy);
        m.ram.set_l(c + 20, p.l(name));
        m.ram.set_l(c + 24, p.l(name + 4));
    }
    m.ram.set_w(t + 124, m.ram.w(t + 124).wrapping_add(16));
    m.ram.set_w(t + 120, m.ram.w(t + 120).wrapping_add(16));
    m.ram
        .set_w(t + COUNT, (index.wrapping_add(1) as i16).min(6) as u16);
    if m.ram.w(0x40809e) == 0 {
        m.ram.set_w(t + COUNT, 0);
        m.ram.set_l(t + HANDLER, 0x98370);
        m.ram.set_w(0x406f32, 1);
        crate::ending_cleanup::wait(m, p, t);
    }
}
