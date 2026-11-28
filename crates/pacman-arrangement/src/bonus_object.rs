//! Bonus collision, expiry and score glyphs (inferred), 0xa673a/0xa68aa.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};

pub const HANDLERS: &[Native] = &[Native::new(0xa673a, tick)];
/// Sprite integer coordinates, lifetime and overlap-animation timer.
const Y: u32 = 32;
const X: u32 = 36;
const LIFE: u32 = 74;
const OVERLAP: u32 = 76;
/// Ghost list head, player pointers and current scene phase.
const GHOSTS: u32 = 0x406e88;
const PLAYERS: u32 = 0x406e78;
const PHASE: u32 = 0x406ee2;
/// Score in packed BCD and temporary score-glyph position.
const POINTS: u32 = 0x406fee;
const GLYPH_Y: u32 = 0x40803a;
const GLYPH_X: u32 = 0x40803e;

/// Routine 0xa673a: test overlaps, award points, animate and expire.
pub fn tick(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(PHASE) != 0 {
        remove(m, t);
        return;
    }
    let mut ghost = m.ram.l(GHOSTS);
    let mut timer = m.residue.d[3] as u16;
    let mut y = m.residue.d[4] as u16;
    let mut x = m.residue.d[5] as u16;
    if ghost != 0 {
        y = m.ram.w(t + Y);
        x = m.ram.w(t + X);
        timer = m.ram.w(t + OVERLAP);
        m.residue.d[4] = (m.residue.d[4] & 0xffff0000) | u32::from(y);
        m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(x);
        let previous = m.ram.l(t + 120);
        while ghost != 0 {
            if near(m, ghost, x, y) && (timer == 0 || ghost != previous) {
                timer = 116;
                m.ram.set_l(t + 120, ghost);
            }
            ghost = m.ram.l(ghost + 116);
        }
    }
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(timer); // 0xa6758/0xa677e, restored after collection.
    for i in 0..2 {
        let player = m.ram.l(PLAYERS + i * 4);
        if player == 0 || !near(m, player, x, y) {
            continue;
        }
        m.residue.d[7] = 1 - i;
        let mut sound = 305u16;
        if m.ram.w(0x406eec) == 257 {
            let flag = m.ram.b(player + 54);
            let delta = flag | if flag == 0 { 255 } else { 0 };
            m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(delta);
            sound = (sound & 0xff00) | u16::from((sound as u8).wrapping_add(delta));
        }
        crate::ghost_sprite::sound(m, p, sound, 2);
        let controller = m.ram.l(player + 12);
        m.ram
            .set_w(controller + 86, m.ram.w(controller + 86).wrapping_add(1));
        let points = m.ram.l(POINTS);
        crate::player_movement::award_score(m, p, controller, points);
        m.ram.set_w(GLYPH_Y, m.ram.w(t + Y));
        m.ram.set_w(GLYPH_X, m.ram.w(t + X));
        glyphs(m, p, m.ram.l(t + 12), points);
        if m.halt.is_none() {
            remove(m, t);
        }
        return;
    }
    m.residue.d[7] = 65535;
    if timer != 0 {
        timer = timer.wrapping_sub(1);
        m.ram.set_w(t + OVERLAP, timer);
        let offset = 58u16.wrapping_sub(timer >> 1) & !1;
        m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(offset); // 0xa6834..0xa6842.
        m.ram.set_w(
            t + 42,
            p.w(0xa6866u32.wrapping_add_signed(i32::from(offset as i16))),
        );
    }
    if (m.ram.w(t + LIFE) as i16) <= 120 {
        m.ram.set_w(t + 52, !m.ram.w(t + 52));
    }
    let old = m.ram.w(t + LIFE) as i16;
    m.ram.set_w(t + LIFE, (old as u16).wrapping_sub(1));
    if old <= 1 {
        remove(m, t);
    }
}
/// Carry interval in the two wrapping SUB/SUBQ/ADDQ overlap tests.
fn near(m: &Machine, other: u32, x: u16, y: u16) -> bool {
    m.ram.w(other + X).wrapping_sub(x).wrapping_sub(3) >= 65530
        && m.ram.w(other + Y).wrapping_sub(y).wrapping_sub(3) >= 65530
}
/// Routine 0x344c: remove this childless bonus object.
fn remove(m: &mut Machine, t: u32) {
    if tasks::kill(&mut m.ram, t).is_err() {
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x344c });
    }
}
/// Routine 0xa68aa: choose ROM score digits and allocate their sprites.
pub fn glyphs(m: &mut Machine, p: &Program, parent: u32, points: u32) {
    let word = points as u16;
    let mut sprites = Vec::new();
    let saved_d1 = m.residue.d[1];
    let digit_register;
    if (points as i32) < 4096 {
        let digits = p.w(0xa6aa6 + u32::from((word >> 7) & 30));
        digit_register = (saved_d1 & 0xffff0000) | u32::from(digits);
        if digits == 65535 {
            m.residue.d[1] = saved_d1 & 0xffff0000;
            invalid_score(m, p);
            return;
        }
        sprites.extend([
            (digits as u8, 8, 0xa6b38),
            ((digits >> 8) as u8, 0, 0xa6bba),
        ]);
    } else if (points as i32) < 65536 {
        let special = match word {
            0x5000 => Some(0xa68a8),
            0x1600 => Some(0xa68a2),
            0x3200 => Some(0xa68a4),
            _ => None,
        };
        if let Some(a) = special {
            let digits = p.w(a);
            digit_register = (saved_d1 & 0xffff0000) | u32::from(digits);
            sprites.extend([
                (digits as u8, 8, 0xa6b38),
                ((digits >> 8) as u8, 0, 0xa6bba),
            ]);
        } else if word & 0x0f00 != 0 {
            m.residue.d[1] = (saved_d1 & 0xffff0000) | u32::from(word & 0x0f00);
            invalid_score(m, p);
            return;
        } else {
            let code = p.b(0xa6aa6 + u32::from(word.rotate_left(5) & 30));
            digit_register = (saved_d1 & 0xffff0000) | u32::from(code);
            sprites.extend([(code, 65535, 0xa695a), (109, 5, 0xa69dc), (109, 9, 0xa6a5e)]);
        }
    } else {
        let code = p.b(0xa6aa6 + (((points >> 16) * 2) & 30));
        digit_register = (saved_d1 & 0xffffff00) | u32::from(code);
        if digit_register as u16 == 65535 {
            m.residue.d[1] = saved_d1 & 0xffff0000;
            invalid_score(m, p);
            return;
        }
        sprites.extend([
            (code, 65533, 0xa6c56),
            (109, 3, 0xa6cd8),
            (109, 11, 0xa6d5a),
        ]);
    }
    for (code, offset, name) in sprites {
        if crate::ghost_sprite::score_sprite(m, p, parent, code, offset, name) {
            continue;
        }
        m.residue.d[1] = digit_register;
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x8426a });
        return;
    }
}
/// Routine 0xa6d74: draw the invalid-score diagnostic and loop at 0xa6dc0.
fn invalid_score(m: &mut Machine, p: &Program) {
    crate::vdp::set(m, 1, 12);
    crate::vdp::set(m, 0, 29);
    crate::vdp::text_up(m, p, 0xa6da8);
    m.halt = Some(ncv2_core::system::Halt::DiagnosticLoop { address: 0xa6dc0 });
}
