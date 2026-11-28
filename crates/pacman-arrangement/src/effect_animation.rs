//! Small effect animations (inferred), 0x93d98, 0x95a46 and 0x95c24.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, global, tasks};
/// Animation cursor, speed word and delay byte.
const CURSOR: u32 = 74;
const SPEED: u32 = 58;
const DELAY: u32 = 78;
/// Geometry/code, offsets, priority, colour and position fields.
const CODE: u32 = 47;
const ATTR: u32 = 45;
const Y_OFFSET: u32 = 40;
const X_OFFSET: u32 = 42;
const PRIORITY: u32 = 48;
const COLOUR: u32 = 51;
const Y: u32 = 32;
const X: u32 = 36;
const VISIBLE: u32 = 52;
const DY: u32 = 60;
const DX: u32 = 62;
const SCRIPT: u32 = 120;
pub const HANDLERS: &[Native] = &[
    Native::new(0x90012, scene_fly),
    Native::new(0x93d98, particle),
    Native::new(0x95a46, trail),
    Native::new(0x95c24, burst),
];
/// Routine 0x93d98: animate a particle and move it according to signed speed.
pub fn particle(m: &mut Machine, p: &Program, t: u32) {
    let index = m.ram.w(t + CURSOR);
    let code = p.b(0x93dd0_u32.wrapping_add_signed(i32::from(index as i16)));
    if code == 255 {
        tasks::kill(&mut m.ram, t).unwrap();
        return;
    }
    m.ram.set_b(t + CODE, code);
    m.ram.set_w(t + CURSOR, index.wrapping_add(1));
    let speed = m.ram.w(t + SPEED);
    let movement = if speed as i16 >= 0 {
        (u32::from(speed) * 13) >> 4
    } else {
        m.ram.set_w(t + VISIBLE, !m.ram.w(t + VISIBLE));
        (i32::from(speed as i16) << 8) as u32
    };
    m.ram.set_l(t + X, m.ram.l(t + X).wrapping_sub(movement));
}
/// Routine 0x95c24: read six-byte animation records, toggling colour each call.
pub fn burst(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_b(t + COLOUR, m.ram.b(t + COLOUR) ^ 1);
    let old = m.ram.b(t + DELAY);
    m.ram.set_b(t + DELAY, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    let at = m.ram.l(t + SCRIPT);
    let code = p.b(at);
    if code == 0 {
        tasks::kill(&mut m.ram, t).unwrap();
        return;
    }
    m.ram.set_b(t + CODE, code);
    m.ram.set_b(t + ATTR, p.b(at + 1));
    m.ram.set_w(t + Y_OFFSET, p.b(at + 2) as i8 as i16 as u16);
    m.ram.set_w(t + X_OFFSET, p.b(at + 3) as i8 as i16 as u16);
    m.ram.set_b(t + VISIBLE + 1, p.b(at + 4));
    m.ram.set_b(t + DELAY, p.b(at + 5));
    m.ram.set_l(t + SCRIPT, at + 6);
}
/// Routine 0x95a46: animate and accelerate a trail, perturbing its geometry.
pub fn trail(m: &mut Machine, p: &Program, t: u32) {
    let index = m.ram.w(t + CURSOR);
    let at = 0x95a32_u32.wrapping_add_signed(i32::from(index as i16));
    let code = p.b(at);
    m.residue.d[1] = (m.residue.d[1] & !255) | u32::from(code);
    if code == 0 {
        tasks::kill(&mut m.ram, t).unwrap();
        return;
    }
    let attr = p.b(at + 1);
    m.ram.set_b(t + CODE, code);
    m.ram.set_b(t + ATTR, attr);
    let offset = if attr != 0 { 8 } else { 4 };
    m.residue.d[7] = (m.residue.d[7] & 0xffff0000) | offset;
    m.ram.set_w(t + Y_OFFSET, offset as u16);
    m.ram.set_w(t + X_OFFSET, offset as u16);
    m.ram
        .set_w(t + PRIORITY, m.ram.w(t + PRIORITY).wrapping_add(1));
    m.ram.set_b(t + COLOUR, m.ram.b(t + COLOUR) ^ 1);
    m.ram.set_l(t + X, m.ram.l(t + X).wrapping_sub(30583));
    m.ram.set_w(t + CURSOR, index.wrapping_add(2));
    let speed = (i32::from(m.ram.w(t + SPEED) as i16) << 8) as u32;
    m.residue.d[1] = speed;
    for (vector, position, positive_adds) in [(DY, Y, false), (DX, X, true)] {
        let direction = m.ram.w(t + vector) as i16;
        if direction != 0 {
            let old = m.ram.l(t + position);
            m.ram.set_l(
                t + position,
                if (direction > 0) == positive_adds {
                    old.wrapping_add(speed)
                } else {
                    old.wrapping_sub(speed)
                },
            );
        }
    }
    m.ram.set_w(t + SPEED, m.ram.w(t + SPEED).wrapping_add(59));
    let index = m
        .ram
        .w(global(1202))
        .wrapping_add(m.ram.w(t + 46))
        .wrapping_add(m.ram.w(0x406e66))
        & !1;
    for (offset, delta) in [(Y_OFFSET, 0), (X_OFFSET, 0x10)] {
        let value = p.w(0x900d4_u32.wrapping_add_signed(i32::from(index as i16)) + delta);
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(value);
        let old = m.ram.w(t + offset);
        if value < 16384 {
            m.ram.set_w(t + offset, old.wrapping_sub(1));
        } else if value >= 49152 {
            m.ram.set_w(t + offset, old.wrapping_add(1));
        }
    }
}

/// Routine 0x90012 with helpers 0x90060/0x900a0: move the scene sprite upward.
pub fn scene_fly(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_sub(98304));
    m.ram.set_l(t + X, m.ram.l(t + 124));
    if m.ram.w(t + Y) as i16 <= 184 {
        m.ram.set_l(t + 28, 0x8ff4a);
    }
    let phase = m.ram.b(t + 79).wrapping_add(1);
    m.ram.set_b(t + 79, phase);
    let frame = u16::from(phase) & 30;
    m.residue.d[5] = u32::from(frame);
    let offset = p
        .w(0x90040 + u32::from(frame))
        .wrapping_add(if m.ram.w(t + 44) == 2 { 16 } else { 0 });
    m.ram.set_w(t + X_OFFSET, offset);
    m.ram.set_w(
        t + X,
        m.ram
            .w(t + X)
            .wrapping_add(m.ram.w(global(64)))
            .wrapping_sub(16),
    );
    let old = m.ram.b(t + 90);
    m.ram.set_b(t + 90, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    m.ram.set_b(t + 90, 4);
    let cursor = m.ram.b(t + 91).wrapping_add(1) & 3;
    m.ram.set_b(t + 91, cursor);
    let direction = u32::from(m.ram.b(t + 64)) * 4;
    m.residue.d[1] = direction;
    m.ram
        .set_b(t + CODE, p.b(0x90090 + direction + u32::from(cursor)));
}
