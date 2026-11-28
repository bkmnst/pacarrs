//! Player overlay sprite (inferred), routine 0x9321c.
//! The parent supplies position, facing (+44), animation height (+42),
//! mode (+56), and movement vectors (+60/+62). Child +78 cycles visibility.
//! D1 is untouched, including its upper bytes consumed by later handlers.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, Residue};

/// Parent task pointer.
const PARENT: u32 = 12;
/// Integer sprite position words.
const Y: u32 = 32;
const X: u32 = 36;
/// Sprite geometry and code.
const Y_OFFSET: u32 = 40;
const X_OFFSET: u32 = 42;
const FACING: u32 = 44;
const CODE: u32 = 46;
/// Visibility word and animation byte.
const VISIBLE: u32 = 52;
const PHASE: u32 = 78;
/// Parent movement mode and vectors.
const MODE: u32 = 56;
const DY: u32 = 60;
const DX: u32 = 62;
/// Parent object kind (inferred).
const KIND: u32 = 20;

pub const HANDLERS: &[Native] = &[Native {
    // Forward D1 intact for the following ghost reader.
    inherited: Residue {
        d: [0, u32::MAX, 0, 0, 0, 0, 0, 0],
        ..Residue::NONE
    },
    ..Native::new(0x9321c, overlay)
}];

/// Routine 0x9321c with dispatch tails 0x93378, 0x93384 and 0x93390.
pub fn overlay(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let parent = r.l(t + PARENT);
    let facing = r.w(parent + FACING);
    let (oy, ox) = if matches!(r.w(parent + CODE), 55 | 63) {
        (9, 7)
    } else if facing == 0 {
        (7, 10)
    } else {
        (7, 6)
    };
    r.set_w(t + Y_OFFSET, oy);
    r.set_w(t + X_OFFSET, ox);
    r.set_w(t + Y, r.w(parent + Y));
    let mut x = r.w(parent + X);
    let mut height = r.w(parent + X_OFFSET);
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(height);
    if facing == 2 {
        height = height.wrapping_sub(16);
        m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(height);
        if r.w(parent + KIND) as i16 <= 16 {
            if (height as i16) < 0 {
                height = 6;
                m.residue.d[3] = 6; // MOVEQ at 0x93282.
            }
        } else if (height as i16) < 6 {
            let frame = r.w(parent + CODE) & 31;
            if frame >= 24 || frame == 4 {
                x = x.wrapping_add(height.wrapping_sub(8));
                height = 8;
                m.residue.d[3] = 8; // MOVEQ at 0x932a2.
            }
        }
    }
    if height as i16 >= 48 {
        r.set_w(t + VISIBLE, 0);
        return;
    }
    let vectors = r.w(parent + DY) | r.w(parent + DX);
    if r.w(parent + MODE) != 0 {
        m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(vectors);
    }
    if r.w(parent + MODE) != 0 && vectors != 0 {
        if height == 8 {
            r.set_w(t + CODE, if facing == 0 { 87 } else { 85 });
        } else {
            m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(height);
            if facing == 0 {
                height = height.wrapping_add(8);
                m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(height);
            }
            if height as i16 > 24 {
                height = 24;
                m.residue.d[3] = 24; // MOVEQ clamp at 0x932f6/0x9334e.
            }
            if matches!(r.w(parent + MODE), 4 | 8) {
                m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(facing);
                r.set_w(t + CODE, if facing == 0 { 87 } else { 85 });
                if facing != 0 {
                    let offset =
                        r.w(parent + X_OFFSET)
                            .wrapping_sub(if facing == 1 { 8 } else { 24 });
                    x = x.wrapping_add(offset);
                    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(offset);
                }
            } else {
                r.set_b(
                    t + CODE + 1,
                    p.b(0x9339c_u32.wrapping_add_signed(i32::from(height as i16))),
                );
            }
        }
    } else {
        if facing == 0 {
            height = height.wrapping_add(8);
            m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(height);
        }
        if height as i16 > 24 {
            height = 24;
            m.residue.d[3] = 24; // MOVEQ clamp at 0x932f6/0x9334e.
        }
        r.set_b(
            t + CODE + 1,
            p.b(0x9339c_u32.wrapping_add_signed(i32::from(height as i16))),
        );
    }
    r.set_w(t + X, x);
    let phase = r.b(t + PHASE);
    match p.l(0x93368 + u32::from(phase)) {
        0x93378 | 0x93384 => {
            r.set_b(t + PHASE, phase.wrapping_add(4));
            r.set_b(t + VISIBLE + 1, 1);
        }
        0x93390 => {
            r.set_b(t + VISIBLE + 1, 0);
            r.set_b(t + PHASE, 0);
        }
        target => panic!("overlay phase {phase}: {target:x}"),
    }
}
