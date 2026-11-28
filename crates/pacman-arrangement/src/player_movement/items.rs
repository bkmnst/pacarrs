//! Item map access, score and power-pellet effects reached by 0x90b4e.
use super::*;
/// Routine 0x921fe: choose the item tile, erase it and apply its type.
pub(super) fn collect(m: &mut Machine, p: &Program, t: u32) -> bool {
    let r = &mut m.ram;
    r.set_b(UNKNOWN_408049, 0);
    let mut y = r.w(t + Y);
    let mut x = r.w(t + X);
    // 0x9220c loads DY.w before dispatching the item-map calculation.
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(r.w(t + DY));
    let dy = r.w(t + DY) as i16;
    let dx = r.w(t + DX) as i16;
    let mut ey = if dy > 0 {
        5
    } else if dy < 0 {
        2
    } else {
        0
    };
    let mut ex = if dx > 0 {
        9
    } else if dx < 0 {
        3
    } else {
        0
    };
    let handler = r.l(t + HANDLER);
    let tile = if handler == 597228 || handler == 598028 {
        let target_x = if r.w(t + TARGET_X) != 0 {
            r.w(t + TARGET_X)
        } else {
            x
        };
        let target_y = if r.w(t + TARGET_Y) != 0 {
            r.w(t + TARGET_Y)
        } else {
            y
        };
        let mut tile = ((target_x.wrapping_neg() & !7) << 2).wrapping_add(target_y >> 3);
        if handler == 597228 {
            let d = r.b(t + DIRECTION);
            // 0x9227e/0x92284 replace and shift only D3.b.
            m.residue.d[3] = (m.residue.d[3] & 0xffffff00) | u32::from(d >> 4);
            let left = dy <= 0 && (d >> 4 == 1 || d & 15 == 1 || dy < 0);
            tile = tile.wrapping_sub(if left { 30 } else { 33 });
            if r.b(address(ITEMS, tile)) == 0 {
                tile = tile.wrapping_add(if left { 65535 } else { 1 });
            }
        } else {
            m.residue.d[1] &= 0x7fffffff;
            tile = tile.wrapping_sub(64);
            if r.b(address(MAP, tile)) & 248 == 16 {
                tile = tile.wrapping_sub(32);
            }
        }
        tile
    } else {
        if handler == 596880 {
            ex = 3;
            x = x
                .wrapping_sub(1)
                .wrapping_add(r.w(t + X_OFFSET).wrapping_sub(8));
        } else {
            let dir = r.b(t + DIRECTION);
            let req = r.b(t + REQUEST);
            if dir != req {
                match (dir, req) {
                    (48 | 16, 0) => {
                        x &= !7;
                        ex = 0;
                    }
                    (50 | 18, 2) => {
                        x = (x & !7).wrapping_add(8);
                        ex = 0;
                    }
                    (48 | 50, _) => {
                        y &= 248;
                        ey = 0;
                        m.residue.d[7] = 0;
                    }
                    (16 | 18, _) => {
                        y = (y & 248).wrapping_add(8);
                        ey = 0;
                        m.residue.d[7] = 0;
                    }
                    _ => (),
                }
            }
        }
        let tile = ((x
            .wrapping_neg()
            .wrapping_add(if ex >= 2 { ex >> 1 } else { ex })
            & !7)
            << 2)
            .wrapping_add((y.wrapping_add(ey) >> 3) & 31);
        let other = r.l(OTHER_PLAYERS + u32::from(r.b(t + PLAYER)) * 4);
        m.residue.d[3] = other; // 0x923c8..0x923da.
        if other != 0 {
            r.set_w(other + OTHER_TILE, tile);
        }
        tile
    };
    m.residue.d[4] = (m.residue.d[4] & 0xffff0000) | u32::from(y);
    m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(x);
    r.set_w(t + ITEM_TILE, tile);
    let item = r.b(address(ITEMS, tile));
    if item != 0 {
        r.set_b(address(ITEMS, tile), 0);
        let record = address(ITEM_RECORDS, u16::from(item - 1) * 6);
        let kind = r.w(record);
        r.set_w(record, 0x8000);
        let pos = r.l(record + 2) & 0x1f003f00;
        // 0x92438..0x9244a form the expected tile-map address in D3.l.
        m.residue.d[3] = (u32::from(!tile & 31) << 24) | u32::from((tile & !31).wrapping_shl(3));
        vdp::set(m, 0, (pos >> 24) as u8);
        m.vdp.write(vdp::PORT_SELECT, (pos >> 8) as u8);
        vdp::set(m, 1, (pos >> 8) as u8);
        m.vdp.write(vdp::PORT_NAME, 255);
        let r = &mut m.ram;
        r.set_w(ITEM_COUNT, r.w(ITEM_COUNT).wrapping_sub(1));
        let parent = r.l(t + PARENT);

        r.set_w(parent + 84, r.w(parent + 84).wrapping_add(1));
        match p.l(0x92476 + u32::from((kind & 224) >> 3)) {
            0x92492 => {
                munch_sound(m, p, t, 294, 318);
                slow(m, t, 29, 5, false);
                score(m, p, t, 16);
                if m.ram.w(UNKNOWN_406FC8) == 0x9999 {
                    let r = &mut m.ram;
                    if r.w(ITEM_COUNT) == 1 {
                        r.set_w(t + PULSE, 240);
                        let other = r.l(if r.b(t + PLAYER) == 0 {
                            UNKNOWN_406E74
                        } else {
                            UNKNOWN_406E70
                        });
                        if other != 0 {
                            r.set_w(other + PULSE, 240);
                        }
                    }
                    let Some(c) = task::spawn(m, p, t, 3, 759936, 0x9261a) else {
                        return false;
                    };
                    let r = &mut m.ram;
                    r.set_l(c + 120, r.l(UNKNOWN_406EA0));
                    for f in [Y, X] {
                        r.set_w(c + f, r.w(t + f));
                    }
                    for (f, v) in [
                        (CODE, 112),
                        (COLOUR, 2),
                        (ATTRIBUTES, 0),
                        (SPEED, 256),
                        (Y_OFFSET, 4),
                        (X_OFFSET, 4),
                        (VISIBLE, 4),
                    ] {
                        r.set_w(c + f, v);
                    }
                }
            }
            0x92632 => {
                munch_sound(m, p, t, 359, 318);
                slow(m, t, 25, 5, false);
                score(m, p, t, 32);
            }
            0x92712 => {
                let r = &mut m.ram;
                r.set_b(t + MUNCH_LATCH, (r.b(t + MUNCH_LATCH) & 32) ^ 32 | 2);
                let table = r.l(ITEM_FACTORS);
                let subtype = r.b(record + 3);
                r.set_b(t + 26, subtype);
                let factor = if table < UNKNOWN_400000 {
                    p.b(table + u32::from(subtype))
                } else {
                    r.b(table + u32::from(subtype))
                };
                r.set_b(t + 27, factor);
                let alternate = r.b(t + MUNCH_LATCH) & 32 != 0;
                let (code, points) = if factor >= 28 {
                    (if alternate { 318 } else { 294 }, 16)
                } else if factor >= 23 {
                    (if alternate { 362 } else { 359 }, 32)
                } else {
                    (297, 80)
                };
                slow(m, t, u16::from(factor), 5, false);
                player_sound(m, p, t, code);
                score(m, p, t, points);
            }
            0x9280a => {
                player_sound(m, p, t, 297);
                power(m, p, t);
                slow(m, t, 7, 4, true);
                score(m, p, t, 80);
                m.ram.set_w(UNKNOWN_406FE0, 0);
            }
            target => panic!("item dispatch {target:x}"),
        }
    }
    let r = &mut m.ram;
    let old = r.b(t + MUNCH_LATCH);
    let count = (old & 15).saturating_sub(1);
    r.set_b(t + MUNCH_LATCH, (old & 32) | count);
    true
}
/// Routines 0x92492 / 0x92632: alternate the munch sound with a two-tick latch.
fn munch_sound(m: &mut Machine, p: &Program, t: u32, first: u16, second: u16) {
    let r = &mut m.ram;
    let old = r.b(t + MUNCH_LATCH);
    if old & 15 != 0 {
        r.set_b(t + MUNCH_LATCH, (old & 32) | (old & 15));
        return;
    }
    let next = (old & 32) ^ 32 | 2;
    r.set_b(t + MUNCH_LATCH, next);
    player_sound(m, p, t, if next & 32 == 0 { first } else { second });
}
/// Routine 0x924c0 and related call sites: per-player sound in the two-player mode.
fn player_sound(m: &mut Machine, p: &Program, t: u32, mut code: u16) {
    if m.ram.w(PLAYER_MODE) == 257 {
        code = (code & 0xff00)
            | u16::from((code as u8).wrapping_add(if m.ram.b(t + PLAYER) == 0 {
                255
            } else {
                m.ram.b(t + PLAYER)
            }));
    }
    sound(m, p, code, 2);
}
/// Routines 0x9252c / 0x926ca / 0x927ac / 0x929a6: item speed reduction.
fn slow(m: &mut Machine, t: u32, factor: u16, shift: u32, power: bool) {
    let r = &mut m.ram;
    if r.w(t + EFFECT) == 16 {
        return;
    }
    let mut base = r.w(SPEEDS + 2 * u32::from(r.b(t + LEVEL)));
    if if power {
        base != 0
    } else {
        r.w(POWER_TIME) != 0
    } {
        base = base.wrapping_add(5);
    }
    if (base as i16) >= r.w(t + SPEED) as i16 {
        // MULU is long, but these routines intentionally shift only its low word.
        r.set_w(
            t + SPEED,
            base.wrapping_mul(factor)
                .wrapping_shr(shift)
                .wrapping_sub(r.w(ACCELERATION)),
        );
    }
}
/// Routine 0x9283e: energize ghosts and install the frightened palette (inferred).
pub(super) fn power(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    if r.w(UNKNOWN_406F94) != 0 {
        return;
    }
    let mut code = 297u16;
    if r.w(PLAYER_MODE) == 257 {
        code = code.wrapping_add(if r.b(t + PLAYER) == 0 {
            65535
        } else {
            u16::from(r.b(t + PLAYER))
        });
    }
    r.set_w(t + PULSE, (code >> 4).max(1));
    let mut ghost = r.l(GHOSTS);
    let mut count = 0u16;
    let mut sound_code = 349;
    while ghost != 0 {
        if !matches!(r.b(ghost + 54), 1 | 2) {
            count = count.wrapping_add(1);
            r.set_b(ghost + 95, 1);
            if r.b(ghost + 55) != 255 {
                r.set_b(ghost + 100, 1);
                r.set_w(ghost + 104, 0);
                r.set_w(ghost + 106, 32767);
                r.set_l(ghost + 108, 0);
                r.set_w(ghost + 112, 0);
            }
            if r.w(ghost + 20) as i16 >= 32 {
                sound_code = 351;
                count = count.wrapping_add(1);
            }
        }
        ghost = r.l(ghost + 116);
    }
    m.residue.d[5] = u32::from(count); // 0x92856..0x928ca clears and counts D5.
    r.set_w(UNKNOWN_406F44, count);
    if r.w(POWER_TIME) == 0 {
        sound(m, p, sound_code, 0);
        m.ram.set_w(UNKNOWN_406EF6, sound_code);
    }
    let r = &mut m.ram;
    r.set_w(POWER_TIME, r.w(UNKNOWN_406F92));
    let config = r.l(CONFIG);
    let read = |at: u32| {
        if at < UNKNOWN_400000 {
            p.b(at)
        } else {
            r.b(at)
        }
    };
    let group = read(config + 6);
    let dirty = read(config + 7);
    m.residue.d[3] = (m.residue.d[3] & 0xffffff00) | u32::from(dirty); // 0x92910.
    r.set_b(address(PALETTE_TARGET, group as i8 as i16 as u16), 255);
    r.set_b(address(PALETTE_CURRENT, group as i8 as i16 as u16), 128);
    r.set_w(
        PALETTE_DIRTY,
        r.w(PALETTE_DIRTY) | ((1u32 << (dirty % 32)) as u16),
    );
    let offset = r.w(UNKNOWN_406EC2) as i16;
    let a = 0x409003u32.wrapping_add_signed(i32::from(offset));
    let b = 0x406803u32.wrapping_add_signed(i32::from(offset));
    for i in 0..21 {
        r.set_b(a + i, p.b(0x8d4f + i));
        r.set_b(b + i, p.b(0x8d4f + i));
    }
}
/// Routine 0x93cd2: packed BCD score addition, high score and extra life.
fn score(m: &mut Machine, p: &Program, t: u32, points: u32) {
    let parent = m.ram.l(t + PARENT);
    award_score(m, p, parent, points);
}
/// Routine 0x93cd2: controller form shared with ghost collision accounting.
pub(super) fn award_score(m: &mut Machine, p: &Program, parent: u32, points: u32) {
    let r = &mut m.ram;
    if r.w(DEMO) != 0 {
        return;
    }
    r.set_l(UNKNOWN_408082, points);
    let mut carry = 0u16;
    for i in (0..4).rev() {
        let src = r.b(UNKNOWN_408082 + i);
        let dst = r.b(parent + 50 + i);
        let raw = u16::from(src) + u16::from(dst) + carry;
        let corrected = raw
            + if (src & 15) + (dst & 15) + carry as u8 > 9 {
                6
            } else {
                0
            };
        carry = u16::from(corrected > 0x99);
        r.set_b(
            parent + 50 + i,
            corrected.wrapping_add(if carry != 0 { 0x60 } else { 0 }) as u8,
        );
    }
    if r.l(parent + 50) as i32 > 0x09999999 {
        r.set_l(parent + 50, 0x09999999);
    }
    if (r.l(parent + 58) as i32) < r.l(parent + 50) as i32 {
        r.set_l(parent + 58, r.l(parent + 50));
        r.set_w(parent + 62, r.w(UNKNOWN_406EE4));
    }
    if r.w(PHASE) != 20 && (r.l(parent + 64) as i32) <= r.l(parent + 50) as i32 {
        let table = r.l(parent + 68);
        let next = if table < UNKNOWN_400000 {
            p.l(table)
        } else {
            r.l(table)
        };
        r.set_l(parent + 64, next);
        r.set_l(parent + 68, table + 4);
        r.set_w(parent + 78, r.w(parent + 78).wrapping_add(1));
        crate::player_start::lives(m, p, parent);
        player_sound(m, p, parent, 366);
    }
}
