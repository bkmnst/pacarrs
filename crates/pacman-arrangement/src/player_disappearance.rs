//! Player disappearance animation (inferred), routines 0x93a8c..0x93c92.
//! Task +120 is the animation cursor; +122 is its frame delay.
use crate::{Native, player_effects, program::Program};
use ncv2_core::system::sprites::fields::{ATTRIBUTES, CODE, VISIBLE, X, X_OFFSET, Y, Y_OFFSET};
use ncv2_core::system::tasks::fields::{HANDLER, PARENT};
use ncv2_core::system::{Machine, Residue, global};
/// Item tile map.
const ITEMS: u32 = 0x4074d2;
/// Active-player flags.
const PLAYING: u32 = 0x406eec;
/// Round number.
const ROUND: u32 = 0x406ee4;
/// Frame delay (task word).
const DELAY: u32 = 122;
/// Routine 0x936a4: trigger effects in three neighbouring item tiles.
pub fn nearby(m: &mut Machine, p: &Program, t: u32) {
    let offset = ((m.ram.w(t + X).wrapping_neg().wrapping_add(4) & !7) << 2)
        .wrapping_add(m.ram.w(t + Y) >> 3)
        .wrapping_add(32);
    for delta in [0u16, 1, 65535] {
        let offset = offset.wrapping_add(delta);
        let item = m.ram.b(ITEMS.wrapping_add_signed(i32::from(offset as i16)));
        if item != 0 && !player_effects::tile_effect(m, p, t, u16::from(item), offset, ITEMS) {
            return;
        }
    }
}
/// Routine 0x93a8c: wait, then begin the disappearance sequence.
pub fn begin(m: &mut Machine, p: &Program, t: u32) {
    let previous = m.ram.w(t + DELAY);
    let delay = previous.wrapping_sub(1);
    m.ram.set_w(t + DELAY, delay);
    if previous as i16 > 1 {
        nearby(m, p, t);
        return;
    }
    m.ram.set_l(t + HANDLER, 0x93b18);
    m.ram.set_w(t + DELAY, 1);
    let mut code = 353u16;
    if m.ram.w(PLAYING) == 257 {
        let player = m.ram.b(t + 54);
        let byte = player | if player == 0 { 255 } else { 0 };
        m.residue.d[1] = (m.residue.d[1] & !255) | u32::from(byte);
        code = (code & !255) | u16::from((code as u8).wrapping_add(byte));
    }
    crate::ghost_sprite::sound(m, p, code, 1);
    if m.ram.w(global(182)) != 0 {
        return;
    }
    m.residue.d[1] = 1;
    let round = m.ram.w(ROUND) as i16;
    if round < 1 {
        return;
    }
    let index = (((round - 1) / 5) * 2 + i16::from((round - 1) % 5 >= 2)).min(8) as u16;
    m.residue.d[3] = 1; // MOVEQ at 0x93b0e before the register-preserving recorder.
    record(m, p, index);
}
/// Routine 0x14d58, specialized to the caller's D0=0,D1=1,D3=1.
fn record(m: &mut Machine, p: &Program, index: u16) {
    let at = m.ram.l(global(1224));
    m.ram.set_w(at, 6);
    m.ram
        .set_w(at + 2, (u16::from(p.b(0x14dde)) * 2 + 1) * 10 + index);
    m.ram.set_w(at + 4, 1);
    m.ram.set_w(at + 6, 0);
    m.ram.set_l(global(1224), at + 6);
}
pub const HANDLERS: &[Native] = &[
    native(0x93b18, animate),
    native(0x93bb4, second),
    native(0x93c92, retire),
    native(0x93cbe, discard),
    Native {
        inherited: Residue {
            d: [0, u32::MAX, 0, 0, 0, 0, 0, 0],
            ..Residue::NONE
        },
        ..Native::new(0x93a8c, begin)
    },
];

