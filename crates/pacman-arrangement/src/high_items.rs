//! Item collisions and seven pickup effects (roles inferred), 0xb1e84.
use crate::{Native, program::Program};
use ncv2_core::system::{Halt, Machine, Residue, tasks};
/// The object list can be empty; the original then uses inherited coordinates
/// and the inherited collision countdown instead of loading task locals.
pub const HANDLERS: &[Native] = &[
    Native::new(0xb2e6a, freeze_effect),
    Native {
        inherited: Residue {
            d: [0, 0, 0, 0xffff, 0xffff, 0xffff, 0, 0],
            ..Residue::NONE
        },
        ..Native::new(0xb1e84, pickup)
    },
];
/// Object coordinates, collision countdown, lifetime and effect selector.
const Y: u32 = 32;
const X: u32 = 36;
const COLLISION: u32 = 76;
const LIFETIME: u32 = 74;
const EFFECT: u32 = 124;
fn word(m: &mut Machine, reg: usize, value: u16) {
    m.residue.d[reg] = (m.residue.d[reg] & 0xffff0000) | u32::from(value);
}
fn byte(m: &mut Machine, reg: usize, value: u8) {
    m.residue.d[reg] = (m.residue.d[reg] & 0xffffff00) | u32::from(value);
}
fn near(a: u16, b: u16) -> bool {
    a.wrapping_sub(b).wrapping_add(3) < 6
}
/// Routine 0xb1f8a/0xb2620: clear the item flag and remove the task tree.
fn remove(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_w(0x406f34, 0);
    tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    tasks::kill(&mut m.ram, t).unwrap();
}
/// Routine 0xb1e84: latch nearby objects, collect with either player, or age.
pub fn pickup(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(0x406ee2) != 0 {
        remove(m, p, t);
        return;
    }
    let mut object = m.ram.l(0x406e88);
    if object != 0 {
        word(m, 5, m.ram.w(t + X));
        word(m, 4, m.ram.w(t + Y));
        word(m, 3, m.ram.w(t + COLLISION));
        m.residue.d[2] = m.ram.l(t + 120);
    }
    while object != 0 {
        if near(m.ram.w(object + X), m.residue.d[5] as u16)
            && near(m.ram.w(object + Y), m.residue.d[4] as u16)
            && (m.residue.d[3] as u16 == 0 || object != m.residue.d[2])
        {
            word(m, 3, 116);
            m.ram.set_l(t + 120, object);
        }
        object = m.ram.l(object + 116);
    }
    let saved_d3 = m.residue.d[3];
    m.residue.d[7] = 1;
    for slot in [0x406e78, 0x406e7c] {
        let player = m.ram.l(slot);
        if player != 0
            && near(m.ram.w(player + X), m.residue.d[5] as u16)
            && near(m.ram.w(player + Y), m.residue.d[4] as u16)
        {
            m.ram.set_w(0x406f42, 180);
            let mut code = 305u16;
            if m.ram.w(0x406eec) == 257 {
                let status = m.ram.b(player + 54);
                let flag = if status == 0 { 255 } else { 0 };
                byte(m, 2, flag);
                byte(m, 1, status | flag);
                code = (code & 0xff00) | u16::from((code as u8).wrapping_add(status | flag));
            }
            crate::ghost_sprite::sound(m, p, code, 2);
            let effect = m.ram.w(t + EFFECT);
            if (effect as i16) < 16 && !points(m, p, t, player, 4096) {
                return;
            }
            m.residue.d[3] = saved_d3;
            if apply(m, p, t, player, effect) {
                remove(m, p, t);
            }
            return;
        }
        word(m, 7, (m.residue.d[7] as u16).wrapping_sub(1));
    }
    m.residue.d[3] = saved_d3;
    let collision = saved_d3 as u16;
    if collision != 0 {
        let left = collision.wrapping_sub(1);
        m.ram.set_w(t + COLLISION, left);
        let offset = 58u16.wrapping_sub(left >> 1) & !1;
        let mut value = p.w(0xb2632u32.wrapping_add_signed(i32::from(offset as i16)));
        if m.ram.w(t + 44) == 2 {
            value = value.wrapping_add(9);
        }
        word(m, 3, value);
        m.ram.set_w(t + 42, value);
    }
    if m.ram.w(t + LIFETIME) as i16 <= 120 {
        m.ram.set_w(t + 52, !m.ram.w(t + 52));
    }
    let old = m.ram.w(t + LIFETIME);
    m.ram.set_w(t + LIFETIME, old.wrapping_sub(1));
    if old as i16 <= 1 {
        remove(m, p, t);
    }
}
/// Shared calls at 0xb1f50, 0xb222e and 0xb22a6: display and award points.
fn points(m: &mut Machine, p: &Program, t: u32, player: u32, value: u32) -> bool {
    m.ram.set_w(0x40803a, m.ram.w(t + Y));
    m.ram.set_w(0x40803e, m.ram.w(t + X));
    crate::bonus_object::glyphs(m, p, m.ram.l(t + 12), value);
    if m.halt.is_some() {
        return false;
    }
    crate::player_movement::award_score(m, p, m.ram.l(player + 12), value);
    true
}
/// Routine 0xb25aa: choose the one/two-player sound variant and request it.
fn pickup_sound(m: &mut Machine, p: &Program, player: u32, mut code: u16) {
    let status = m.ram.b(player + 54);
    byte(m, 1, status);
    if m.ram.w(0x406eec) == 257 {
        code = if status == 0 {
            code.wrapping_sub(1)
        } else {
            code.wrapping_add(1)
        };
    }
    crate::ghost_sprite::sound(m, p, code, 1);
}
/// Saved-A5 overflow paths in 0xb2140, 0xb2454, 0xb266e and 0xb2728.
fn allocate(m: &mut Machine, p: &Program, parent: u32, handler: u32, name: u32) -> Option<u32> {
    let c = crate::task::spawn(m, p, parent, 3, handler, name);
    if c.is_none() {
        m.halt = Some(Halt::CpuFault { address: 0x8426a });
    }
    c
}
/// Routines 0xb266e/0xb2728: seven particles, with distinct velocity scaling.
pub(crate) fn particles(m: &mut Machine, p: &Program, player: u32, scaled: bool) -> bool {
    m.residue.d[7] = 6;
    for i in 0..7 {
        let Some(c) = allocate(
            m,
            p,
            player,
            0xb2806,
            if scaled { 0xb270e } else { 0xb27bc },
        ) else {
            return false;
        };
        let table = 0xb27d6 + i * 6;
        let y = p.w(table) as i16;
        let x = p.w(table + 2) as i16;
        let y = if scaled {
            ((i32::from(y) * 3) >> 3) as u16
        } else {
            y as u16
        };
        let x = if scaled {
            ((i32::from(x.wrapping_neg()) * 3) >> 3) as u16
        } else {
            x as u16
        };
        let code = p.w(table + 4);
        for (f, v) in [
            (60, y),
            (62, x),
            (46, code),
            (74, code.wrapping_sub(112)),
            (76, 112),
            (52, 65535),
            (44, 0),
            (40, 4),
            (42, 4),
            (32, m.ram.w(0x406f74)),
            (36, m.ram.w(player + X)),
        ] {
            m.ram.set_w(c + f, v);
        }
        if scaled {
            let cfg = m.ram.l(0x406b62);
            m.ram.set_b(c + 51, read(m, p, cfg + 5));
        } else {
            m.ram.set_w(c + 50, m.ram.w(player + 50));
        }
        if m.residue.d[7] & 1 == 0 {
            m.ram.set_b(c + 51, m.ram.b(c + 51) ^ 1);
        }
        m.ram.set_b(c + 78, 24);
        word(m, 7, (m.residue.d[7] as u16).wrapping_sub(1));
    }
    true
}
fn read(m: &Machine, p: &Program, address: u32) -> u8 {
    if address < 0x100000 {
        p.b(address)
    } else {
        m.ram.b(address)
    }
}
/// Seven targets of the dispatch table at 0xb1f9c (the eighth repeats target 1).
fn apply(m: &mut Machine, p: &Program, t: u32, player: u32, effect: u16) -> bool {
    match effect {
        0 => {
            for (f, v) in [(96, 30), (92, 4), (90, 600)] {
                m.ram.set_w(player + f, v);
            }
            pickup_sound(m, p, player, 337);
            true
        }
        4 | 28 => fright(m, p, t, player),
        8 => {
            m.ram.set_w(player + 96, 30);
            pickup_sound(m, p, player, 337);
            if m.ram.w(player + 92) == 12 {
                let c = m.ram.l(if m.ram.b(player + 54) == 0 {
                    0x406e80
                } else {
                    0x406e84
                });
                m.ram.set_w(c + 120, 600);
            } else {
                m.ram.set_w(player + 92, 12);
                let Some(c) = allocate(m, p, player, 0x95fe6, 0xb21ea) else {
                    return false;
                };
                let bytes: Vec<_> = (0..96).map(|i| m.ram.b(player + 32 + i)).collect();
                for (i, b) in bytes.into_iter().enumerate() {
                    m.ram.set_b(c + 32 + i as u32, b);
                }
                m.ram.set_l(
                    if m.ram.b(player + 54) == 0 {
                        0x406e80
                    } else {
                        0x406e84
                    },
                    c,
                );
                m.ram.set_w(c + 120, 600);
                m.ram.set_b(c + 55, 127);
            }
            particles(m, p, player, false)
        }
        12 => {
            m.ram.set_w(player + 96, 24);
            m.ram.set_w(player + 92, 16);
            pickup_sound(m, p, player, 337);
            particles(m, p, player, true)
        }
        16 => small_score(m, p, t, player),
        20 => {
            let round = m.ram.w(0x406ee4);
            m.residue.d[3] = u32::from(round);
            if round as i16 >= 3 {
                let value = round.wrapping_sub(2);
                m.residue.d[3] = (u32::from(value / 4) << 16) | u32::from(value % 4);
                if value % 4 == 0 {
                    return small_score(m, p, t, player);
                }
            }
            large_score(m, p, t, player)
        }
        24 => extra_life(m, p, t, player),
        _ => panic!("invalid item selector {effect:x}"),
    }
}
/// Routine 0xb1fdc: reposition the linked ghosts and create the timed object.
fn fright(m: &mut Machine, p: &Program, t: u32, player: u32) -> bool {
    crate::ghost_sprite::sound(m, p, 374, 1);
    m.ram.set_w(0x406f40, 180);
    m.ram.set_w(player + 96, 30);
    m.ram.set_w(player + 92, 0);
    pickup_sound(m, p, player, 337);
    let mut object = m.ram.l(0x406e88);
    if object != 0 {
        word(m, 4, m.ram.w(0x406f74));
        word(m, 5, m.ram.w(0x406f76).wrapping_sub(m.ram.w(0x406f78)));
    }
    while object != 0 {
        let shift = m.ram.w(object + 44) & 63;
        let offset = if shift >= 16 {
            0
        } else {
            4u16.wrapping_shl(u32::from(shift))
        };
        for (f, v) in [
            (40, offset),
            (42, offset),
            (62, 1),
            (60, 0),
            (64, 514),
            (66, m.residue.d[4] as u16),
            (68, (m.residue.d[5] as u16).wrapping_add(8)),
            (80, 1024),
            (82, 1024),
            (34, 0),
            (38, 0),
        ] {
            m.ram.set_w(object + f, v);
        }
        m.ram.set_b(object + 85, 224);
        let kind = m.ram.w(object + 20) & 28;
        word(m, 1, kind);
        m.ram
            .set_l(object + 28, if kind == 0 { 0xb2a98 } else { 0xb2aa4 });
        if kind == 16 && m.ram.b(object + 55) == 255 {
            m.ram.set_b(object + 95, 255);
        }
        object = m.ram.l(object + 116);
    }
    let parent = m.ram.l(t + 12);
    if let Some(c) = tasks::spawn(&mut m.ram, parent, 3) {
        m.ram.set_l(c + 28, 0xb287c);
        for (f, v) in [
            (68, m.residue.d[5] as u16),
            (32, m.ram.w(0x406f74)),
            (36, 16),
            (48, 176),
            (46, 214),
            (52, 65535),
            (44, 2),
            (40, 16),
            (42, 16),
        ] {
            m.ram.set_w(c + f, v);
        }
        let cfg = m.ram.l(0x406b62);
        m.ram.set_b(c + 51, read(m, p, cfg + 7));
        for i in 0..8 {
            m.ram.set_b(c + 20 + i, p.b(0xb212e + i));
        }
    }
    true
}
/// Routine 0xb222e: award another score, clear the effect and request sound.
fn small_score(m: &mut Machine, p: &Program, t: u32, player: u32) -> bool {
    if !points(m, p, t, player, 256) {
        return false;
    }
    m.ram.set_w(player + 96, 30);
    m.ram.set_w(player + 92, 0);
    crate::ghost_sprite::sound(m, p, 371, 1);
    true
}
/// Routine 0xb22a6: score and freeze the linked ghosts, backing up a palette.
fn large_score(m: &mut Machine, p: &Program, t: u32, player: u32) -> bool {
    if !points(m, p, t, player, 4096) {
        return false;
    }
    m.ram.set_w(player + 96, 30);
    m.ram.set_w(player + 92, 0);
    crate::ghost_sprite::sound(m, p, 374, 1);
    crate::ghost_sprite::sound(m, p, 356, 1);
    if let Some(c) = tasks::spawn(&mut m.ram, player, 3) {
        m.ram.set_l(c + 28, 0xb2e6a);
        for (f, v) in [
            (32, m.ram.w(player + Y)),
            (36, m.ram.w(player + X)),
            (40, 8),
            (42, 24),
            (46, m.ram.w(t + 46)),
            (50, m.ram.w(t + 50)),
            (52, 65535),
            (44, 2),
        ] {
            m.ram.set_w(c + f, v);
        }
        for i in 0..8 {
            m.ram.set_b(c + 20 + i, p.b(0xb2378 + i));
        }
    }
    m.ram.set_w(0x406f94, 480);
    crate::ghost_sprite::sound(m, p, 334, 1);
    m.residue.d[1] = 1;
    ncv2_core::sound::set_parameter(&mut m.ram, 68, 1);
    let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
        p.b(0x1481e + i as u32)
    }));
    for code in [351, 349, 345] {
        ncv2_core::sound::stop(&mut m.ram, &channels, code);
    }
    m.ram.set_w(0x406f90, 0);
    let cfg = m.ram.l(0x406b62);
    let group = read(m, p, cfg + 6) as i8 as i16 as u16;
    word(m, 2, group);
    m.ram.set_b(
        0x406b00u32.wrapping_add_signed(i32::from(group as i16)),
        255,
    );
    m.residue.d[1] = 1u32 << u32::from(group & 31);
    crate::round_video::palettes(m, p, 194, m.residue.d[1] as u16, 0xc0001);
    m.residue.d[2] = u32::from(group) * 48;
    let offset = i32::from(m.residue.d[2] as u16 as i16);
    for i in 0..48 {
        let from = 0x406800u32.wrapping_add_signed(offset) + i;
        let to = 0x406b66u32.wrapping_add_signed(offset) + i;
        m.ram.set_b(to, m.ram.b(from));
    }
    true
}
/// Routine 0xb2454: redraw the extra life and allocate the two glyphs.
fn extra_life(m: &mut Machine, p: &Program, t: u32, player: u32) -> bool {
    let controller = m.ram.l(player + 12);
    m.ram
        .set_w(controller + 78, m.ram.w(controller + 78).wrapping_add(1));
    crate::player_start::lives(m, p, controller);
    pickup_sound(m, p, player, 366);
    m.ram.set_w(player + 96, 30);
    m.ram.set_w(player + 92, 0);
    m.ram.set_w(0x40803a, m.ram.w(t + Y));
    m.ram.set_w(0x40803e, m.ram.w(t + X));
    for (frame, offset, name) in [(92, 0, 0xb250e), (93, 8, 0xb2590)] {
        let Some(c) = allocate(m, p, m.ram.l(t + 12), 0x8cac8, name) else {
            return false;
        };
        for (f, v) in [
            (46, frame),
            (32, m.ram.w(0x40803a)),
            (36, m.ram.w(0x40803e)),
            (40, offset),
            (42, 4),
            (52, 1),
            (74, 60),
            (76, 4),
            (120, 65535),
            (124, 1),
        ] {
            m.ram.set_w(c + f, v);
        }
        m.ram.set_b(c + 78, 40);
    }
    true
}

