//! Mirrored-player overlay animation (inferred), 0x9662a and 0x96718.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};
/// Script pointer and countdown byte.
const SCRIPT: u32 = 120;
const DELAY: u32 = 78;
pub const HANDLERS: &[Native] = &[
    Native::new(0x95fe6, begin),
    Native::new(0x96036, update),
    Native::new(0x9662a, disappear),
    Native::new(0x96718, overlay),
];
/// Routine 0x9662a: blink and advance disappearance records until the sentinel.
pub fn disappear(m: &mut Machine, p: &Program, t: u32) {
    let blink = m.ram.w(0x406e66) & 1;
    m.ram.set_w(t + 52, blink);
    let old = m.ram.b(t + DELAY);
    m.ram.set_b(t + DELAY, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    let at = m.ram.l(t + SCRIPT);
    let attr = p.b(at);
    if attr == 255 {
        tasks::kill(&mut m.ram, t).unwrap();
        return;
    }
    for (i, offset) in [45, 41, 43, 47, DELAY].into_iter().enumerate() {
        m.ram.set_b(t + offset, p.b(at + i as u32));
    }
    m.ram.set_l(t + SCRIPT, at + 5);
    if m.ram.b(t + DELAY) == 1 {
        m.ram.set_w(t + 52, 1);
    }
}
/// Routine 0x96718: follow the mirrored parent and oscillate the X offset.
pub fn overlay(m: &mut Machine, p: &Program, t: u32) {
    let parent = m.ram.l(t + 12);
    let second = m.ram.b(parent + 54) != 0;
    if m.ram.l(0x406e80 + if second { 4 } else { 0 }) == 0 {
        tasks::kill(&mut m.ram, t).unwrap();
        return;
    }
    for offset in [32, 36, 52] {
        m.ram.set_w(t + offset, m.ram.w(parent + offset));
    }
    m.ram.set_w(t + 50, (m.ram.w(0x406e66) & 2) >> 1);
    let frame = u32::from(m.ram.w(parent + 120) & 15);
    let delta = p.b(0x96776 + frame) as i8 as i16 as u16;
    let base = m.ram.w(parent + 42).wrapping_sub(8);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(base);
    m.ram.set_w(t + 42, delta.wrapping_add(base));
}

/// Routine 0x95fe6: create the following overlay, then enter mirror movement.
pub fn begin(m: &mut Machine, p: &Program, t: u32) {
    let Some(c) = crate::task::spawn(m, p, t, 3, 0x96718, 0x9601a) else {
        return;
    };
    m.ram.set_w(c + 46, 42);
    m.ram.set_w(c + 40, 6);
    m.ram.set_l(t + 28, 0x96036);
    update(m, p, t);
}
/// Routine 0x96036: reflect the parent, collect the opposite tile, then blink.
pub fn update(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(0x406ee2) != 8 {
        let parent = m.ram.l(t + 12);
        for i in 0..64 {
            m.ram.set_b(t + 36 + i, m.ram.b(parent + 36 + i));
        }
        m.residue.d[7] = 65535;
        let y = 248u16.wrapping_sub(m.ram.w(parent + 32));
        m.ram.set_w(t + 32, y);
        m.residue.d[1] = u32::from(y);
        let priority = m.ram.w(t + 48).wrapping_sub(1);
        m.ram
            .set_w(t + 48, if priority as i16 >= 0 { priority } else { 0 });
        if m.ram.w(parent + 92) != 12 {
            end(m, p, t, parent, false);
            return;
        }
        if m.ram.w(t + 36) as i16 >= -8 {
            end(m, p, t, parent, true);
            return;
        }
        if m.ram.w(0x406ee2) != 4 {
            let time = m.ram.w(t + SCRIPT).wrapping_sub(1);
            m.ram.set_w(t + SCRIPT, time);
            if time as i16 <= 0 && m.ram.b(parent + 55) as i8 > 0 {
                end(m, p, t, parent, false);
                return;
            }
        }
        let tile = m.ram.w(t + 116);
        // 0x960ac/0x960ae write and mask D3.W.
        m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(tile & 2016);
        let tile = (tile & 2016) | (!tile & 31);
        m.ram.set_w(t + 86, tile);
        let at = 0x4074d2 + u32::from(tile);
        let item = m.ram.b(at);
        if item != 0 {
            m.ram.set_b(at, 0);
            let entry = 0x407a4c + (u32::from(item) - 1) * 6;
            let attributes = m.ram.w(entry);
            m.ram.set_w(entry, 32768);
            let coordinate = m.ram.l(entry + 2) & 0x1f003f00;
            m.vdp.write(5, 0);
            m.vdp.write(4, (coordinate >> 24) as u8);
            m.vdp.write(5, (coordinate >> 8) as u8);
            m.vdp.write(5, 1);
            m.vdp.write(4, (coordinate >> 8) as u8);
            // 0x9610c..0x9611e build the VDP coordinate in D3.L.
            m.residue.d[3] =
                (u32::from(!tile & 31) << 24) | u32::from((tile & !31).wrapping_shl(3));
            m.vdp.write(0, 255);
            m.ram.set_w(0x407a48, m.ram.w(0x407a48).wrapping_sub(1));
            let controller = m.ram.l(parent + 12);
            m.ram
                .set_w(controller + 84, m.ram.w(controller + 84).wrapping_add(1));
            collect(m, p, t, parent, controller, entry, attributes);
        }
        let code = m.ram.w(t + 46);
        if (code as i16) < 80 {
            m.ram.set_b(
                t + 47,
                p.b(0x965cc_u32.wrapping_add_signed(i32::from(code.wrapping_sub(48) as i16))),
            );
        } else if (172..=174).contains(&code) {
            m.ram.set_w(t + 40, 16u16.wrapping_sub(m.ram.w(t + 40)));
        }
    }
    blink(m, t);
}
/// Routines 0x965f2/0x9668a: unregister the mirror and disappear or free it.
fn end(m: &mut Machine, p: &Program, t: u32, parent: u32, kill: bool) {
    m.ram.set_l(t + SCRIPT, 0x966bc);
    m.ram
        .set_l(0x406e80 + if m.ram.b(t + 54) != 0 { 4 } else { 0 }, 0);
    if m.ram.w(parent + 92) == 12 {
        m.ram.set_w(parent + 92, 0);
    }
    if kill {
        tasks::kill(&mut m.ram, t).unwrap();
    } else {
        m.ram.set_b(t + DELAY, 0);
        m.ram.set_l(t + 28, 0x9662a);
        disappear(m, p, t);
    }
}
/// Routine 0x96594: visibility frequency increases near expiration.
fn blink(m: &mut Machine, t: u32) {
    let time = m.ram.w(t + SCRIPT) as i16;
    let divisor = if time >= 420 {
        2
    } else if time >= 180 {
        3
    } else {
        4
    };
    let visible = if m.ram.w(0x406e66) % divisor == 0 {
        65535
    } else {
        0
    };
    m.ram.set_b(t + 55, 127);
    m.ram.set_w(t + 52, visible);
    m.residue.d[1] = u32::from(visible);
}
/// Routine 0x9614e dispatch: mirror item handling, sharing score and power helpers.
#[allow(clippy::too_many_arguments)]
fn collect(
    m: &mut Machine,
    p: &Program,
    t: u32,
    parent: u32,
    controller: u32,
    entry: u32,
    attributes: u16,
) {
    let kind = (attributes & 224) >> 5;
    let target = p.l(0x9614e + u32::from(kind) * 4);
    let points = match target {
        0x9616a | 0x96216 => {
            let first = if target == 0x9616a { 294 } else { 359 };
            let old = m.ram.b(t + 85);
            if old & 15 != 0 {
                m.ram.set_b(t + 85, (old & 32) | (old & 15));
            } else {
                let next = (old & 32) ^ 32 | 2;
                m.ram.set_b(t + 85, next);
                item_sound(m, p, t, if next & 32 == 0 { first } else { 318 });
            }
            if target == 0x9616a { 16 } else { 32 }
        }
        0x962c0 => {
            let old = m.ram.b(t + 85);
            m.ram.set_b(t + 85, (old & 32) ^ 32 | 2);
            let index = m.ram.b(entry + 3);
            m.ram.set_b(parent + 26, index);
            let table = m.ram.l(0x406eb0);
            let value = if table < 0x100000 {
                p.b(table + u32::from(index))
            } else {
                m.ram.b(table + u32::from(index))
            };
            m.ram.set_b(parent + 27, value);
            let (code, points) = if value >= 28 {
                (
                    if m.ram.b(parent + 85) & 32 == 0 {
                        294
                    } else {
                        318
                    },
                    16,
                )
            } else if value >= 23 {
                (if m.ram.b(t + 85) & 32 == 0 { 359 } else { 362 }, 32)
            } else {
                (297, 80)
            };
            item_sound(m, p, t, code);
            points
        }
        0x963a0 => {
            crate::player_movement::award_score(m, p, controller, 80);
            item_sound(m, p, t, 297);
            let residue = m.residue;
            crate::player_movement::mirror_power(m, p, parent);
            m.residue = residue;
            if m.ram.w(0x406f94) == 0 {
                m.ram.set_w(0x406fe0, 0);
            }
            return;
        }
        other => panic!("mirror item target {other:x}"),
    };
    crate::player_movement::award_score(m, p, controller, points);
}
/// Routines 0x96198 and related call sites: player-specific munch sound.
fn item_sound(m: &mut Machine, p: &Program, t: u32, mut code: u16) {
    if m.ram.w(0x406eec) == 257 {
        let player = m.ram.b(t + 54);
        code = (code & 0xff00)
            | u16::from((code as u8).wrapping_add(if player == 0 { 255 } else { player }));
    }
    crate::ghost_sprite::sound(m, p, code, 2);
}
