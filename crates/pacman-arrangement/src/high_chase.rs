//! Bouncing ending actor and its burst, routines 0xb7f36..0xb89bc.
//! Roles are inferred. +58 is speed, +80/+82 a signed direction vector,
//! +74/+76 burst delays, +116 the scoring controller, and +124/+126 angles.
use crate::{Native, program::Program};
use ncv2_core::system::{Halt, Machine, tasks};
pub const HANDLERS: &[Native] = &[
    Native::new(0xb7e42, accelerate_start),
    Native::new(0xb7e80, accelerate),
    Native::new(0xb8a3c, shake_start),
    Native::new(0xb8a58, shake),
    Native::new(0xb7b4a, pursuit),
    Native::new(0xb7f36, bounce),
    Native::new(0xb8398, burst),
    Native::new(0xb885c, wait_children),
    Native::new(0xb88c8, burst_spark),
    Native::new(0xb8924, burst_shape),
    Native::new(0xb89ae, flight_start),
];
const Y: u32 = 32;
const X: u32 = 36;
fn word(m: &mut Machine, r: usize, v: u16) {
    m.residue.d[r] = (m.residue.d[r] & 0xffff0000) | u32::from(v);
}
fn lowbyte(m: &mut Machine, r: usize, v: u8) {
    m.residue.d[r] = (m.residue.d[r] & 0xffffff00) | u32::from(v);
}
fn tick(m: &mut Machine, a: u32) -> bool {
    let old = m.ram.b(a);
    m.ram.set_b(a, old.wrapping_sub(1));
    old as i8 <= 1
}
fn sound(m: &mut Machine, p: &Program, code: u16) {
    crate::ghost_sprite::sound(m, p, code, 1);
}
/// Routine 0x2bee: retain the cosine interpolation product's high word.
pub(crate) fn vector(m: &mut Machine, p: &Program, angle: u16) -> (u16, u16) {
    let (y, x) = crate::round_banner::vector(p, angle);
    word(m, 1, y);
    let phase = angle.wrapping_add(16384) & 0xff00;
    let a = p.w(0x2ece + u32::from(phase >> 7));
    let b = p.w(0x2ece + u32::from(phase.wrapping_add(256) >> 7));
    let product = (i32::from(b.wrapping_sub(a) as i16) * i32::from(angle & 255)) >> 8;
    m.residue.d[2] = (product as u32 & 0xffff0000) | u32::from(x);
    (y, x)
}
pub(crate) fn aim(m: &mut Machine, p: &Program, y: u16, x: u16) -> u16 {
    word(m, 1, y);
    word(m, 2, x);
    let angle = crate::round_banner::angle(p, y, x);
    vector(m, p, angle);
    angle
}
pub(crate) fn move_actor(m: &mut Machine, t: u32) {
    m.residue.d[3] = 6;
    let speed = i32::from(m.ram.w(t + 58) as i16);
    let dy = (speed * i32::from(m.ram.w(t + 80) as i16)) >> 6;
    let dx = (speed * i32::from(m.ram.w(t + 82) as i16)) >> 6;
    m.residue.d[1] = dy as u32;
    m.ram.set_l(t + Y, m.ram.l(t + Y).wrapping_sub(dy as u32));
    m.ram.set_l(t + X, m.ram.l(t + X).wrapping_sub(dx as u32));
}
fn kill(m: &mut Machine, p: &Program, t: u32) {
    tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    tasks::kill(&mut m.ram, t).unwrap();
}
/// Routine 0xb7f36: steer rebounds toward the nearest player's Y position.
pub fn bounce(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(0x406ee2) {
        8 => return,
        12 => {
            crate::ending_objects::retire(m, p, t);
            return;
        }
        _ => {}
    }
    if m.ram.w(0x407a48) == 3 && !marker(m, p, t) {
        return;
    }
    if m.ram.w(0x407a48) == 1 {
        begin_burst(m, p, t);
        return;
    }
    let speed = m.ram.w(t + 58).wrapping_add(10);
    m.ram
        .set_w(t + 58, if speed as i16 > 704 { 704 } else { speed });
    word(m, 6, 32767);
    word(m, 7, 32767);
    let players = [m.ram.l(0x406e78), m.ram.l(0x406e7c)];
    for (i, player) in players.into_iter().enumerate() {
        if player != 0 {
            word(
                m,
                6 + i,
                (m.ram.w(player + Y).wrapping_sub(m.ram.w(t + Y)) as i16).wrapping_abs() as u16,
            );
        }
    }
    let player = players[usize::from(m.residue.d[6] as u16 as i16 > m.residue.d[7] as u16 as i16)];
    let (y, x) = if player == 0 {
        (124u16, (-128i16) as u16)
    } else {
        (m.ram.w(player + Y), m.ram.w(player + X))
    };
    let angle = aim(
        m,
        p,
        y.wrapping_sub(m.ram.w(t + Y)),
        x.wrapping_sub(m.ram.w(t + X)),
    );
    m.ram.set_w(t + if player == 0 { 124 } else { 126 }, angle);
    m.ram.set_w(0x408086, m.residue.d[1] as u16);
    m.ram.set_w(0x40808a, m.residue.d[2] as u16);
    move_actor(m, t);
    m.ram.set_w(0x40809e, 0);
    for (field, boundary, position, vector_field, less) in [
        (Y, 41i16, 44i16, 80, true),
        (Y, 207, 204, 80, false),
        (X, -70, -72, 82, false),
        (X, -271, -269, 82, true),
    ] {
        let current = m.ram.w(t + field) as i16;
        if if less {
            current < boundary
        } else {
            current > boundary
        } {
            m.ram.set_w(0x40809e, 1);
            m.ram.set_w(t + field, position as u16);
            m.ram
                .set_w(t + vector_field, m.ram.w(t + vector_field).wrapping_neg());
            m.ram.set_w(t + 58, m.ram.w(t + 58).wrapping_sub(208));
            sound(m, p, 340);
        }
    }
    if m.ram.w(0x40809e) != 0 {
        let same_x = ((m.ram.w(t + 82) as i16) < 0) == ((m.ram.w(0x40808a) as i16) < 0);
        lowbyte(
            m,
            1,
            if (m.ram.w(0x40808a) as i16) < 0 {
                255
            } else {
                0
            },
        );
        let same_y = ((m.ram.w(t + 80) as i16) < 0) == ((m.ram.w(0x408086) as i16) < 0);
        if same_x {
            lowbyte(
                m,
                1,
                if (m.ram.w(0x408086) as i16) < 0 {
                    255
                } else {
                    0
                },
            );
        }
        let same = same_x && same_y;
        let index = m.ram.w(0x406eee) & 30;
        let weight = p.w(if same { 0xb81e6 } else { 0xb8270 } + u32::from(index));
        word(m, 3, weight);
        let old_y = m.ram.w(t + 80);
        let old_x = m.ram.w(t + 82);
        m.ram.set_w(if same { 0x408096 } else { 0x40808e }, old_y);
        word(m, 1, m.ram.w(0x408086));
        m.ram.set_w(if same { 0x40809a } else { 0x408092 }, old_x);
        if !same || weight != 0 {
            let weight = if same {
                weight.wrapping_add(84)
            } else {
                weight
            };
            word(m, 3, weight);
            let complement = 128u16.wrapping_sub(weight);
            word(m, 4, complement);
            let target_y =
                i32::from(m.ram.w(0x408086) as i16).wrapping_mul(i32::from(weight as i16));
            let target_x =
                i32::from(m.ram.w(0x40808a) as i16).wrapping_mul(i32::from(weight as i16));
            let y = i32::from(old_y as i16)
                .wrapping_mul(i32::from(complement as i16))
                .wrapping_add(target_y)
                >> 7;
            let x = i32::from(old_x as i16)
                .wrapping_mul(i32::from(complement as i16))
                .wrapping_add(target_x)
                >> 7;
            m.residue.d[1] = (target_y as u32 & 0xffff0000) | u32::from(y as u16);
            m.residue.d[2] = (target_x as u32 & 0xffff0000) | u32::from(x as u16);
        }
        let y = (m.residue.d[1] as u16).wrapping_neg();
        let x = (m.residue.d[2] as u16).wrapping_neg();
        let angle = aim(m, p, y, x);
        let (y, x) = crate::round_banner::vector(p, angle);
        m.ram.set_w(t + 80, y);
        m.ram.set_w(t + 82, x);
    }
    if (m.ram.w(t + 58) as i16) < 64 {
        m.ram.set_w(t + 58, 64);
    }
    if tick(m, t + 78) {
        let code = m.ram.w(t + 46).wrapping_add(1);
        m.ram
            .set_w(t + 46, if code as i16 > 73 { 64 } else { code });
        m.ram.set_b(t + 78, 2);
    }
    if m.ram.w(0x406eee).wrapping_add(9) & 31 == 0 {
        sound(m, p, 373);
    }
    contacts(m, p, t);
    crate::ending_objects::object_depth(m, t);
}
/// Routine 0xb9a50: find a marker cell, saving every incoming register.
fn marker(m: &mut Machine, p: &Program, t: u32) -> bool {
    let saved = m.residue;
    let frame = m.ram.w(0x406eee);
    let start = (frame >> 8) & 31;
    let mut column = frame & 31;
    if column > 25 {
        column -= 18;
    }
    let row = (column + 9) << 5;
    let Some(y_index) = (0..32u16)
        .map(|n| start.wrapping_add(n * 3) & 31)
        .find(|i| m.ram.b(0x407012 + u32::from(row + *i)) == 1)
    else {
        word(m, 1, row);
        m.halt = Some(Halt::DiagnosticLoop { address: 0xb9a7e });
        return false;
    };
    let x = (row >> 2).wrapping_neg();
    word(m, 1, x);
    word(m, 2, row + y_index);
    word(m, 5, y_index << 3);
    let Some(c) = crate::task::spawn(m, p, t, 3, 0xb9b32, 0xb9af0) else {
        m.halt = Some(Halt::CpuFault { address: 0x8426a });
        return false;
    };
    for (f, v) in [
        (Y, y_index << 3),
        (X, x),
        (50, 5),
        (46, 156),
        (44, 1),
        (40, 8),
        (42, 5),
        (52, 1),
    ] {
        m.ram.set_w(c + f, v);
    }
    sound(m, p, 314);
    m.ram.set_w(0x407a48, m.ram.w(0x407a48).wrapping_sub(1));
    m.residue = saved;
    true
}
/// Routine 0xb8ba8: rectangular contacts with the two players.
fn contacts(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(0x408052) != 0 {
        return;
    }
    word(m, 1, m.ram.w(t + X).wrapping_sub(9));
    word(m, 4, m.ram.w(t + X).wrapping_add(16));
    word(m, 2, m.ram.w(t + Y).wrapping_sub(22));
    word(m, 3, m.ram.w(t + Y).wrapping_add(22));
    for slot in [0x406e78, 0x406e7c] {
        let a = m.ram.l(slot);
        if a == 0 {
            continue;
        }
        let y = m.ram.w(a + Y) as i16;
        let x = m.ram.w(a + X) as i16;
        if x < (m.residue.d[1] as u16 as i16)
            || x > (m.residue.d[4] as u16 as i16)
            || y < (m.residue.d[2] as u16 as i16)
            || y > (m.residue.d[3] as u16 as i16)
            || m.ram.w(a + 96) as i16 > 0
        {
            continue;
        }
        let old = m.ram.b(a + 55);
        let active = old.wrapping_sub(1);
        if (active as i8) < 0 {
            continue;
        }
        m.ram.set_b(a + 55, active);
        if old as i8 > 1 {
            continue;
        }
        m.ram.set_l(a + 112, m.ram.l(a + 28));
        m.ram.set_l(a + 28, 0x93a26);
        m.ram.set_w(a + 48, m.ram.w(a + 48).wrapping_sub(2));
        sound(m, p, 369);
    }
}
/// Routine 0xb82f4: turn toward the burst target and initialize its delays.
fn begin_burst(m: &mut Machine, p: &Program, t: u32) {
    aim(
        m,
        p,
        124u16.wrapping_sub(m.ram.w(t + Y)),
        (-168i16 as u16).wrapping_sub(m.ram.w(t + X)),
    );
    m.ram.set_w(t + 80, m.residue.d[1] as u16);
    m.ram.set_w(t + 82, m.residue.d[2] as u16);
    m.ram.set_w(t + 58, 119);
    m.ram.set_l(t + 28, 0xb8398);
    sound(m, p, 377);
    if m.ram.w(0x4004fc) == m.ram.w(0x4004fe) {
        m.ram.set_w(0x400500, (-522i16) as u16);
        m.ram.set_w(0x400502, 15388);
        m.ram.set_l(0x4004fc, 256);
    }
    let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
        p.b(0x1481e + i as u32)
    }));
    ncv2_core::sound::request(&mut m.ram, &channels, 402 | 0x2000);
    m.ram.set_w(t + 74, 90);
    m.ram.set_w(t + 76, 300);
    burst(m, p, t);
}
/// Routine 0xb8398: shake around the target, then allocate the burst family.
pub fn burst(m: &mut Machine, p: &Program, t: u32) {
    move_actor(m, t);
    word(m, 4, m.ram.w(t + Y));
    word(m, 5, m.ram.w(t + X));
    let y = m.residue.d[4] as u16;
    // The original's second wide check repeats Y rather than using X.
    if y.wrapping_sub(124).wrapping_add(16) < 32
        && y.wrapping_sub((-128i16) as u16).wrapping_add(16) < 32
    {
        m.ram.set_w(t + 58, 128);
        word(m, 4, 124);
    }
    if (m.residue.d[4] as u16).wrapping_sub(124).wrapping_add(4) < 8 {
        m.ram.set_w(t + 58, 32);
        word(m, 4, 124);
    }
    let frame = m.ram.w(0x406e66);
    word(m, 1, frame.wrapping_add(1) & 3);
    if frame.wrapping_add(1) & 3 == 0 {
        word(m, 3, m.ram.w(0x400cb2) & 14);
        word(
            m,
            4,
            (m.residue.d[4] as u16).wrapping_add(p.w(0xb8400 + u32::from(m.ram.w(0x400cb2) & 14))),
        );
    }
    word(m, 3, frame & 30);
    word(
        m,
        5,
        (m.residue.d[5] as u16).wrapping_add(p.w(0xb8410 + u32::from(frame & 30))),
    );
    m.ram.set_w(t + Y, m.residue.d[4] as u16);
    m.ram.set_w(t + X, m.residue.d[5] as u16);
    word(m, 3, frame.wrapping_add(3) & 15);
    if frame.wrapping_add(3) & 15 == 0 {
        m.ram.set_w(t + 46, if frame & 16 == 0 { 74 } else { 75 });
    }
    if frame & 7 == 0 {
        let old = m.ram.b(0x406b0f);
        m.ram.set_b(0x406b0f, if old == 254 { 128 } else { 254 });
    }
    let old = m.ram.w(t + 74);
    m.ram.set_w(t + 74, old.wrapping_sub(1));
    if old as i16 <= 1 {
        let parent = m.ram.l(t + 12);
        let Some(c) = crate::task::spawn(m, p, parent, 3, 0x8e568, 0xb854c) else {
            return;
        };
        let random = m.ram.w(0x400cb2) & 16382;
        let dy = i16::from(p.w(0x99a94 + u32::from(random)) as u8 as i8) >> 3;
        let dx = i16::from(p.w(0x99a96 + u32::from(random)) as u8 as i8) >> 3;
        word(m, 2, dx as u16);
        let cfg = m.ram.l(0x406b62);
        let colour = if cfg < 0x400000 {
            p.b(cfg + 5)
        } else {
            m.ram.b(cfg + 5)
        };
        for (f, v) in [
            (Y, m.ram.w(t + Y)),
            (X, m.ram.w(t + X)),
            (40, 16u16.wrapping_add(dy as u16)),
            (42, 16u16.wrapping_add(dx as u16)),
            (44, 2),
            (52, 65535),
            (46, 240),
            (120, 245),
            (48, m.ram.w(t + 48)),
        ] {
            m.ram.set_w(c + f, v);
        }
        m.ram.set_b(c + 51, colour);
        m.ram.set_b(c + 78, 4);
        sound(m, p, 379);
        m.ram.set_w(t + 74, (m.ram.w(0x400cb2) >> 3) & 31);
    }
    let old = m.ram.w(t + 76);
    m.ram.set_w(t + 76, old.wrapping_sub(1));
    if old as i16 > 1 {
        return;
    }
    m.residue.d[7] = 5;
    for i in 0..6 {
        let Some(c) = crate::task::spawn(m, p, t, 3, 0xb88c8, 0xb860e) else {
            return;
        };
        vector(m, p, p.w(0xb888c + i * 4));
        for (f, v) in [
            (46, 240),
            (80, m.residue.d[1] as u16),
            (82, m.residue.d[2] as u16),
            (58, 1280),
            (Y, m.ram.w(t + Y)),
            (X, m.ram.w(t + X)),
            (52, p.w(0xb888e + i * 4)),
            (40, 16),
            (42, 16),
            (50, 13),
            (44, 2),
        ] {
            m.ram.set_w(c + f, v);
        }
        m.ram.set_b(c + 78, 5);
        word(m, 7, (m.residue.d[7] as u16).wrapping_sub(1));
    }
    m.residue.d[7] = 5;
    m.residue.d[5] = 0;
    for i in 0..6 {
        let Some(c) = crate::task::spawn(m, p, t, 3, 0xb8924, 0xb86a8) else {
            return;
        };
        vector(m, p, p.w(0xb88a4 + i * 6));
        for (f, v) in [
            (46, 21),
            (80, m.residue.d[1] as u16),
            (82, m.residue.d[2] as u16),
            (58, 1536),
            (Y, m.ram.w(t + Y)),
            (X, m.ram.w(t + X)),
            (52, p.w(0xb88a6 + i * 6)),
            (50, p.w(0xb88a8 + i * 6)),
            (40, 16),
            (42, 16),
            (74, i as u16),
            (76, 0),
        ] {
            m.ram.set_w(c + f, v);
        }
        m.ram.set_b(c + 78, 0);
        m.ram.set_b(c + 79, 2);
        word(m, 5, (i + 1) as u16);
        word(m, 7, (m.residue.d[7] as u16).wrapping_sub(1));
    }
    for code in [379, 645, 69] {
        sound(m, p, code);
    }
    m.residue.d[7] = 15;
    let random = m.ram.w(0x406eee) & 8190;
    for i in 0..16 {
        let a = 0x99a94 + u32::from(random) + i * 4;
        let Some(c) = tasks::spawn(&mut m.ram, t, 3) else {
            crate::task::overflow(m, p, t);
            return;
        };
        m.ram.set_l(c + 28, 0xb89ae);
        let first = p.w(a);
        let second = p.w(a + 2);
        let y = m
            .ram
            .w(t + Y)
            .wrapping_add(if (first as i16) < 4096 { first & 31 } else { 0 });
        let mut x = m.ram.w(t + X).wrapping_sub(if (first as i16) >= 4096 {
            first & 31
        } else {
            0
        });
        x = if (second as i16) < 4096 {
            x.wrapping_add(second & 31)
        } else {
            x.wrapping_sub(second & 31)
        };
        for (f, v) in [(Y, y), (X, x), (46, 80), (40, 4), (42, 4), (52, 1)] {
            m.ram.set_w(c + f, v);
        }
        m.ram.set_l(c + 120, a);
        word(m, 7, (m.residue.d[7] as u16).wrapping_sub(1));
    }
    crate::player_movement::award_score(m, p, m.ram.l(t + 116), 1048576);
    m.residue.d[7] = 4;
    for i in 0..5 {
        let Some(c) = crate::task::spawn(m, p, t, 3, 0x8cac8, 0xb8830) else {
            return;
        };
        for (f, v) in [
            (Y, m.ram.w(t + Y)),
            (X, m.ram.w(t + X)),
            (46, p.w(0xb8878 + i * 4)),
            (40, p.w(0xb887a + i * 4)),
            (42, 4),
            (124, 1),
            (74, 150),
            (76, 4),
            (120, 65535),
            (52, 1),
        ] {
            m.ram.set_w(c + f, v);
        }
        m.ram.set_b(c + 78, 90);
        word(m, 7, (m.residue.d[7] as u16).wrapping_sub(1));
    }
    m.ram.set_l(t + 28, 0xb885c);
    m.ram.set_w(t + 52, 0);
    m.ram.set_w(t + 56, 22883);
    wait_children(m, p, t);
}
/// Routine 0xb885c: wait for all but one child before removing the actor.
pub fn wait_children(m: &mut Machine, p: &Program, t: u32) {
    if (m.ram.w(t + 16) as i16) <= 1 {
        m.ram.set_w(0x407a48, 0);
        kill(m, p, t);
    }
}
/// Routine 0xb88c8: decelerate the blinking spark and advance its sprite.
pub fn burst_spark(m: &mut Machine, _: &Program, t: u32) {
    move_actor(m, t);
    m.ram.set_w(t + 58, m.ram.w(t + 58).wrapping_sub(64));
    m.ram.set_w(t + 52, !m.ram.w(t + 52));
    if tick(m, t + 78) {
        m.ram.set_b(t + 78, 5);
        let code = m.ram.w(t + 46).wrapping_add(1);
        m.ram.set_w(t + 46, code);
        if code as i16 > 245 {
            tasks::kill(&mut m.ram, t).unwrap();
        }
    }
}
/// Routine 0xb8924: decelerate a shape while cycling its records and colour.
pub fn burst_shape(m: &mut Machine, p: &Program, t: u32) {
    move_actor(m, t);
    m.ram.set_w(t + 58, m.ram.w(t + 58).wrapping_sub(64));
    m.ram.set_w(t + 52, !m.ram.w(t + 52));
    if tick(m, t + 78) {
        m.ram.set_b(t + 78, 5);
        let index = m.ram.w(t + 76);
        let a = 0xb890e + u32::from(index);
        let code = p.b(a);
        lowbyte(m, 1, code);
        if code == 0 {
            tasks::kill(&mut m.ram, t).unwrap();
            return;
        }
        for (f, v) in [
            (47, code),
            (45, p.b(a + 1)),
            (41, p.b(a + 2)),
            (43, p.b(a + 3)),
        ] {
            m.ram.set_b(t + f, v);
        }
        m.ram.set_w(t + 76, index.wrapping_add(4));
    }
    if tick(m, t + 79) {
        m.ram.set_b(t + 79, 2);
        let index = m.ram.w(t + 74).wrapping_add(1) & 7;
        let cfg = m.ram.l(0x406b62);
        let a = cfg + u32::from(index);
        m.ram
            .set_b(t + 51, if a < 0x400000 { p.b(a) } else { m.ram.b(a) });
        m.ram.set_w(t + 74, index);
    }
}
/// Routine 0xb89ae: initialize the stream particle's horizontal speed.
pub fn flight_start(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_w(t + 58, 16);
    m.ram.set_l(t + 28, 0xb89bc);
    crate::ending_objects::stream_flight(m, p, t);
}