/// Global freeze-effect lifetime, in frames (0xb2e6a).
const FREEZE_TIMER: u32 = 0x406f94;
/// Routine 0xb2e6a: orbit the collected item, blink, then restore ghost art
/// and the palette when the freeze expires. +74 is the bob cursor, +76 angle.
pub fn freeze_effect(m: &mut Machine, p: &Program, t: u32) {
    let previous = m.ram.w(FREEZE_TIMER);
    let remaining = previous.wrapping_sub(1);
    m.ram.set_w(FREEZE_TIMER, remaining);
    // SUBQ's signed BLE includes overflow, hence test the original value.
    if (previous as i16) <= 1 {
        m.ram.set_w(FREEZE_TIMER, 0);
        let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
            p.b(0x1481e + i as u32)
        }));
        ncv2_core::sound::stop(&mut m.ram, &channels, 334);
        let config = m.ram.l(0x406b62);
        let group = read(m, p, config + 6) as i8 as i16 as u16;
        word(m, 2, group);
        m.ram.set_b(
            0x406b00u32.wrapping_add_signed(i32::from(group as i16)),
            128,
        );
        m.ram
            .set_b(0x406b10u32.wrapping_add_signed(i32::from(group as i16)), 0);
        m.residue.d[2] = u32::from(group) * 48;
        let offset = i32::from(m.residue.d[2] as u16 as i16);
        for i in 0..48 {
            let value = p.b(0x8d1c + i);
            for base in [0x406b66u32, 0x406800] {
                m.ram.set_b(base.wrapping_add_signed(offset) + i, value);
            }
        }
        let mut ghost = m.ram.l(0x406e88);
        while ghost != 0 {
            if m.ram.b(ghost + 54) != 2 {
                let kind = u32::from(m.ram.w(ghost + 20)) * 2;
                for (field, table) in [(46, 0xb3018), (44, 0xb301a), (40, 0xb301c), (42, 0xb301e)] {
                    m.ram.set_w(ghost + field, p.w(table + kind));
                }
                let index = p.w(0xb300e + ((kind >> 2) & 14));
                m.ram
                    .set_b(ghost + 51, read(m, p, config + u32::from(index)));
            } else if m.ram.w(ghost + 44) == 0 {
                m.ram.set_w(ghost + 40, 4);
                m.ram.set_w(ghost + 42, 8);
            }
            ghost = m.ram.l(ghost + 116);
        }
        tasks::kill(&mut m.ram, t).unwrap();
        return;
    }
    let cursor = m.ram.w(t + 74).wrapping_add(1) & 31;
    m.ram.set_w(t + 74, cursor);
    m.ram
        .set_w(t + 42, u16::from(p.b(0xb2e4a + u32::from(cursor))));
    let angle = m.ram.w(t + 76).wrapping_add(1092);
    m.ram.set_w(t + 76, angle);
    let (sin, cos) = ncv2_core::system::angles::direction(p.bytes(0, 0x100000), angle);
    m.residue.d[1] = ((i32::from(sin as i16) * 16) as u32).rotate_left(16);
    m.residue.d[2] = ((i32::from(cos as i16) * 8) as u32).rotate_left(16);
    word(m, 1, (m.residue.d[1] as u16).wrapping_add(16));
    let dx = m.residue.d[2] as u16;
    m.ram.set_w(t + 40, m.residue.d[1] as u16);
    m.ram
        .set_w(t + 42, m.ram.w(t + 42).wrapping_add(dx).wrapping_sub(4));
    let parent = m.ram.l(t + 12);
    m.ram.set_w(t + 48, m.ram.w(parent + 48));
    let depth = m.ram.b(t + 48);
    m.ram.set_b(
        t + 48,
        if (dx as i16) > 0 {
            depth.wrapping_add(2)
        } else {
            depth.wrapping_sub(2)
        },
    );
    for field in [Y, X] {
        m.ram.set_w(t + field, m.ram.w(parent + field));
    }
    m.ram
        .set_w(t + 42, m.ram.w(t + 42).wrapping_add(m.ram.w(parent + 42)));
    if remaining <= 90 {
        if remaining == 90 {
            m.residue.d[1] = 0;
            ncv2_core::sound::set_parameter(&mut m.ram, 68, 0);
        }
        m.ram.set_w(t + 52, !m.ram.w(t + 52));
        if remaining & 15 == 0 {
            let address =
                0x406b00u32.wrapping_add_signed(i32::from(m.ram.w(t + 50).wrapping_sub(1) as i16));
            m.ram.set_b(address, m.ram.b(address) ^ 64);
        }
    }
}
