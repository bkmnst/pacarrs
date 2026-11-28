//! Player appearance, transformation and particles (inferred), 0x9533c..0x955a6.
//! Palette pulse helper 0x90a78 reads 0x406b62's palette group table.
use crate::{Native, palette, program::Program, task};
use ncv2_core::system::{Machine, global, tasks};
/// Countdown byte.
const DELAY: u32 = 78;
/// Animation table index.
const FRAME: u32 = 74;
/// Palette pulse amplitude word.
const PULSE: u32 = 96;
/// Particle velocity word.
const SPEED: u32 = 58;
/// Next handler address.
const HANDLER: u32 = 28;
/// Vertical position, fixed point.
const Y: u32 = 32;
/// Horizontal position, fixed point.
const X: u32 = 36;
/// Vertical sprite offset.
const Y_OFFSET: u32 = 40;
/// Horizontal sprite offset.
const X_OFFSET: u32 = 42;
/// Sprite attributes.
const ATTRIBUTES: u32 = 44;
/// Sprite code word.
const CODE: u32 = 46;
/// Sprite code low byte.
const CODE_BYTE: u32 = 47;
/// Priority word, alternated for particles.
const PRIORITY_WORD: u32 = 48;
/// Priority low byte.
const PRIORITY_BYTE: u32 = 49;
/// Sprite colour word.
const COLOUR: u32 = 50;
/// Colour low byte.
const COLOUR_BYTE: u32 = 51;
/// Visibility word.
const VISIBLE: u32 = 52;
/// Player selector byte.
const PLAYER: u32 = 54;
/// Word restored after transformation.
const UNKNOWN_56: u32 = 56;
/// Saved vertical offset.
const SAVED_Y_OFFSET: u32 = 106;
/// Saved horizontal offset.
const SAVED_X_OFFSET: u32 = 108;
/// Saved word for +56.
const SAVED_56: u32 = 110;
/// Shrinking sprite offset.
const SHRINK: u32 = 124;
/// Added horizontal offset.
const OFFSET: u32 = 126;