/// Routine 0xb7b4a: pursue the closest player's Y while interpolating the
/// four progress palettes (role inferred), before the bouncing phase.
pub fn pursuit(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(0x406ee2) {
        8 => return,
        12 => {
            crate::ending_objects::retire(m, p, t);
            return;
        }
        _ => {}
    }
    if m.ram.w(0x407a48) == 1 {
        begin_burst(m, p, t);
        return;
    }
    let state = m.ram.w(t + 56);
    m.ram.set_w(
        t + 58,
        p.w(0xb7b42 + u32::from(state))
            .wrapping_add(if m.ram.w(0x406eec) == 257 { 8 } else { 0 }),
    );
    let base = match state {
        0 => 0,
        2 => 38,
        4 => 77,
        6 => 115,
        _ => panic!("invalid pursuit phase {state}"),
    };
    let progress = (base as u16)
        .wrapping_add(m.ram.w(0x407a4a))
        .wrapping_sub(m.ram.w(0x407a48));
    m.residue.d[1] = u32::from(progress);
    if state != 0 || progress as i16 >= 2 {
        let dividend = u32::from(progress) << 7;
        let quotient = dividend / 38;
        let divided = if quotient > 65535 {
            dividend
        } else {
            ((dividend % 38) << 16) | quotient
        };
        m.residue.d[1] = divided;
        let source = match state {
            0 => 0x904c,
            2 => 0x907c,
            4 => 0x90ac,
            _ => 0x90dc,
        };
        pursuit_palette(m, p, source, source + 48, divided as u8);
    }
    let old = m.ram.w(t + 74);
    m.ram.set_w(t + 74, old.wrapping_sub(1));
    if old as i16 <= 1 {
        word(m, 6, 32767);
        word(m, 7, 32767);
        let players = [m.ram.l(0x406e78), m.ram.l(0x406e7c)];
        for (i, player) in players.into_iter().enumerate() {
            if player != 0 {
                word(
                    m,
                    6 + i,
                    (m.ram.w(player + Y).wrapping_sub(m.ram.w(t + Y)) as i16).wrapping_abs() as u16,
                );
            }
        }
        let player =
            players[usize::from(m.residue.d[6] as u16 as i16 > m.residue.d[7] as u16 as i16)];
        let (y, x) = if player == 0 {
            (124u16, (-128i16) as u16)
        } else {
            (m.ram.w(player + Y), m.ram.w(player + X))
        };
        m.residue.d[7] = 0;
        let previous = m.ram.w(t + 124);
        let angle = aim(
            m,
            p,
            y.wrapping_sub(m.ram.w(t + Y)),
            x.wrapping_sub(m.ram.w(t + X)),
        );
        m.residue.d[7] = if previous == angle { 0 } else { 255 };
        m.ram.set_w(t + 124, angle);
        m.ram.set_w(t + 80, m.residue.d[1] as u16);
        m.ram.set_w(t + 82, m.residue.d[2] as u16);
        let phase = angle.wrapping_add(32768);
        let mut index = phase / 2731;
        if phase % 2731 > 1365 {
            index += 1;
        }
        m.ram.set_w(t + 74, 60);
        if m.residue.d[7] != 0 {
            let old = m.ram.b(t + 91);
            m.ram.set_b(
                t + 91,
                if old as i8 <= 2 {
                    1
                } else {
                    old.wrapping_sub(2)
                },
            );
        }
        m.ram.set_b(t + 79, p.b(0xb7d64 + u32::from(index)));
    }
    move_actor(m, t);
    for (field, boundary, less) in [
        (Y, 41i16, true),
        (Y, 207, false),
        (X, -77, false),
        (X, -271, true),
    ] {
        let value = m.ram.w(t + field) as i16;
        if if less {
            value < boundary
        } else {
            value > boundary
        } {
            m.ram.set_w(t + field, boundary as u16);
            m.ram.set_w(t + 74, 0);
        }
    }
    if tick(m, t + 91) {
        let phase = m.ram.b(t + 90).wrapping_add(2);
        m.ram.set_b(t + 90, phase);
        let code = m
            .ram
            .b(t + 79)
            .wrapping_add(p.w(0xb7e32 + u32::from(phase & 6)) as u8);
        lowbyte(m, 1, code);
        if code as i8 > 73 {
            word(m, 1, 64);
        } else if (code as i8) < 64 {
            word(m, 1, 73);
        }
        m.ram.set_b(t + 47, m.residue.d[1] as u8);
        m.ram.set_b(t + 91, p.w(0xb7e3a + u32::from(state)) as u8);
    }
    contacts(m, p, t);
    crate::ending_objects::object_depth(m, t);
}
/// Routine 0x84d38's ROM-to-ROM palette case, needed by 0xb7b4a.
fn pursuit_palette(m: &mut Machine, p: &Program, source: u32, target: u32, level: u8) {
    for i in 0..48 {
        let from = p.b(source + i);
        let to = p.b(target + i);
        let colour = if level & 128 != 0 {
            to
        } else {
            from.wrapping_add(
                (i16::from(to.wrapping_sub(from) as i8).wrapping_mul(i16::from(level)) >> 7) as u8,
            )
        };
        m.ram.set_b(0x406e36 + i, colour);
    }
    m.ram.set_b(0x406b0f, 255);
    for i in 0..48 {
        m.ram.set_b(0x406ad0 + i, m.ram.b(0x406e36 + i));
    }
}

