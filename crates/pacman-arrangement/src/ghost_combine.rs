//! Ghost combination animation (inferred), routines 0x8cd1a..0x8d22e.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};
/// Task fields used by the combination's position, speed and animation.
const Y: u32 = 32;
const X: u32 = 36;
const SPEED: u32 = 58;
const FLAGS: u32 = 78;
/// Shared round mode; 8 freezes and 12 removes ghosts.
const MODE: u32 = 0x406ee2;
/// Task field +26; partner offset (inferred).
const PARTNER_OFFSET: u32 = 26;
/// Task field +28; handler (inferred).
const HANDLER: u32 = 28;
/// Task field +44; attributes (inferred).
const ATTRIBUTES: u32 = 44;
/// Task field +46; sprite (inferred).
const SPRITE: u32 = 46;
/// Task field +48; priority (inferred).
const PRIORITY: u32 = 48;
/// Task field +50; colour (inferred).
const COLOUR: u32 = 50;
/// Task field +66; target y (inferred).
const TARGET_Y: u32 = 66;
/// Task field +68; target x (inferred).
const TARGET_X: u32 = 68;
/// Task field +100; saved colour (inferred).
const SAVED_COLOUR: u32 = 100;
/// Task field +51; colour byte (inferred).
const COLOUR_BYTE: u32 = 51;
/// Task field +54; state (inferred).
const STATE: u32 = 54;
/// Task field +95; requested state (inferred).
const REQUESTED_STATE: u32 = 95;
/// Task field +101; saved colour byte (inferred).
const SAVED_COLOUR_BYTE: u32 = 101;
/// Shared RAM at 0x406800; meaning unassigned.
const UNKNOWN_406800: u32 = 0x406800;
/// Shared RAM at 0x406803; meaning unassigned.
const UNKNOWN_406803: u32 = 0x406803;
/// Shared RAM at 0x406b62; meaning unassigned.
const UNKNOWN_406B62: u32 = 0x406b62;
/// Shared RAM at 0x406e67; meaning unassigned.
const UNKNOWN_406E67: u32 = 0x406e67;
/// Shared RAM at 0x406ea0; meaning unassigned.
const UNKNOWN_406EA0: u32 = 0x406ea0;
/// Shared RAM at 0x406ec8; meaning unassigned.
const UNKNOWN_406EC8: u32 = 0x406ec8;
/// Shared RAM at 0x406ecc; meaning unassigned.
const UNKNOWN_406ECC: u32 = 0x406ecc;
/// Shared RAM at 0x406ed0; meaning unassigned.
const UNKNOWN_406ED0: u32 = 0x406ed0;
/// Shared RAM at 0x406ed4; meaning unassigned.
const UNKNOWN_406ED4: u32 = 0x406ed4;
/// Task field +12; parent (inferred).
const PARENT: u32 = 12;
/// Task field +20; ghost kind (inferred).
const GHOST_KIND: u32 = 20;
/// Task field +42; x offset (inferred).
const X_OFFSET: u32 = 42;
/// Task field +47; code (inferred).
const CODE: u32 = 47;
/// Task field +55; hits (inferred).
const HITS: u32 = 55;
/// Task field +64; direction (inferred).
const DIRECTION: u32 = 64;
/// Task field +74; clock (inferred).
const CLOCK: u32 = 74;
/// Task field +79; spawned (inferred).
const SPAWNED: u32 = 79;
/// Task field +104; saved x (inferred).
const SAVED_X: u32 = 104;
/// Task field +106; distance x (inferred).
const DISTANCE_X: u32 = 106;
/// Task field +108; cache (inferred).
const CACHE: u32 = 108;
/// Task field +110; target frame (inferred).
const TARGET_FRAME: u32 = 110;
/// Task field +112; continuation (inferred).
const CONTINUATION: u32 = 112;
/// Task field +120; stream (inferred).
const STREAM: u32 = 120;
/// Shared RAM at 0x406b00; meaning unassigned.
const UNKNOWN_406B00: u32 = 0x406b00;
/// Shared RAM at 0x406f56; meaning unassigned.
const UNKNOWN_406F56: u32 = 0x406f56;
/// Shared RAM at 0x406f62; meaning unassigned.
const UNKNOWN_406F62: u32 = 0x406f62;
/// Shared RAM at 0x406ff4; meaning unassigned.
const UNKNOWN_406FF4: u32 = 0x406ff4;
/// Shared RAM at 0x406ff8; meaning unassigned.
const UNKNOWN_406FF8: u32 = 0x406ff8;
pub const HANDLERS: &[Native] = &[
    Native::new(0x8cd1a, approach),
    Native::new(0x8cdf2, rise),
    Native::new(0x8ce58, merge),
    Native::new(0x8cf5e, rotate),
    Native::new(0x8cfbe, animate),
    Native {
        inherited: ncv2_core::system::Residue {
            d: [0, 0x80000000, 0, 0, 0, 0, 0, 0],
            ..ncv2_core::system::Residue::NONE
        },
        ..Native::new(0x8d104, restore)
    },
];
/// Routine 0x8cd1a: approach the combination target and rotate the sprite.
pub fn approach(m: &mut Machine, p: &Program, t: u32) {
    if paused(m, p, t) {
        return;
    }
    let delta = m.ram.w(t + Y).wrapping_sub(m.ram.w(t + TARGET_Y)) as i16;
    if delta < 0 {
        m.ram.set_w(t + Y, m.ram.w(t + Y).wrapping_add(1));
    } else if delta > 0 {
        m.ram.set_w(t + Y, m.ram.w(t + Y).wrapping_sub(1));
    }
    let speed = m.ram.w(t + SPEED);
    if speed != 0 {
        m.ram.set_l(
            t + X,
            m.ram
                .l(t + X)
                .wrapping_add((speed as i16 as i32 as u32) << 8),
        );
        let next = speed.wrapping_sub(87);
        m.ram
            .set_w(t + SPEED, if (next as i16) < 0 { 64 } else { next });
        if m.ram.w(t + X).wrapping_sub(m.ram.w(t + TARGET_X)) as i16 >= 24 {
            m.ram.set_b(t + FLAGS, m.ram.b(t + FLAGS) | 1);
            m.ram.set_w(t + SPEED, 0);
        }
    }
    if m.ram.b(UNKNOWN_406E67) & 1 != 0 {
        let sprite = m.ram.w(t + SPRITE);
        let high = sprite & 240;
        set_word(&mut m.residue.d[1], sprite);
        if high != 128 {
            let next = (sprite ^ high).wrapping_sub(1);
            if (next as i16) < 0 {
                m.residue.d[1] = 11;
            } else {
                set_word(&mut m.residue.d[1], next);
            }
            m.ram.set_w(t + SPRITE, high | m.residue.d[1] as u16);
            if m.residue.d[1] as u16 == 4 {
                m.ram.set_b(t + FLAGS, m.ram.b(t + FLAGS) | 2);
                m.ram.set_w(t + SPRITE, 131);
            }
        }
    }
    if m.ram.b(t + FLAGS) != 3 {
        return;
    }
    for (f, v) in [(44, 2), (40, 16), (42, 18), (46, 232), (58, 0)] {
        m.ram.set_w(t + f, v);
    }
    m.ram.set_l(t + HANDLER, 0x8cdf2);
    let parent = t.wrapping_sub(m.ram.w(t + PARTNER_OFFSET) as i16 as i32 as u32);
    m.ram.set_w(t + PRIORITY, m.ram.w(parent + PRIORITY));
    rise(m, p, t);
}
/// Routine 0x89850: shared round-exit path.
fn paused(m: &mut Machine, p: &Program, t: u32) -> bool {
    match m.ram.w(MODE) {
        8 => true,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            true
        }
        _ => false,
    }
}
fn set_word(dst: &mut u32, value: u16) {
    *dst = (*dst & 0xffff0000) | u32::from(value);
}
/// Routine 0x8cdf2: accelerate toward the target.
pub fn rise(m: &mut Machine, p: &Program, t: u32) {
    if paused(m, p, t) {
        return;
    }
    m.residue.d[3] = (i32::from(m.ram.w(t + SPEED) as i16) as u32) << 8; // EXT.L/LSL.L at 0x8ce0e/0x8ce74.
    m.ram.set_l(
        t + X,
        m.ram
            .l(t + X)
            .wrapping_sub((m.ram.w(t + SPEED) as i16 as i32 as u32) << 8),
    );
    m.ram.set_w(t + SPEED, m.ram.w(t + SPEED).wrapping_add(10));
    if m.ram.w(t + X).wrapping_sub(m.ram.w(t + TARGET_X)) as i16 > 10 {
        return;
    }
    m.ram.set_l(t + HANDLER, 0x8ce58);
    m.ram.set_w(t + SPRITE, 233);
    crate::ghost_sprite::sound(m, p, 356, 2);
    merge(m, p, t);
}
/// Routine 0x8ce58: transfer the animation to the other ghost and unlink this one.
pub fn merge(m: &mut Machine, p: &Program, t: u32) {
    if paused(m, p, t) {
        return;
    }
    m.residue.d[3] = (i32::from(m.ram.w(t + SPEED) as i16) as u32) << 8; // EXT.L/LSL.L at 0x8ce0e/0x8ce74.
    m.ram.set_l(
        t + X,
        m.ram
            .l(t + X)
            .wrapping_sub((m.ram.w(t + SPEED) as i16 as i32 as u32) << 8),
    );
    m.ram.set_w(t + SPEED, m.ram.w(t + SPEED).wrapping_add(2));
    if m.ram.w(t + X).wrapping_sub(m.ram.w(t + TARGET_X)) as i16 > 5 {
        return;
    }
    let a = t.wrapping_sub(m.ram.w(t + PARTNER_OFFSET) as i16 as i32 as u32);
    for (src, dst) in [(40, 106), (42, 108), (32, 102), (36, 104), (50, 100)] {
        m.ram.set_w(a + dst, m.ram.w(a + src));
    }
    for f in [32, 36, 40, 42, 50] {
        m.ram.set_w(a + f, m.ram.w(t + f));
    }
    for (f, v) in [(78, 1), (79, 0)] {
        m.ram.set_b(a + f, v);
    }
    for (f, v) in [(120, 0x8d230), (28, 0x8cfbe)] {
        m.ram.set_l(a + f, v);
    }
    m.ram.set_w(a + SPRITE, 234);
    m.ram.set_w(a + ATTRIBUTES, 2);
    m.ram.set_l(UNKNOWN_406EA0, 0);
    crate::ghost_sprite::unlink(m, t);
    let colour = crate::ghost_sprite::read_byte(m, p, m.ram.l(UNKNOWN_406B62)) as i8 as i16 as u16;
    m.ram.set_w(UNKNOWN_406ED4, colour);
    m.residue.d[1] = u32::from(colour) * 48;
    let low = (m.residue.d[1] as u16).wrapping_add(27);
    set_word(&mut m.residue.d[1], low);
    m.ram.set_l(
        UNKNOWN_406ED0,
        UNKNOWN_406800.wrapping_add_signed(i32::from(low as i16)),
    );
    m.ram.set_l(
        UNKNOWN_406EC8,
        UNKNOWN_406803.wrapping_add_signed(i32::from(
            (u32::from(m.ram.w(a + SAVED_COLOUR)) * 48) as u16 as i16,
        )),
    );
    m.ram.set_l(
        UNKNOWN_406ECC,
        UNKNOWN_406803.wrapping_add_signed(i32::from(
            (u32::from(m.ram.w(t + COLOUR)) * 48) as u16 as i16,
        )),
    );
    tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    tasks::kill(&mut m.ram, t).unwrap();
}

