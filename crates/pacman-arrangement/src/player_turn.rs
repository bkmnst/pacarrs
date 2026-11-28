//! Player turn animation (inferred), routines 0x908b4, 0x9090c and 0x909b4.
//! Task +74 indexes animation pairs, +76 is the frame timer, +120 its limit.
use crate::{Native, program::Program, task, transformation};
use ncv2_core::system::{Machine, Residue, tasks};
const INHERITED: Residue = Residue {
    d: [0, 0x80000000, 0, 0, 0, 0, 0, 0],
    ..Residue::NONE
};
pub const HANDLERS: &[Native] = &[
    Native::new(0x909b4, resume),
    Native {
        inherited: INHERITED,
        ..Native::new(0x908b4, begin)
    },
    Native {
        inherited: INHERITED,
        ..Native::new(0x9090c, animate)
    },
];
/// Routine 0x90a00: allocate the turn effect (inferred).
pub fn effect(m: &mut Machine, p: &Program, t: u32) {
    let Some(c) = tasks::spawn(&mut m.ram, t, 3) else {
        task::overflow(m, p, t);
        return;
    };
    let r = &mut m.ram;
    r.set_l(c + 28, 0x9321c);
    for (field, value) in [
        (46, 76),
        (50, 3),
        (48, 254),
        (120, 76),
        (40, 7),
        (42, 6),
        (44, 1),
    ] {
        r.set_w(c + field, value);
    }
    r.set_b(c + 78, (r.w(t + 20) & 12) as u8);
    r.set_l(c + 20, p.l(0x90a5e));
    r.set_l(c + 24, p.l(0x90a62));
}
/// Routine 0x908b4: select the turn animation and enter its first frame.
pub fn begin(m: &mut Machine, p: &Program, t: u32) {
    effect(m, p, t);
    let r = &mut m.ram;
    r.set_b(t + 88, 2);
    r.set_l(t + 28, 0x9090c);
    r.set_w(t + 74, 0);
    let direction = r.b(t + 64);
    let low = direction & 3;
    let high = direction & 12;
    let index = if high != 0 && low == r.b(t + 65) {
        high
    } else {
        low * 4
    };
    let index = index.wrapping_add(r.b(t + 65));
    r.set_w(t + 116, u16::from(index));
    r.set_w(
        t + 120,
        p.b(if r.b(t + 54) == 0 { 0x90894 } else { 0x908a4 } + u32::from(index)) as i8 as i16
            as u16,
    );
    r.set_w(t + 76, 4);
    animate(m, p, t);
}
/// Routine 0x9090c: advance turn sprite pairs and restore movement.
pub fn animate(m: &mut Machine, p: &Program, t: u32) {
    transformation::pulse(m, p, t);
    let r = &mut m.ram;
    let special = r.b(0x406eea) != 0;
    if !special {
        r.set_w(t + 52, 1);
    }
    let timer = r.w(t + 76).wrapping_sub(1);
    r.set_w(t + 76, timer);
    if timer as i16 > 0 {
        return;
    }
    let frame = u32::from(r.w(t + 74));
    let at = 0x90868 + frame + if r.b(t + 54) == 0 { 0 } else { 0x16 };
    r.set_b(t + 47, p.b(at));
    r.set_b(t + 43, p.b(at + 1).wrapping_add(r.b(t + 127)));
    r.set_w(t + 74, (frame as u16).wrapping_add(2));
    if special {
        r.set_w(t + 96, r.w(t + 96).wrapping_add(12));
        r.set_w(t + 76, 2);
    } else {
        r.set_w(
            t + 96,
            (p.b(0x90869 + frame).wrapping_sub(6) as i8 as i16 as u16)
                .wrapping_mul(16)
                .wrapping_add(1),
        );
        r.set_w(t + 76, 4);
    }
    if r.w(t + 120) as i16 > r.w(t + 74) as i16 {
        return;
    }
    r.set_l(t + 28, 0x909b4);
    r.set_w(t + 96, if special { 150 } else { 1 });
    if special {
        let next = r.l(t + 112);
        r.set_l(t + 28, if next == 0x909b4 { 0x90b4e } else { next });
        if r.w(t + 58) as i16 <= 0 {
            r.set_w(t + 58, r.w(0x406f4c));
        }
    } else {
        walking_sprite(m, p, t);
    }
}
/// Routine 0x93020, tail 0x9320a: walking sprite and depth (inferred).
pub fn walking_sprite(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_b(t + 64, r.b(t + 65));
    if r.w(0x406e66) & 7 == 0 {
        let old = r.b(t + 71);
        let mut v = old.wrapping_add(if (old as i8) < 0 { 255 } else { 1 });
        if v == 5 {
            v |= 128;
        }
        if v == 128 {
            v = 0;
        }
        r.set_b(t + 71, v);
        let frame = u16::from(v & 7);
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(frame / 2);
        r.set_w(t + 42, frame + 6);
        r.set_b(
            t + 47,
            p.b(0x9307e + u32::from((r.b(t + 64) & 3) * 4) + u32::from(frame / 2)),
        );
    }
    r.set_b(t + 49, (r.w(t + 36) & 511).wrapping_sub(220) as u8);
}

/// Saved movement handler restored after the turn.
const SAVED_HANDLER: u32 = 112;
/// Movement countdown reloaded when nonpositive.
const MOVEMENT_TIMER: u32 = 58;
/// Nonzero selects the saved-handler path.
const SPECIAL_MODE: u32 = 0x406eea;
/// Reload value used by the saved-handler path.
const MOVEMENT_RELOAD: u32 = 0x406f4c;

/// Routine 0x909b4: wait with the walking sprite, or restore the saved handler.
pub fn resume(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.b(SPECIAL_MODE) == 0 {
        walking_sprite(m, p, t);
        return;
    }
    let next = m.ram.l(t + SAVED_HANDLER);
    m.ram.set_l(
        t + tasks::fields::HANDLER,
        if next == 0x909b4 { 0x90b4e } else { next },
    );
    if (m.ram.w(t + MOVEMENT_TIMER) as i16) <= 0 {
        m.ram.set_w(t + MOVEMENT_TIMER, m.ram.w(MOVEMENT_RELOAD));
    }
}