pub const HANDLERS: &[Native] = &[
    Native {
        inherited: ncv2_core::system::Residue {
            d: [0, 0x80000000, 0, 0, 0, 0, 0, 0],
            ..ncv2_core::system::Residue::NONE
        },
        ..Native::new(0x9533c, init)
    },
    Native {
        inherited: ncv2_core::system::Residue {
            d: [0, 0x80000000, 0, 0, 0, 0, 0, 0],
            ..ncv2_core::system::Residue::NONE
        },
        ..Native::new(0x953c8, begin)
    },
    Native {
        inherited: ncv2_core::system::Residue {
            d: [0, 0x80000000, 0, 0, 0, 0, 0, 0],
            ..ncv2_core::system::Residue::NONE
        },
        ..Native::new(0x953e4, animate)
    },
    Native::new(0x95552, particle),
];
/// Routine 0x953c8: delay before the transformation.
pub fn begin(m: &mut Machine, p: &Program, t: u32) {
    let old_delay = m.ram.b(t + DELAY);
    let delay = old_delay.wrapping_sub(1);
    m.ram.set_b(t + DELAY, delay);
    if old_delay as i8 > 1 {
        return;
    }
    m.ram.set_w(t + VISIBLE, 1);
    m.ram.set_b(t + DELAY, 1);
    m.ram.set_l(t + HANDLER, 0x953e4);
    animate(m, p, t);
}
/// Routine 0x90a78: pulse a player's palette and visibility.
pub fn pulse(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let amplitude = r.w(t + PULSE).wrapping_sub(1);
    let amplitude = if (amplitude as i16) < 0 { 0 } else { amplitude };
    r.set_w(t + PULSE, amplitude);
    let mut level = amplitude.wrapping_add(128);
    if level as i16 > 255 {
        level = 255
    }
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(level);
    let mut frame = r.w(0x406e66);
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(frame);
    if level as i16 > 184 {
        if frame & 1 == 0 {
            r.set_w(t + VISIBLE, 0);
            return;
        }
    } else {
        frame &= 3;
        m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(frame);
        if frame == 0 && amplitude != 0 {
            r.set_w(t + VISIBLE, 0);
            return;
        }
    }
    if frame & 2 == 0 {
        let delta = level.wrapping_sub(128);
        level = delta.wrapping_mul(3) / 4 + 128;
    }
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(level);
    r.set_w(t + VISIBLE, 1);
    let player = u32::from(r.b(t + PLAYER) != 0);
    let at = r.l(0x406b62) + player;
    let group = if at < 0x400000 { p.b(at) } else { r.b(at) };
    let dirty = r.w(global(72)) | ((1u32 << (group % 32)) as u16);
    // MOVE.W plus a register BSET at 0x90afc/0x90b30 retains high bits.
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(dirty) | (1u32 << (group % 32));
    r.set_w(global(72), dirty);
    let offset = ((i32::from(group as i8) as u32).wrapping_mul(48) as u16) as i16;
    palette::transform(
        r,
        level as u8,
        8,
        0x406800u32.wrapping_add_signed(i32::from(offset)),
        0x409000u32.wrapping_add_signed(i32::from(offset)),
        m.residue.d[1] & 0x80000000 != 0,
    );
}
/// Routine 0x953e4: palette pulse, particles and animation table.
pub fn animate(m: &mut Machine, p: &Program, t: u32) {
    pulse(m, p, t);
    let r = &mut m.ram;
    r.set_w(t + PULSE, r.w(t + PULSE).wrapping_add(3));
    let old_delay = r.b(t + DELAY);
    let delay = old_delay.wrapping_sub(1);
    r.set_b(t + DELAY, delay);
    if old_delay as i8 > 1 {
        return;
    }
    let frame = r.w(t + FRAME);
    m.residue.d[5] = (m.residue.d[5] & 0xffff0000)
        | u32::from(((frame & 0xff00) | u16::from((frame as u8).wrapping_add(r.b(t + CODE)))) & 3);
    if ((frame & 0xff00) | u16::from((frame as u8).wrapping_add(r.b(t + CODE)))) & 3 == 0 {
        m.residue.d[4] = 8;
        m.residue.d[7] = 2;
        let x = r.w(t + X);
        let mut dy = ((r.w(global(1202)) as u8 as i8 as i16) >> 6) + 2;
        m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(dy as u16);
        let mut priority = 14u16;
        for (i, speed) in [-336i16, -196, -56].into_iter().enumerate() {
            m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(speed as u16);
            let Some(child) = tasks::spawn_keep(&mut m.ram, t, 3) else {
                task::overflow(m, p, t);
                return;
            };
            let r = &mut m.ram;
            r.set_l(child + HANDLER, 0x95552);
            r.set_w(child + FRAME, 0);
            r.set_w(child + Y, r.w(t + Y).wrapping_add(dy as u16));
            r.set_w(child + X, x);
            r.set_w(child + Y_OFFSET, 8);
            r.set_w(child + X_OFFSET, 8);
            r.set_w(child + ATTRIBUTES, 1);
            r.set_w(child + VISIBLE, if i == 2 { 65535 } else { 10 });
            r.set_w(child + COLOUR, r.w(t + COLOUR));
            r.set_w(child + SPEED, speed as u16);
            r.set_w(child + PRIORITY_WORD, priority);
            r.set_w(child + CODE, 22);
            dy += if i == 1 { 4 } else { -8 };
            m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(dy as u16);
            priority ^= 255;
        }
    }
    let r = &mut m.ram;
    m.residue.d[5] = i32::from(r.w(t + FRAME) as i16) as u32;
    r.set_b(t + DELAY, 1);
    r.set_w(t + VISIBLE, 1);
    let address = 0x955a8u32.wrapping_add_signed(i32::from(r.w(t + FRAME) as i16));
    let code = p.b(address);
    let (attr, width, height) = if code != 255 && code >= 204 {
        (2, 16, 16)
    } else {
        (1, 8, (r.w(t + SHRINK) as i16).clamp(8, 16) as u16)
    };
    r.set_w(t + ATTRIBUTES, attr);
    r.set_w(t + Y_OFFSET, width);
    r.set_w(t + X_OFFSET, height.wrapping_add(r.w(t + OFFSET)));
    r.set_w(t + SHRINK, r.w(t + SHRINK).wrapping_sub(1));
    r.set_b(t + CODE_BYTE, code);
    r.set_w(t + FRAME, r.w(t + FRAME).wrapping_add(1));
    if address + 1 == 611791 {
        r.set_l(t + HANDLER, 592052);
        r.set_l(
            if r.b(t + PLAYER) == 0 {
                0x406e78
            } else {
                0x406e7c
            },
            t,
        );
        for (dst, src) in [
            (Y_OFFSET, SAVED_Y_OFFSET),
            (X_OFFSET, SAVED_X_OFFSET),
            (UNKNOWN_56, SAVED_56),
        ] {
            r.set_w(t + dst, r.w(t + src));
        }
    }
}
/// Routine 0x95552: blinking particles. Full position subtraction retains
/// stale fractional X left by spawn_keep; +74 was explicitly cleared.
pub fn particle(m: &mut Machine, _: &Program, t: u32) {
    let r = &mut m.ram;
    let frame = r.w(t + FRAME).wrapping_add(1);
    if frame as i16 > 11 {
        tasks::kill(r, t).expect("particle has no children");
        return;
    }
    r.set_w(t + FRAME, frame);
    if frame & 1 == 0 {
        r.set_b(t + COLOUR_BYTE, r.b(t + COLOUR_BYTE) ^ 1)
    }
    let visible = !r.w(t + VISIBLE);
    r.set_w(t + VISIBLE, visible);
    if visible != 0 {
        r.set_w(t + SPEED, r.w(t + SPEED).wrapping_sub(39));
        r.set_b(t + PRIORITY_BYTE, !r.b(t + PRIORITY_BYTE));
    }
    r.set_l(
        t + X,
        r.l(t + X)
            .wrapping_sub((i32::from(r.w(t + SPEED) as i16) as u32) << 8),
    );
    if frame as i16 >= 5 {
        r.set_w(t + VISIBLE, if frame & 1 == 0 { 65535 } else { 0 });
    }
}

