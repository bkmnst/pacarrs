//! Approach setup and return animations, 0xb2a98..0xba5ba (roles inferred).
//! +66/+68 are targets; +108/+110/+112 select the progress axis and span.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};
pub const HANDLERS: &[Native] = &[
    Native::new(0xb2a98, approach_168),
    Native::new(0xb2aa4, approach_200),
    Native::new(0xb958c, return_start),
    Native::new(0xb9660, return_motion),
    Native::new(0xb9836, return_finish),
    Native::new(0xb9526, aperture_start),
    Native::new(0xb953a, aperture),
    Native::new(0xb8d60, turn_start),
    Native::new(0xba5a4, resume_start),
];
fn word(m: &mut Machine, r: usize, v: u16) {
    m.residue.d[r] = (m.residue.d[r] & 0xffff0000) | u32::from(v);
}
/// Routine 0xb2a98: approach with effect code 168.
pub fn approach_168(m: &mut Machine, p: &Program, t: u32) {
    approach(m, p, t, 168)
}
/// Routine 0xb2aa4: approach with effect code 200.
pub fn approach_200(m: &mut Machine, p: &Program, t: u32) {
    approach(m, p, t, 200)
}
fn approach(m: &mut Machine, p: &Program, t: u32, code: u16) {
    m.ram.set_w(t + 126, code);
    m.ram.set_w(t + 48, 0);
    m.ram.set_w(t + 56, 16);
    m.ram.set_b(t + 55, 255);
    setup(m, p, t, 256);
    m.ram.set_l(t + 28, 0xb2b48);
    crate::high_region::target_motion(m, p, t);
}
/// Routine 0xb958c: select the one/two-player return target.
pub fn return_start(m: &mut Machine, p: &Program, t: u32) {
    let table = m.ram.l(0x406ea4);
    let offset = if m.ram.w(0x406eec) == 257 {
        if m.ram.b(t + 54) == 0 { 4 } else { 8 }
    } else {
        0
    };
    let y = if table < 0x400000 {
        p.w(table + offset)
    } else {
        m.ram.w(table + offset)
    };
    let x = if table < 0x400000 {
        p.w(table + offset + 2)
    } else {
        m.ram.w(table + offset + 2)
    };
    m.ram.set_w(t + 66, y);
    m.ram.set_w(t + 68, x.wrapping_neg());
    m.ram.set_w(t + 56, 16);
    setup(m, p, t, 384);
    m.ram.set_l(t + 28, 0xb9660);
    return_motion(m, p, t);
}
/// Routines 0xb2aba/0xb95d2: direction vector and dominant-axis span.
fn setup(m: &mut Machine, p: &Program, t: u32, speed: u16) {
    let dy = m.ram.w(t + 66).wrapping_sub(m.ram.w(t + 32));
    let dx = m.ram.w(t + 68).wrapping_sub(m.ram.w(t + 36));
    let ay = (dy as i16).wrapping_abs() as u16;
    let ax = (dx as i16).wrapping_abs() as u16;
    m.ram.set_w(0x408086, ay);
    m.ram.set_w(0x40808a, ax);
    let angle = crate::high_chase::aim(m, p, dy, dx);
    m.ram.set_w(t + 122, angle);
    m.ram.set_w(t + 80, m.residue.d[1] as u16);
    m.ram.set_w(t + 82, m.residue.d[2] as u16);
    m.ram.set_w(t + 120, speed);
    word(m, 1, ay);
    let x_axis = (ay as i16) < (ax as i16);
    m.ram
        .set_w(t + 108, m.ram.w(t + if x_axis { 36 } else { 32 }));
    m.ram.set_w(t + 110, if x_axis { ax } else { ay });
    m.ram.set_w(t + 112, u16::from(x_axis));
}
/// Routine 0xb9660: mirrored approach with a six-unit acceleration.
pub fn return_motion(m: &mut Machine, p: &Program, t: u32) {
    crate::high_region::target_motion_impl(m, p, t, true)
}
/// Routine 0xb97ac: snap to the target and restore walking directions.
pub(crate) fn arrive(m: &mut Machine, p: &Program, t: u32) {
    let state = m.ram.b(t + 54);
    m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(state);
    let sound = if m.ram.w(0x406eec) == 257 {
        if state == 0 { 323 } else { 325 }
    } else {
        324
    };
    crate::ghost_sprite::sound(m, p, sound, 1);
    m.ram.set_w(t + 32, m.ram.w(t + 66));
    m.ram.set_w(t + 36, m.ram.w(t + 68));
    m.ram.set_w(t + 66, 0);
    m.ram.set_w(t + 68, 0);
    m.ram.set_w(t + 80, 1024);
    m.ram.set_w(t + 82, 1024);
    if m.ram.w(t + 46) as i16 > 63 {
        m.ram.set_w(t + 46, (m.ram.w(t + 46) & 15) | 48);
    }
    m.ram.set_l(t + 28, 0xb9836);
    m.ram.set_w(t + 120, if state == 0 { 61 } else { 53 });
    m.ram.set_w(t + 64, if state == 0 { 257 } else { 771 });
    m.ram.set_w(t + 60, if state == 0 { 65535 } else { 1 });
    m.ram.set_w(t + 62, 0);
    m.ram.set_w(t + 56, 0);
}
/// Routine 0xb9836: lower the offset while waiting for the chosen sprite.
pub fn return_finish(m: &mut Machine, _: &Program, t: u32) {
    if m.ram.w(t + 42) as i16 > 8 {
        m.ram.set_w(t + 42, m.ram.w(t + 42).wrapping_sub(1));
    }
    if m.ram.b(0x406e67) & 1 != 0 {
        return;
    }
    let code = m.ram.w(t + 46).wrapping_add(1) & 15;
    let code = code + 48;
    m.ram.set_w(t + 46, code);
    if code == m.ram.w(t + 120) && m.ram.w(t + 42) as i16 <= 8 {
        m.ram.set_l(t + 112, 0x90b4e);
        m.ram.set_l(t + 28, 0x909b4);
    }
}
/// Routine 0xb9526: initialize the alternating aperture.
pub fn aperture_start(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_w(t + 74, 0);
    m.ram.set_w(t + 76, 8);
    m.ram.set_l(t + 28, 0xb953a);
    aperture(m, p, t)
}
/// Routine 0xb953a: alternate positive and shrinking negative offsets.
pub fn aperture(m: &mut Machine, _: &Program, t: u32) {
    let old = m.ram.w(t + 74);
    m.ram.set_w(t + 74, old.wrapping_sub(1));
    if old as i16 > 1 {
        return;
    }
    let offset = m.ram.w(t + 76);
    if offset == 0 {
        m.ram.set_w(0x40083c, 16);
        m.ram.set_w(0x400840, 8);
        tasks::kill(&mut m.ram, t).unwrap();
        return;
    }
    if (offset as i16) > 0 {
        m.ram.set_w(t + 76, offset.wrapping_neg());
    } else {
        let n = offset.wrapping_neg().wrapping_sub(1);
        word(m, 1, n);
        m.ram.set_w(t + 76, n);
    }
    m.ram.set_w(0x400840, offset.wrapping_add(8));
    m.ram.set_w(0x40083c, offset.wrapping_add(16));
    m.ram.set_w(t + 74, 2);
}
/// Routine 0xb8d60: allocate the turn effect and select the return stream.
pub fn turn_start(m: &mut Machine, p: &Program, t: u32) {
    crate::player_turn::effect(m, p, t);
    m.ram.set_l(
        t + 120,
        if m.ram.b(t + 64) == 1 {
            0xb8d21
        } else {
            0xb8d40
        },
    );
    m.ram.set_l(t + 28, 0xb8d8c);
    m.ram.set_b(t + 78, 0);
    crate::ending_objects::return_sequence(m, p, t);
}
/// Routine 0xba5a4: save the sprite before the short resume animation.
pub fn resume_start(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_w(t + 96, m.ram.w(t + 46));
    m.ram.set_b(t + 72, 0);
    m.ram.set_b(t + 70, 0);
    m.ram.set_l(t + 28, 0xba5ba);
    crate::ending_objects::resume_animation(m, p, t);
}