/// Routine 0xb7e42: start the accelerating pre-bounce animation.
pub fn accelerate_start(m: &mut Machine, p: &Program, t: u32) {
    for (f, v) in [(74, 6), (76, 6), (46, 66)] {
        m.ram.set_w(t + f, v);
    }
    m.ram.set_b(t + 78, 10);
    m.ram.set_l(t + 28, 0xb7e80);
    sound(m, p, 337);
    accelerate(m, p, t);
}
/// Routine 0xb7e80: shorten the animation delay, then launch the bounce.
pub fn accelerate(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(0x406ee2) {
        8 => return,
        12 => {
            crate::ending_objects::retire(m, p, t);
            return;
        }
        _ => {}
    }
    if tick(m, t + 78) {
        let next = m.ram.w(t + 76).wrapping_sub(1);
        m.ram
            .set_w(t + 76, if (next as i16) < 2 { 2 } else { next });
        m.ram.set_b(t + 78, 10);
    }
    let old = m.ram.w(t + 74);
    m.ram.set_w(t + 74, old.wrapping_sub(1));
    if old as i16 <= 1 {
        let mut code = m.ram.w(t + 46).wrapping_add(1);
        if code as i16 > 73 {
            code = 64;
        }
        m.ram.set_w(t + 46, code);
        if code == 66 && m.ram.w(t + 76) == 2 {
            let (y, x) = vector(m, p, 9466);
            m.ram.set_w(t + 124, 9466);
            m.ram.set_w(t + 80, y);
            m.ram.set_w(t + 82, x);
            sound(m, p, 330);
            m.ram.set_l(t + 28, 0xb7f36);
            m.ram.set_w(t + 58, 32);
            m.ram.set_b(t + 78, 2);
            bounce(m, p, t);
            return;
        }
        m.ram.set_w(t + 74, m.ram.w(t + 76));
    }
    contacts(m, p, t);
    crate::ending_objects::object_depth(m, t);
}
/// Routine 0xb8a3c: initialize the short shaking continuation.
pub fn shake_start(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_w(t + 56, m.ram.w(t + 56).wrapping_add(2));
    m.ram.set_w(t + 46, 74);
    m.ram.set_w(t + 74, 0);
    m.ram.set_w(t + 76, 32);
    m.ram.set_l(t + 28, 0xb8a58);
    shake(m, p, t);
}
/// Routine 0xb8a58: shake horizontally, emitting four initial sparks.
pub fn shake(m: &mut Machine, p: &Program, t: u32) {
    let phase = m.ram.w(t + 74);
    word(m, 3, (phase & 15) * 2);
    word(
        m,
        5,
        m.ram
            .w(t + X)
            .wrapping_add(p.w(0xb8a1c + u32::from((phase & 15) * 2))),
    );
    m.ram.set_w(t + X, m.residue.d[5] as u16);
    word(m, 3, phase.wrapping_add(3) & 15);
    if phase.wrapping_add(3) & 15 == 0 {
        m.ram.set_w(t + 46, if phase & 16 == 0 { 74 } else { 75 });
    }
    if phase & 7 == 0 {
        m.ram
            .set_b(0x406b0f, if m.ram.b(0x406b0f) == 254 { 128 } else { 254 });
    }
    if phase as i16 <= 3 {
        let parent = m.ram.l(t + 12);
        let Some(c) = crate::task::spawn(m, p, parent, 3, 0x8e568, 0xb8b60) else {
            return;
        };
        let index = u32::from(m.ram.w(0x400cb2) & 16382);
        let dy = (i16::from(p.w(0x99a94 + index) as u8 as i8) >> 3) as u16;
        let dx = (i16::from(p.w(0x99a96 + index) as u8 as i8) >> 3) as u16;
        word(m, 2, dx);
        for (f, v) in [
            (32, m.ram.w(t + 32)),
            (36, m.ram.w(t + 36)),
            (40, 16u16.wrapping_add(dy)),
            (42, 16u16.wrapping_add(dx)),
            (44, 2),
            (52, 65535),
            (46, 240),
            (120, 245),
            (48, m.ram.w(t + 48)),
        ] {
            m.ram.set_w(c + f, v);
        }
        let cfg = m.ram.l(0x406b62);
        let colour = if cfg < 0x400000 {
            p.b(cfg + 5)
        } else {
            m.ram.b(cfg + 5)
        };
        m.ram.set_b(c + 51, colour);
        m.ram.set_b(c + 78, 4);
        sound(m, p, 379);
    }
    m.ram.set_w(t + 74, phase.wrapping_add(1));
    let old = m.ram.w(t + 76);
    m.ram.set_w(t + 76, old.wrapping_sub(1));
    if old as i16 <= 1 {
        m.ram.set_l(t + 28, m.ram.l(t + 112));
    }
}