/// Routine 0x9533c: initialize the player's appearance animation.
pub fn init(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_w(t + Y_OFFSET, m.ram.w(t + SAVED_Y_OFFSET));
    m.ram
        .set_w(t + OFFSET, m.ram.w(t + SAVED_X_OFFSET).wrapping_sub(8));
    m.ram.set_w(t + SHRINK, 33);
    let parent = m.ram.l(t + 12);
    if m.ram.b(0x406eea) != 0 && m.ram.w(parent + 48) != 0 {
        let mut code = 291u16;
        if m.ram.w(0x406eec) == 257 {
            let player = m.ram.b(t + PLAYER);
            let flag = if player == 0 { 255 } else { 0 };
            let value = player | flag;
            m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(value);
            code = (code & 0xff00) | u16::from((code as u8).wrapping_add(value));
        }
        crate::ghost_sprite::sound(m, p, code, 1);
    }
    m.ram
        .set_w(parent + 48, m.ram.w(parent + 48).wrapping_add(1));
    m.ram.set_w(t + FRAME, 0);
    m.ram
        .set_b(t + DELAY, if m.ram.b(0x406eea) == 0 { 33 } else { 1 });
    m.ram.set_l(t + HANDLER, 0x953c8);
    m.ram.set_w(t + PULSE, 18);
    m.ram.set_w(t + VISIBLE, 0);
    begin(m, p, t);
}