/// Routine 0x8cf5e: rotate a combined ghost, applying its requested state.
pub fn rotate(m: &mut Machine, p: &Program, t: u32) {
    if paused(m, p, t) {
        return;
    }
    let sprite = m.ram.w(t + SPRITE);
    let mut high = sprite & 240;
    let mut low = sprite ^ high;
    if m.ram.b(t + REQUESTED_STATE) == 1 {
        m.ram.set_b(t + REQUESTED_STATE, m.ram.b(t + STATE));
        m.ram.set_b(t + STATE, 1);
        high = 144;
        let colour = crate::ghost_sprite::read_byte(m, p, m.ram.l(UNKNOWN_406B62) + 6);
        m.ram.set_b(t + COLOUR_BYTE, colour);
        m.ram.set_b(t + SAVED_COLOUR_BYTE, colour);
    }
    low = low.wrapping_add(1);
    if low as i16 > 11 {
        low = 0;
    }
    set_word(&mut m.residue.d[1], high);
    m.ram.set_w(t + SPRITE, low | high);
}

/// Routine 0x8cfbe: play the combined ghost's byte stream.
pub fn animate(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_w(UNKNOWN_406FF8, 1);
    let index = m.ram.w(t + COLOUR) as i16;
    m.ram
        .set_b(UNKNOWN_406B00.wrapping_add_signed(i32::from(index)), 255);
    let delay = m.ram.b(t + FLAGS);
    let next = delay.wrapping_sub(1);
    m.ram.set_b(t + FLAGS, next);
    // BLE uses signed overflow from SUBQ.B.
    if delay as i8 > 1 {
        return;
    }
    if (m.ram.w(t + X_OFFSET) as i16) < 20 {
        m.ram
            .set_w(t + X_OFFSET, m.ram.w(t + X_OFFSET).wrapping_add(1));
    }
    let mut stream = m.ram.l(t + STREAM);
    let code = crate::ghost_sprite::read_byte(m, p, stream);
    stream += 1;
    if code == 255 {
        if m.ram.b(t + REQUESTED_STATE) == 1 {
            m.ram.set_b(t + REQUESTED_STATE, m.ram.b(t + STATE));
            m.ram.set_b(t + STATE, 1);
            set_word(&mut m.residue.d[1], 144);
            let colour = crate::ghost_sprite::read_byte(m, p, m.ram.l(UNKNOWN_406B62) + 6);
            m.ram.set_b(t + SAVED_COLOUR_BYTE, colour);
        }
        let sprite = if m.ram.b(t + STATE) == 1 {
            196
        } else {
            p.l(0x8d078u32.wrapping_add_signed(i32::from(m.ram.w(t + GHOST_KIND) as i16))) as u16
        };
        m.ram.set_w(t + SPRITE, sprite);
        m.ram.set_l(t + HANDLER, 0x8d104);
        m.ram.set_w(t + CLOCK, 255);
        m.ram.set_w(t + COLOUR, m.ram.w(t + SAVED_COLOUR));
        m.ram
            .set_w(t + TARGET_FRAME, m.ram.w(t + TARGET_FRAME) & 15);
        m.ram.set_b(t + FLAGS, 0);
        restore(m, p, t);
        return;
    }
    m.ram.set_b(t + CODE, code);
    let flag = crate::ghost_sprite::read_byte(m, p, stream);
    stream += 1;
    if flag as i8 >= 0 {
        m.ram.set_w(t + COLOUR, m.ram.w(UNKNOWN_406ED4));
        if m.ram.b(t + SPAWNED) == 0 {
            let parent = m.ram.l(t + PARENT);
            let Some(c) = crate::task::spawn(m, p, parent, 2, 0x94f70, 0x8d072) else {
                return;
            };
            m.ram.set_l(UNKNOWN_406FF4, c);
            for (f, a) in [
                (124, UNKNOWN_406EC8),
                (120, UNKNOWN_406ECC),
                (48, UNKNOWN_406ED0),
            ] {
                m.ram.set_l(c + f, m.ram.l(a));
            }
            for (f, v) in [(74, 6), (76, 0), (42, 7), (44, 128)] {
                m.ram.set_w(c + f, v);
            }
        }
        m.ram
            .set_b(t + SPAWNED, m.ram.b(t + SPAWNED).wrapping_add(1));
    }
    m.ram
        .set_b(t + FLAGS, crate::ghost_sprite::read_byte(m, p, stream));
    m.ram.set_l(t + STREAM, stream + 1);
}
/// Routine 0x8d104: fade the palette and restore the original ghost state.
pub fn restore(m: &mut Machine, _p: &Program, t: u32) {
    let clock = m.ram.w(t + CLOCK);
    set_word(&mut m.residue.d[1], clock);
    if clock & 15 == 15 || clock & 15 == 7 {
        if clock & 15 == 7 {
            set_word(&mut m.residue.d[1], 128);
        }
        let dest = m.ram.l(UNKNOWN_406EC8) - 3;
        crate::palette::transform(
            &mut m.ram,
            m.residue.d[1] as u8,
            8,
            dest + 870,
            dest,
            m.residue.d[1] & 0x80000000 != 0,
        );
        let index = m.ram.w(t + COLOUR) as i16;
        m.ram
            .set_b(UNKNOWN_406B00.wrapping_add_signed(i32::from(index)), 255);
    }
    if clock == 231 {
        if m.ram.b(t + STATE) != 1 {
            m.ram
                .set_w(t + SPRITE, m.ram.w(t + SPRITE).wrapping_sub(18));
        }
    } else if (clock as i16) < 231 && m.ram.b(t + FLAGS) == 0 {
        let sprite = m.ram.w(t + SPRITE);
        let high = sprite & 240;
        let low = sprite ^ high;
        set_word(&mut m.residue.d[1], low);
        if low != m.ram.w(t + TARGET_FRAME) {
            if m.ram.b(t + DIRECTION) == 3 {
                let next = (low as u8).wrapping_add(1);
                if next as i8 > 11 {
                    m.residue.d[1] = 0;
                } else {
                    m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(next);
                }
            } else {
                let next = (low as u8).wrapping_sub(1);
                if (next as i8) < 0 {
                    m.residue.d[1] = 11;
                } else {
                    m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(next);
                }
            }
            m.ram.set_w(t + SPRITE, high | m.residue.d[1] as u16);
        }
    }
    let delay = m.ram.b(t + FLAGS).wrapping_sub(1);
    m.ram
        .set_b(t + FLAGS, if delay as i8 >= 0 { delay } else { 1 });
    let next = clock.wrapping_sub(4);
    m.ram.set_w(t + CLOCK, next);
    if (next as i16) >= 128 {
        return;
    }
    m.ram.set_l(t + HANDLER, 0x8d1bc);
    m.ram.set_w(UNKNOWN_406FF8, 0);
    for (dst, src) in [(32, 102), (36, 104)] {
        m.ram.set_w(t + dst, m.ram.w(t + src));
    }
    m.ram.set_l(t + HANDLER, m.ram.l(t + CONTINUATION));
    m.ram.set_b(t + HITS, 0);
    m.ram.set_w(t + SAVED_X, 0);
    m.ram.set_w(t + DISTANCE_X, 32767);
    m.ram.set_l(t + CACHE, 0);
    m.ram.set_l(t + CONTINUATION, 0);
    for f in [100, 102, 101] {
        m.ram.set_b(t + f, 0);
    }
    if m.ram.w(t + SPEED) >= 496 {
        let index = m.ram.w(t + GHOST_KIND).wrapping_sub(32) as i16;
        m.ram.set_w(
            t + SPEED,
            m.ram
                .w(UNKNOWN_406F56.wrapping_add_signed(i32::from(index))),
        );
    }
    m.ram.set_w(
        t + SPEED,
        m.ram
            .w(t + SPEED)
            .wrapping_add(m.ram.w(UNKNOWN_406F62))
            .min(496),
    );
}
