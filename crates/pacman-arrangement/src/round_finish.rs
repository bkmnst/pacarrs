//! Player round-end animation and cleanup (inferred), 0x9341e/0x9356c,
//! plus the stationary player animation at 0x909e6.
use crate::{Native, player_start, program::Program, task, transformation};
use ncv2_core::system::sprites::fields::{VISIBLE, X, X_OFFSET, Y};
use ncv2_core::system::{Machine, Residue, tasks};
use tasks::fields::{HANDLER, PARENT};
/// Animation speed, cursor, frame interval and byte delays.
const CODE: u32 = 46;
const SPEED: u32 = 58;
const CURSOR: u32 = 74;
const INTERVAL: u32 = 76;
const DELAY: u32 = 78;
const PARTICLE_DELAY: u32 = 79;
const POSITION: u32 = 120;
const PHASE: u32 = 0x406ee2;
pub const HANDLERS: &[Native] = &[
    Native::new(0x9341e, advance),
    Native::new(0x93538, finish),
    Native::new(0x9356c, wait),
    Native::new(0x93592, resume),
    Native {
        inherited: Residue {
            d: [0, 0x80000000, 0, 0, 0, 0, 0, 0],
            ..Residue::NONE
        },
        ..Native::new(0x909e6, stationary)
    },
];
/// Routine 0x9341e: animate, accelerate the offset, and shed particles.
pub fn advance(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(PHASE) == 16 {
        m.ram.set_w(t + VISIBLE, 0);
        tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
        m.ram.set_l(t + HANDLER, 0x93538);
        finish(m, p, t);
        return;
    }
    let speed = m.ram.w(t + SPEED).wrapping_add(11);
    m.ram.set_w(t + SPEED, speed);
    let next = m.ram.l(t + POSITION).wrapping_add(u32::from(speed) << 8);
    m.ram
        .set_l(t + POSITION, if (next as i32) < 0 { next } else { 0 });
    let delay = m.ram.b(t + DELAY).wrapping_sub(1);
    m.ram.set_b(t + DELAY, delay);
    if delay == 0 {
        m.ram.set_b(t + DELAY, 5);
        let interval = m.ram.w(t + INTERVAL).wrapping_sub(1);
        m.ram.set_w(t + INTERVAL, (interval as i16).max(1) as u16);
    }
    let cursor = m.ram.w(t + CURSOR).wrapping_add(1);
    m.ram.set_w(t + CURSOR, cursor);
    let interval = m.ram.w(t + INTERVAL);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(interval);
    if interval as i16 <= cursor as i16 {
        m.ram.set_w(t + CURSOR, 0);
        let code = m.ram.w(t + CODE).wrapping_add(2);
        m.ram
            .set_w(t + CODE, if code as i16 > 63 { 49 } else { code });
    }
    let offset = ((m.ram.l(t + POSITION).wrapping_sub(m.ram.l(t + X))) >> 16) as u16;
    let offset = offset.wrapping_add(8);
    m.ram.set_w(t + X_OFFSET, offset);
    m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(offset);
    if (m.ram.w(t + POSITION) as i16) < -2 {
        let old = m.ram.b(t + PARTICLE_DELAY);
        m.ram.set_b(t + PARTICLE_DELAY, old.wrapping_sub(1));
        if old as i8 <= 1 {
            m.ram.set_b(t + PARTICLE_DELAY, 5);
            let Some(c) = task::spawn(m, p, t, 3, 0x93d98, 0x93524) else {
                return;
            };
            for (field, value) in [
                (CURSOR, 0),
                (Y, m.ram.w(t + Y)),
                (X, m.ram.w(t + X)),
                (CODE, 93),
                (X_OFFSET, offset.wrapping_sub(4)),
                (40, 8),
                (VISIBLE, 8),
                (44, 1),
                (50, m.ram.w(t + 50)),
                (SPEED, speed),
            ] {
                m.ram.set_w(c + field, value);
            }
            m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(offset.wrapping_sub(4));
        }
    }
    finish(m, p, t);
}
/// Routine 0x93538: wait for the shell's phase change and discard children.
pub fn finish(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(PHASE) != 65535 {
        return;
    }
    m.ram.set_w(t + VISIBLE, 0);
    tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    for at in [0x406e80, 0x406e84, 0x406ea4] {
        m.ram.set_l(at, 0);
    }
    m.ram.set_l(t + HANDLER, 0x9356c);
}
/// Routine 0x9356c: redraw lives once, then wait for the root to resume.
pub fn wait(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(PHASE) as i16 <= -1 {
        return;
    }
    m.ram.set_l(t + HANDLER, 0x93592);
    let parent = m.ram.l(t + PARENT);
    player_start::lives(m, p, parent);
    resume(m, p, t);
}
/// Routine 0x93592: wait for the new round, then retire the old player object.
pub fn resume(m: &mut Machine, p: &Program, t: u32) {
    let parent = m.ram.l(t + PARENT);
    if m.ram.l(0x406ea4) == 0 {
        return;
    }
    m.ram.set_l(parent + HANDLER, 590894);
    tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    tasks::kill(&mut m.ram, t).unwrap();
}
/// Routine 0x909e6: stationary animation with palette pulse and round-end entry.
pub fn stationary(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(t + 96) != 0 {
        transformation::pulse(m, p, t);
    }
    if m.ram.w(PHASE) == 4 {
        crate::player_movement::transitions::round_end(m, p, t);
        return;
    }
    m.ram.set_b(t + 64, m.ram.b(t + 65));
    if m.ram.w(0x406e66) & 7 == 0 {
        let old = m.ram.b(t + 71);
        let mut phase = old.wrapping_add(if (old as i8) < 0 { 255 } else { 1 });
        if phase == 5 {
            phase |= 128;
        }
        if phase == 128 {
            phase = 0;
        }
        m.ram.set_b(t + 71, phase);
        let frame = phase & 7;
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(frame >> 1);
        m.ram.set_w(t + X_OFFSET, u16::from(frame) + 6);
        let code = p.b(0x9307e + u32::from((m.ram.b(t + 64) & 3) * 4 + (frame >> 1)));
        m.ram.set_b(t + CODE + 1, code);
    }
    m.ram
        .set_b(t + 49, (m.ram.w(t + X) & 511).wrapping_sub(220) as u8);
}
