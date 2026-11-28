//! Counter actor setup and four ghost streams, 0xb6e06..0xb76c6.
//! Roles are inferred. +66 saves the initial count, +124 the next threshold,
//! +126 its step; +74 counts spawns and +76 spaces them by 36 ticks.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};
pub const HANDLERS: &[Native] = &[
    Native::new(0xb783a, departure_sequence),
    Native::new(0xb78ca, return_motion),
    Native::new(0xb7a10, return_sequence),
    Native::new(0xb7a52, return_approach),
    Native::new(0xb6e06, reset),
    Native::new(0xb6e3e, initialize),
    Native::new(0xb700e, enter),
    Native::new(0xb7086, entrance_sequence),
    Native::new(0xb70c8, approach),
    Native::new(0xb7154, opening_sequence),
    Native::new(0xb71c8, ghost_stream),
    Native::new(0xb767c, closing_sequence),
];
const Y: u32 = 32;
const X: u32 = 36;
const SPEED: u32 = 58;
const COUNT: u32 = 74;
const WAIT: u32 = 76;
const DELAY: u32 = 78;
const STREAM: u32 = 120;
fn word(m: &mut Machine, r: usize, v: u16) {
    m.residue.d[r] = (m.residue.d[r] & 0xffff0000) | u32::from(v);
}
fn read(m: &Machine, p: &Program, a: u32) -> u8 {
    if a < 0x400000 { p.b(a) } else { m.ram.b(a) }
}
fn tick(m: &mut Machine, a: u32) -> bool {
    let old = m.ram.b(a);
    m.ram.set_b(a, old.wrapping_sub(1));
    old as i8 <= 1
}
fn active(m: &mut Machine, p: &Program, t: u32) -> bool {
    match m.ram.w(0x406ee2) {
        8 => false,
        12 => {
            crate::ending_objects::retire(m, p, t);
            false
        }
        _ => true,
    }
}
fn sound(m: &mut Machine, p: &Program, code: u16) {
    crate::ghost_sprite::sound(m, p, code, 1);
}
fn contacts(m: &mut Machine, p: &Program) {
    crate::ending_objects::counter_contacts(m, p);
}
/// Routine 0xb6e06: reset the four marker slots and ending count.
pub fn reset(m: &mut Machine, _: &Program, _: u32) {
    m.ram.set_b(0x406eea, 0);
    for a in [0x406fcc, 0x406fd0, 0x406fd4, 0x406fd8] {
        m.ram.set_l(a, 1);
    }
    m.ram.set_w(0x406fca, 0);
}
/// Routine 0xb6e3e: save thresholds and allocate the palette and followers.
pub fn initialize(m: &mut Machine, p: &Program, t: u32) {
    let count = m.ram.w(0x407a48);
    let step = count >> 2;
    m.ram.set_w(t + 66, count);
    m.ram.set_w(t + 126, step);
    m.ram.set_w(t + 124, count.wrapping_sub(step));
    word(m, 1, count.wrapping_sub(step));
    m.ram.set_w(0x407a48, count.wrapping_add(1));
    if crate::task::spawn(m, p, t, 2, 0xb9450, 0xb6e84).is_none() {
        return;
    }
    let cfg = m.ram.l(0x406b62);
    for i in 0..4 {
        let Some(c) = crate::task::spawn(m, p, t, 3, 0xb8e44, 0xb6ede + i * 90) else {
            return;
        };
        for (f, v) in [(44, 1), (46, 100), (52, 1), (20, (i * 4) as u16)] {
            m.ram.set_w(c + f, v);
        }
        m.ram.set_b(c + 51, read(m, p, cfg + 2 + i));
    }
    m.ram.set_l(t + 28, 0xb700e);
    enter(m, p, t);
}
/// Routine 0xb700e: accelerate left toward the entrance stream.
pub fn enter(m: &mut Machine, p: &Program, t: u32) {
    let speed = m.ram.w(t + SPEED);
    word(m, 1, speed.wrapping_add(4));
    m.ram.set_l(
        t + X,
        m.ram
            .l(t + X)
            .wrapping_sub((i32::from(speed as i16) as u32) << 8),
    );
    m.ram.set_w(t + SPEED, speed.wrapping_add(4));
    if m.ram.w(t + X) as i16 > -176 {
        crate::ending_objects::object_depth(m, t);
        return;
    }
    m.ram.set_w(t + X, (-176i16) as u16);
    m.ram.set_l(t + 28, 0xb7086);
    m.ram.set_l(t + STREAM, 0xb9196);
    m.ram.set_b(t + DELAY, 0);
    sound(m, p, 53);
    let Some(c) = tasks::spawn(&mut m.ram, t, 2) else {
        crate::task::overflow(m, p, t);
        return;
    };
    m.ram.set_l(c + 28, 0xb9526);
    entrance_sequence(m, p, t);
}
/// Routine 0xb7086: consume sprite/delay pairs before returning right.
pub fn entrance_sequence(m: &mut Machine, p: &Program, t: u32) {
    if tick(m, t + DELAY) {
        let a = m.ram.l(t + STREAM);
        let code = read(m, p, a);
        if code == 0 {
            m.ram.set_l(t + 28, 0xb70c8);
            m.ram.set_b(t + DELAY, 8);
            m.ram.set_w(t + SPEED, 64);
            m.ram.set_w(t + COUNT, 60);
            m.ram.set_w(0x406fc8, 0);
            approach(m, p, t);
            return;
        }
        m.ram.set_b(t + 47, code);
        m.ram.set_b(t + DELAY, read(m, p, a + 1));
        m.ram.set_l(t + STREAM, a + 2);
    }
    crate::ending_objects::object_depth(m, t);
}
/// Routine 0xb70c8: accelerate right, animate, and stop at X=-80.
pub fn approach(m: &mut Machine, p: &Program, t: u32) {
    let speed = m.ram.w(t + SPEED);
    m.ram.set_l(
        t + X,
        m.ram
            .l(t + X)
            .wrapping_add((i32::from(speed as i16) as u32) << 8),
    );
    let speed = speed.wrapping_add(4);
    m.ram
        .set_w(t + SPEED, if speed as i16 > 512 { 512 } else { speed });
    let old = m.ram.w(t + COUNT);
    m.ram.set_w(t + COUNT, old.wrapping_sub(1));
    if old as i16 <= 1 {
        m.ram.set_w(t + COUNT, 6);
        if m.ram.w(t + 46) != 66 {
            let code = m.ram.w(t + 46).wrapping_add(1);
            m.ram
                .set_w(t + 46, if code as i16 > 73 { 64 } else { code });
        }
    }
    if (m.ram.w(t + X) as i16) < -80 {
        crate::ending_objects::object_depth(m, t);
        return;
    }
    m.ram.set_w(t + X, (-80i16) as u16);
    m.ram.set_l(t + 28, 0xb7154);
    m.ram.set_l(t + STREAM, 0xb8d01);
    sound(m, p, 340);
    m.ram.set_b(t + DELAY, 30);
    opening_sequence(m, p, t);
}
/// Routine 0xb7154: consume opening frames, then dispatch a ghost stream.
pub fn opening_sequence(m: &mut Machine, p: &Program, t: u32) {
    if !active(m, p, t) {
        return;
    }
    if !tick(m, t + DELAY) {
        contacts(m, p);
        return;
    }
    let a = m.ram.l(t + STREAM);
    let code = read(m, p, a);
    if code != 0 {
        m.ram.set_b(t + 47, code);
        m.ram.set_l(t + STREAM, a + 1);
        contacts(m, p);
        return;
    }
    let parent = m.ram.l(t + 12);
    m.ram.set_l(parent + 28, 0xb6e3c);
    m.ram.set_b(0x406eea, 1);
    m.ram.set_w(t + COUNT, 0);
    m.ram.set_w(t + WAIT, 0);
    m.ram
        .set_b(t + DELAY, p.l(0xb7186 + u32::from(m.ram.w(0x406fc8))) as u8);
    m.ram.set_l(t + 28, 0xb71c8);
    ghost_stream(m, p, t);
}
/// Routine 0xb71c8: append a ghost in one of four configurations.
pub fn ghost_stream(m: &mut Machine, p: &Program, t: u32) {
    if !active(m, p, t) {
        return;
    }
    let old = m.ram.w(t + WAIT);
    m.ram.set_w(t + WAIT, old.wrapping_sub(1));
    if old as i16 > 1 {
        contacts(m, p);
        return;
    }
    sound(m, p, 375);
    let phase = m.ram.w(0x406fc8) / 4;
    assert!(phase < 4, "invalid ghost stream phase {phase}");
    let count = m.ram.w(t + COUNT);
    word(m, 2, count);
    let Some(c) = tasks::spawn(&mut m.ram, t, 3) else {
        crate::task::overflow(m, p, t);
        return;
    };
    let tail = m.ram.l(0x406e8c);
    if tail == 0 {
        m.ram.set_l(0x406e88, c);
    } else {
        m.ram.set_l(tail + 116, c);
    }
    m.ram.set_l(0x406e8c, c);
    m.ram.set_l(c + 116, 0);
    m.ram.set_l(c + 28, 0xb8d60);
    let cfg = m.ram.l(0x406b62);
    m.ram.set_b(c + 51, read(m, p, cfg + 2 + u32::from(phase)));
    m.ram.set_b(c + 87, ((phase + 1) * 4) as u8);
    let down = m.ram.b(0x406eef) & 1 != 0;
    for (f, v) in [
        (44, 1),
        (62, 0),
        (80, 1024),
        (82, 1024),
        (40, 8),
        (42, 8),
        (52, 8),
        (Y, m.ram.w(t + Y)),
        (X, m.ram.w(t + X).wrapping_sub(16)),
        (58, m.ram.w(0x406f56 + u32::from(phase) * 2)),
        (46, if down { 183 } else { 177 }),
        (64, if down { 771 } else { 257 }),
        (60, if down { 1 } else { 65535 }),
    ] {
        m.ram.set_w(c + f, v);
    }
    let dividend = i32::from(count as i16) as u32;
    let q = dividend / 4;
    let divided = if q > 65535 {
        dividend
    } else {
        ((dividend % 4) << 16) | q
    };
    let rotated = divided.rotate_left(16);
    m.residue.d[2] = rotated;
    let rem = rotated as u16;
    if rem < 4 {
        let kind = if rem == 3 {
            phase * 4
        } else {
            let kind = rem * 4;
            if kind >= phase * 4 { kind + 4 } else { kind }
        };
        m.ram.set_w(c + 20, kind);
    }
    m.ram.set_w(
        t + COUNT,
        count.wrapping_add(if phase == 0 { 2 } else { 1 }),
    );
    m.ram.set_w(t + WAIT, 36);
    if tick(m, t + DELAY) {
        m.ram.set_l(t + 28, 0xb767c);
        m.ram.set_l(t + STREAM, 0xb8d11);
        m.ram.set_b(t + DELAY, 36);
        closing_sequence(m, p, t);
    } else {
        contacts(m, p);
    }
}
/// Routine 0xb767c: consume closing frames, then resume the threshold actor.
pub fn closing_sequence(m: &mut Machine, p: &Program, t: u32) {
    if !active(m, p, t) {
        return;
    }
    if !tick(m, t + DELAY) {
        contacts(m, p);
        return;
    }
    let a = m.ram.l(t + STREAM);
    let code = read(m, p, a);
    if code != 0 {
        m.ram.set_b(t + 47, code);
        m.ram.set_l(t + STREAM, a + 1);
        contacts(m, p);
        return;
    }
    m.ram.set_l(t + 28, 0xb76c6);
    m.ram.set_b(t + DELAY, 4);
    m.ram.set_l(t + STREAM, 0);
    m.ram.set_w(t + 48, 197);
    crate::ending_objects::counter_object(m, p, t);
}

