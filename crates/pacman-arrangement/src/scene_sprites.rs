//! Scene lettering objects (inferred), routines 0x9861a..0x9871a.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};

pub const HANDLERS: &[Native] = &[
    Native::new(0x9861a, create),
    Native::new(0x986c2, parked),
    Native::new(0x986c4, fall),
    Native::new(0x986f4, settle),
];
/// Integer/fractional vertical position and horizontal position.
const Y: u32 = 32;
const X: u32 = 36;
/// Signed vertical velocity in 1/256 pixel units, and landing coordinate.
const SPEED: u32 = 58;
const TARGET: u32 = 66;
/// Remaining settling ticks.
const TIMER: u32 = 74;

/// Routine 0x9861a: allocate eight staggered lettering objects.
pub fn create(m: &mut Machine, p: &Program, t: u32) {
    for i in 0..8u32 {
        m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from((i as u16 * 4).wrapping_neg());
        m.residue.d[6] = (m.residue.d[6] & 0xffff0000) | (72 + i * 16);
        m.residue.d[7] = 7 - i;
        let Some(c) = tasks::spawn(&mut m.ram, t, 3) else {
            crate::task::overflow(m, p, t);
            return;
        };
        m.ram.set_l(c + 28, 0x986c4);
        m.ram.set_b(c + 47, p.b(0x98612 + i));
        for (offset, value) in [
            (Y, (i as u16).wrapping_mul(4).wrapping_neg()),
            (
                X,
                if i < 4 {
                    (-200i16) as u16
                } else {
                    (-72i16) as u16
                },
            ),
            (40, 8),
            (42, 8),
            (52, 8),
            (50, m.ram.w(t + 48)),
            (TARGET, 104 + i as u16 * 16),
            (SPEED, 1280),
            (44, 1),
        ] {
            m.ram.set_w(c + offset, value);
        }
        for j in 0..8 {
            m.ram.set_b(c + 20 + j, p.b(0x98696 + j));
        }
    }
    m.ram.set_l(t + 28, 0x986c2);
    m.ram.set_w(t + TIMER, 120);
    m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | 0xffe0;
    m.residue.d[6] = (m.residue.d[6] & 0xffff0000) | 200;
    m.residue.d[7] = 65535;
}
/// Routine 0x986c2: parked scene controller.
pub fn parked(_: &mut Machine, _: &Program, _: u32) {}
/// Routine 0x986c4: integrate velocity and clamp after crossing the target.
pub fn fall(m: &mut Machine, _: &Program, t: u32) {
    let delta = (i32::from(m.ram.w(t + SPEED) as i16) << 8) as u32;
    let y = m.ram.l(t + Y).wrapping_add(delta);
    m.ram.set_l(t + Y, y);
    if (y as i32) >= 0 && m.ram.w(t + TARGET) < m.ram.w(t + Y) {
        m.ram.set_w(t + Y, m.ram.w(t + TARGET));
        m.ram.set_w(t + TIMER, 8);
        m.ram.set_l(t + 28, 0x986f4);
    }
    m.ram.set_w(t + SPEED, m.ram.w(t + SPEED).wrapping_sub(8));
}
/// Routine 0x986f4: move diagonally during the eight settling ticks.
pub fn settle(m: &mut Machine, _: &Program, t: u32) {
    m.ram.set_w(t + Y, m.ram.w(t + Y).wrapping_sub(4));
    let x = m.ram.w(t + X);
    m.ram.set_w(
        t + X,
        if (x as i16) > -136 {
            x.wrapping_sub(8)
        } else {
            x.wrapping_add(8)
        },
    );
    let old = m.ram.w(t + TIMER) as i16;
    m.ram.set_w(t + TIMER, (old as u16).wrapping_sub(1));
    if old <= 1 {
        m.ram.set_l(t + 28, 0x986c2);
    }
}
