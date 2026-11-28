//! Collectible ending marker and its three companion actors (roles inferred),
//! routines 0xb9b32..0xba3c2. +120 points to the actor being approached;
//! +124 changes from a word angle to a six-byte animation-record cursor.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};
pub const HANDLERS: &[Native] = &[
    Native::new(0xb9b32, collectible),
    Native::new(0xb9e22, first_approach),
    Native::new(0xba00a, second_approach),
    Native::new(0xba1e6, third_approach),
    Native::new(0xb9ef2, first_wait),
    Native::new(0xba0e2, second_wait),
    Native::new(0xb9f62, first_sequence),
    Native::new(0xba152, second_sequence),
    Native::new(0xba32e, third_sequence),
    Native::new(0xb9fec, blink_wait),
];
const Y: u32 = 32;
const X: u32 = 36;
fn word(m: &mut Machine, r: usize, v: u16) {
    m.residue.d[r] = (m.residue.d[r] & 0xffff0000) | u32::from(v);
}
fn read(m: &Machine, p: &Program, a: u32) -> u8 {
    if a < 0x400000 { p.b(a) } else { m.ram.b(a) }
}
fn sound(m: &mut Machine, p: &Program, code: u16) {
    crate::ghost_sprite::sound(m, p, code, 1);
}
fn near(value: u16, centre: u16, radius: u16) -> bool {
    value.wrapping_sub(centre).wrapping_add(radius) < radius * 2
}
/// Routine 0xb9b32: collect the marker, start the three actors and particles.
pub fn collectible(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(0x406ee2) {
        8 => return,
        12 => {
            crate::ending_objects::retire(m, p, t);
            return;
        }
        _ => {}
    }
    let phase = m.ram.w(t + 74).wrapping_add(1);
    m.ram.set_w(t + 74, phase);
    word(m, 1, phase & 7);
    m.ram
        .set_b(t + 47, p.b(0xb9b2e + u32::from((phase & 48) >> 4)));
    if phase & 7 == 0 {
        m.ram.set_b(t + 51, m.ram.b(t + 51) ^ 1);
    }
    let mut player = 0;
    for slot in [0x406e78, 0x406e7c] {
        let a = m.ram.l(slot);
        if a != 0
            && near(m.ram.w(a + Y), m.ram.w(t + Y), 8)
            && near(m.ram.w(a + X), m.ram.w(t + X), 8)
        {
            player = a;
            break;
        }
    }
    if player == 0 {
        return;
    }
    sound(m, p, 311);
    sound(m, p, 305);
    m.ram.set_w(player + 96, 150);
    let parent = m.ram.l(t + 12);
    m.ram.set_l(parent + 116, m.ram.l(player + 12));
    word(m, 1, 4096);
    m.residue.d[2] = 0xc0001;
    crate::round_video::palettes(m, p, 455, 4096, 0xc0001);
    for i in 0..48 {
        m.ram.set_b(0x406da6 + i, m.ram.b(0x406a40 + i));
    }
    m.ram.set_b(0x406b0c, 255);
    for (handler, name) in [(0xb9e22, 0xb9cbe), (0xba00a, 0xb9d3e), (0xba1e6, 0xb9dbe)] {
        let Some(c) = crate::task::spawn(m, p, t, 3, handler, name) else {
            return;
        };
        for (f, v) in [
            (46, 112),
            (50, 4),
            (74, 0),
            (Y, m.ram.w(t + Y)),
            (X, m.ram.w(t + X)),
            (44, 0),
            (58, 256),
            (40, 4),
            (42, 4),
            (52, 4),
        ] {
            m.ram.set_w(c + f, v);
        }
        m.ram.set_l(c + 120, m.ram.l(0x406ea0));
    }
    m.ram.set_w(0x406f74, m.ram.w(t + Y));
    if !crate::high_items::particles(m, p, t, false) {
        return;
    }
    m.ram.set_l(t + 28, 0xb9df0);
    m.ram.set_w(t + 52, 0);
    m.ram.set_w(t + 76, 0);
    crate::ending_objects::parent_slowdown(m, p, t);
}
/// Routine 0xb9e22: approach the first target offset.
pub fn first_approach(m: &mut Machine, p: &Program, t: u32) {
    approach(m, p, t, 0)
}
/// Routine 0xba00a: approach the second target offset.
pub fn second_approach(m: &mut Machine, p: &Program, t: u32) {
    approach(m, p, t, 1)
}
/// Routine 0xba1e6: approach the third target offset.
pub fn third_approach(m: &mut Machine, p: &Program, t: u32) {
    approach(m, p, t, 2)
}
fn offsets(kind: usize) -> (u16, u16) {
    match kind {
        0 => (0, 19),
        1 => ((-34i16) as u16, 10),
        _ => (34, 10),
    }
}
fn approach(m: &mut Machine, p: &Program, t: u32, kind: usize) {
    let a = m.ram.l(t + 120);
    let (dy, dx) = offsets(kind);
    let y = m.ram.w(a + Y).wrapping_add(dy);
    let x = m.ram.w(a + X).wrapping_add(dx);
    if near(m.ram.w(t + Y), y, 11) && near(m.ram.w(t + X), x, 11) {
        let parent = m.ram.l(t + 12);
        m.ram
            .set_w(parent + 76, m.ram.w(parent + 76).wrapping_add(1));
        m.ram.set_l(t + 28, [0xb9ef2, 0xba0e2, 0xba2be][kind]);
        wait(m, p, t, kind);
        return;
    }
    let angle = crate::high_chase::aim(
        m,
        p,
        y.wrapping_sub(m.ram.w(t + Y)),
        x.wrapping_sub(m.ram.w(t + X)),
    );
    m.ram.set_w(t + 124, angle);
    m.ram.set_w(t + 80, m.residue.d[1] as u16);
    m.ram.set_w(t + 82, m.residue.d[2] as u16);
    crate::high_chase::move_actor(m, t);
    let speed = m.ram.w(t + 58).wrapping_add(40);
    m.ram
        .set_w(t + 58, if speed as i16 > 1152 { 1152 } else { speed });
    animate(m, p, t, true);
}
fn animate(m: &mut Machine, p: &Program, t: u32, write_code: bool) {
    if m.ram.b(0x406e67) & 1 != 0 {
        return;
    }
    if write_code {
        m.ram
            .set_w(t + 46, (m.ram.w(t + 46).wrapping_add(1) & 3) + 112);
    }
    let phase = m.ram.w(t + 74).wrapping_add(2) & 6;
    m.ram.set_w(t + 74, phase);
    m.ram.set_w(t + 50, p.w(0xba3c2 + u32::from(phase)));
}
/// Routine 0xb9ef2: cycle colour until all three companions have arrived.
pub fn first_wait(m: &mut Machine, p: &Program, t: u32) {
    wait(m, p, t, 0)
}
/// Routine 0xba0e2: the second companion's synchronized wait.
pub fn second_wait(m: &mut Machine, p: &Program, t: u32) {
    wait(m, p, t, 1)
}
/// Routines 0xb9ef2/0xba0e2/0xba2be omit the sprite-code store in their
/// colour animation. 0xba2be is reached by the third approach's fallthrough.
fn wait(m: &mut Machine, p: &Program, t: u32, kind: usize) {
    animate(m, p, t, false);
    let parent = m.ram.l(t + 12);
    if m.ram.w(parent + 76) != 3 {
        return;
    }
    sound(m, p, 356);
    m.ram.set_l(t + 28, [0xb9f62, 0xba152, 0xba32e][kind]);
    m.ram.set_l(t + 124, [0xba3ca, 0xba468, 0xba506][kind]);
    m.ram.set_b(t + 78, 0);
    sequence(m, p, t, kind);
}
/// Routine 0xb9f62: follow the target and consume the first effect's records.
pub fn first_sequence(m: &mut Machine, p: &Program, t: u32) {
    sequence(m, p, t, 0)
}
/// Routine 0xba152: follow the target and consume the second effect's records.
pub fn second_sequence(m: &mut Machine, p: &Program, t: u32) {
    sequence(m, p, t, 1)
}
/// Routine 0xba32e: follow the target and consume the third effect's records.
pub fn third_sequence(m: &mut Machine, p: &Program, t: u32) {
    sequence(m, p, t, 2)
}
fn sequence(m: &mut Machine, p: &Program, t: u32, kind: usize) {
    let a = m.ram.l(t + 120);
    let (dy, dx) = if kind == 0 { (0, 32) } else { offsets(kind) };
    m.ram.set_w(t + Y, m.ram.w(a + Y).wrapping_add(dy));
    m.ram.set_w(t + X, m.ram.w(a + X).wrapping_add(dx));
    let old = m.ram.b(t + 78);
    m.ram.set_b(t + 78, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    let cursor = m.ram.l(t + 124);
    let attr = read(m, p, cursor);
    if attr != 0 {
        for (f, i) in [(45, 0), (51, 1), (47, 2), (41, 3), (43, 4), (78, 5)] {
            m.ram.set_b(t + f, read(m, p, cursor + i));
        }
        m.ram.set_l(t + 124, cursor + 6);
        return;
    }
    m.ram.set_w(0x407a48, 1);
    let (y, x) = match kind {
        0 => (0i16, 16u16),
        1 => (16, 4),
        _ => (-16, 4),
    };
    m.residue.d[1] = i32::from(y) as u32;
    m.residue.d[2] = u32::from(x);
    m.residue.d[3] = 0;
    let colour = m.ram.w(t + 50);
    crate::player_effects::burst(m, t, y as u16, x, 0);
    word(m, 7, colour ^ 1);
    sound(m, p, 51);
    m.ram.set_l(t + 28, 0xb9fec);
    m.ram.set_w(t + 52, 65535);
    m.ram.set_w(t + 74, 24);
    blink_wait(m, p, t);
}
/// Routine 0xb9fec: blink for a signed countdown and retire without children.
pub fn blink_wait(m: &mut Machine, _: &Program, t: u32) {
    let old = m.ram.w(t + 74);
    m.ram.set_w(t + 74, old.wrapping_sub(1));
    m.ram
        .set_w(t + 52, if old as i16 <= 1 { 0 } else { !m.ram.w(t + 52) });
    if m.ram.w(t + 16) as i16 <= 0 {
        tasks::kill(&mut m.ram, t).unwrap();
    }
}