/// Routine 0xb783a: play departure records and start the return motion.
pub fn departure_sequence(m: &mut Machine, p: &Program, t: u32) {
    if tick(m, t + DELAY) {
        let a = m.ram.l(t + STREAM);
        let code = read(m, p, a);
        if code == 0 {
            word(m, 1, 4);
            m.residue.d[2] = 0xc0001;
            crate::round_video::palettes(m, p, 330, 4, 0xc0001);
            m.ram.set_b(0x406b02, 255);
            for i in 0..48 {
                m.ram.set_b(0x406bc6 + i, m.ram.b(0x406860 + i));
            }
            m.ram.set_w(t + SPEED, 1536);
            m.ram.set_l(t + 28, 0xb78ca);
            sound(m, p, 373);
            m.ram.set_w(t + COUNT, 0);
            return_motion(m, p, t);
            return;
        }
        m.ram.set_b(t + 47, code);
        m.ram.set_b(t + DELAY, read(m, p, a + 1));
        m.ram.set_l(t + STREAM, a + 2);
    }
    crate::ending_objects::object_depth(m, t);
}
/// Routine 0xb78ca: decelerate leftward motion and restore the round's maze.
pub fn return_motion(m: &mut Machine, p: &Program, t: u32) {
    let count = m.ram.w(t + COUNT).wrapping_add(1);
    m.ram.set_w(t + COUNT, count);
    if count == 72 {
        sound(m, p, 53);
    }
    let speed = m.ram.w(t + SPEED);
    m.ram.set_l(
        t + X,
        m.ram
            .l(t + X)
            .wrapping_add((i32::from(speed as i16) as u32) << 8),
    );
    m.ram.set_w(t + SPEED, speed.wrapping_sub(40));
    if m.ram.w(t + X) as i16 > -176 {
        return;
    }
    let Some(c) = tasks::spawn(&mut m.ram, t, 2) else {
        crate::task::overflow(m, p, t);
        return;
    };
    m.ram.set_l(c + 28, 0xb9526);
    for slot in [0x406e78, 0x406e7c] {
        let a = m.ram.l(slot);
        if a != 0 && m.ram.l(a + 28) == 0x90b4e {
            m.ram.set_l(a + 28, 0xb958c);
        }
    }
    m.ram.set_w(t + X, (-176i16) as u16);
    m.ram.set_l(t + STREAM, 0xb9196);
    m.ram.set_b(t + DELAY, 0);
    m.ram.set_l(t + 28, 0xb7a10);
    let descriptor = p.l(0x9f3b4 + u32::from(m.ram.w(0x406ee4).wrapping_mul(4)));
    crate::round_setup::expand(m, p, p.l(descriptor + 8), 0x4074d2);
    crate::round_setup::objects(m, p);
    if m.halt.is_some() {
        return;
    }
    let panel = m.ram.l(0x406eac);
    m.ram.set_w(panel + 46, 4);
    for i in 0..5 {
        m.ram.set_l(panel + 54 + i * 4, 0);
    }
    sound(m, p, 332);
    sound(m, p, 335);
    return_sequence(m, p, t);
}
/// Routine 0xb7a10: consume entrance records after rebuilding the maze.
pub fn return_sequence(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_b(0x406eea, 0);
    if tick(m, t + DELAY) {
        let a = m.ram.l(t + STREAM);
        let code = read(m, p, a);
        if code == 0 {
            m.ram.set_l(t + 28, 0xb7a52);
            m.ram.set_b(t + DELAY, 8);
            m.ram.set_w(t + SPEED, 64);
            m.ram.set_w(t + COUNT, 54);
            return_approach(m, p, t);
            return;
        }
        m.ram.set_b(t + 47, code);
        m.ram.set_b(t + DELAY, read(m, p, a + 1));
        m.ram.set_l(t + STREAM, a + 2);
    }
    crate::ending_objects::object_depth(m, t);
}
/// Routine 0xb7a52: approach the pursuit position and restore its palette.
pub fn return_approach(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_b(0x406eea, 0);
    let speed = m.ram.w(t + SPEED);
    m.ram.set_l(
        t + X,
        m.ram
            .l(t + X)
            .wrapping_add((i32::from(speed as i16) as u32) << 8),
    );
    let speed = speed.wrapping_add(4);
    m.ram
        .set_w(t + SPEED, if speed as i16 > 320 { 320 } else { speed });
    let old = m.ram.w(t + COUNT);
    m.ram.set_w(t + COUNT, old.wrapping_sub(1));
    if old as i16 <= 1 {
        m.ram.set_w(t + COUNT, 6);
        if m.ram.w(t + 46) != 66 {
            let code = m.ram.w(t + 46).wrapping_add(1);
            m.ram
                .set_w(t + 46, if code as i16 > 73 { 64 } else { code });
        }
    }
    if (m.ram.w(t + X) as i16) < -104 {
        crate::ending_objects::object_depth(m, t);
        return;
    }
    m.ram.set_l(t + 28, 0xb7b4a);
    m.ram.set_b(0x406eea, 1);
    m.ram.set_w(0x407a48, m.ram.w(0x407a48).wrapping_add(3));
    m.ram.set_w(t + COUNT, 0);
    sound(m, p, 356);
    sound(m, p, 373);
    m.ram.set_w(t + SPEED, 256);
    m.ram.set_w(0x406fc8, 0x9999);
    m.ram.set_l(0x406ea0, t);
    word(m, 1, 16384);
    m.residue.d[2] = 0xc0001;
    crate::round_video::palettes(m, p, 454, 16384, 0xc0001);
    m.ram.set_b(0x406b0e, 129);
    m.ram.set_w(t + 56, 0);
    m.ram.set_b(t + 90, 16);
    m.ram.set_b(t + 91, 16);
}