/// Animation cursor / final countdown (task word).
const CURSOR: u32 = 120;
/// Saved X offset before the second animation.
const SAVED_OFFSET: u32 = 126;
/// Routine 0x93b18: advance the first animation and enter the second.
pub fn animate(m: &mut Machine, p: &Program, t: u32) {
    let previous = m.ram.w(t + DELAY);
    m.ram.set_w(t + DELAY, previous.wrapping_sub(1));
    if previous as i16 > 1 {
        return;
    }
    m.ram.set_w(t + DELAY, 3);
    let code = p.b(0x93b5au32.wrapping_add_signed(i32::from(m.ram.w(t + CURSOR) as i16)));
    m.residue.d[1] = (m.residue.d[1] & !255) | u32::from(code);
    if code != 255 {
        m.ram.set_b(t + CODE, code);
        m.ram.set_w(t + CURSOR, m.ram.w(t + CURSOR).wrapping_add(1));
        nearby(m, p, t);
        return;
    }
    m.ram.set_l(t + HANDLER, 0x93bb4);
    m.ram.set_w(t + CURSOR, 0);
    m.ram.set_w(t + SAVED_OFFSET, m.ram.w(t + X_OFFSET));
    ncv2_core::system::tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    second(m, p, t);
}
/// Routine 0x93bb4: advance geometry/code frames, then restore ghost speeds.
pub fn second(m: &mut Machine, p: &Program, t: u32) {
    let code = p.b(0x93b74u32.wrapping_add_signed(i32::from(m.ram.w(t + CURSOR) as i16)));
    m.residue.d[1] = (m.residue.d[1] & !255) | u32::from(code);
    if code != 128 {
        let r = &mut m.ram;
        if code == 255 {
            r.set_w(t + VISIBLE, 0);
        } else {
            r.set_w(t + VISIBLE, 1);
            let wide = code & 128 != 0 && code != 158;
            if wide {
                m.residue.d[3] = (m.residue.d[3] & 0xffff0000)
                    | u32::from(r.w(t + SAVED_OFFSET).wrapping_add(8)); // 0x93be6/0x93bea.
            }
            r.set_w(t + ATTRIBUTES, if wide { 2 } else { 1 });
            r.set_w(
                t + X_OFFSET,
                r.w(t + SAVED_OFFSET).wrapping_add(if wide { 8 } else { 0 }),
            );
            r.set_w(t + Y_OFFSET, if wide { 16 } else { 8 });
        }
        r.set_w(t + CURSOR, r.w(t + CURSOR).wrapping_add(1));
        r.set_b(t + CODE, code);
        return;
    }
    m.ram.set_w(t + CURSOR, 30);
    let time = m.ram.w(0x406fdc).wrapping_add(600);
    m.ram.set_w(0x406fdc, (time as i16).max(1200) as u16);
    let mut ghost = m.ram.l(0x406e88);
    while ghost != 0 {
        let r = &mut m.ram;
        let kind = r.w(ghost + 20);
        if kind != 0 {
            if r.b(ghost + 95) == 3 {
                r.set_b(ghost + 95, 0);
            }
            if r.b(ghost + 54) == 3 {
                r.set_b(ghost + 54, 0);
                r.set_w(ghost + 58, r.w(0x406f56 + u32::from(kind >> 1)));
            }
        } else if r.b(ghost + 95) == 3 {
            r.set_w(ghost + 58, r.w(0x406f60));
        }
        ghost = r.l(ghost + 116);
    }
    m.ram.set_l(t + HANDLER, 0x93c92);
    retire(m, p, t);
}
/// Routine 0x93c92: retire the object and select the parent's next state.
pub fn retire(m: &mut Machine, p: &Program, t: u32) {
    let previous = m.ram.w(t + CURSOR);
    m.ram.set_w(t + CURSOR, previous.wrapping_sub(1));
    if previous as i16 > 1 {
        return;
    }
    let parent = m.ram.l(t + PARENT);
    let lives = m.ram.w(parent + 78);
    m.ram.set_w(parent + 78, lives.wrapping_sub(1));
    m.ram.set_l(
        parent + HANDLER,
        if lives as i16 > 1 { 590894 } else { 605658 },
    );
    m.ram.set_l(parent + 72, 0);
    ncv2_core::system::tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    ncv2_core::system::tasks::kill(&mut m.ram, t).unwrap();
}

const fn native(address: u32, run: crate::Handler) -> Native {
    Native {
        inherited: Residue {
            d: [0, u32::MAX, 0, 0, 0, 0, 0, 0],
            ..Residue::NONE
        },
        ..Native::new(address, run)
    }
}

/// Routine 0x93cbe: discard a player object and clear its owner's object link.
pub fn discard(m: &mut Machine, p: &Program, t: u32) {
    let parent = m.ram.l(t + PARENT);
    m.ram.set_l(parent + 72, 0);
    ncv2_core::system::tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    ncv2_core::system::tasks::kill(&mut m.ram, t).unwrap();
}
