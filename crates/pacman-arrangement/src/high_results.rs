//! Ending result rows (roles inferred), 0xb51c8..0xb5b08. Task +120 points
//! to the controller; +66/+68 select the tile origin, +74 is the countdown,
//! +76 the displayed count, and byte +54 selects the player palette/sound.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};
pub const HANDLERS: &[Native] = &[
    Native::new(0xb51c8, first_start),
    Native::new(0xb536e, first_count),
    Native::new(0xb549e, second_start),
    Native::new(0xb5646, second_count),
    Native::new(0xb572a, third_start),
    Native::new(0xb58d2, third_count),
    Native::new(0xb59dc, total),
];
const ROW: u32 = 66;
const COL: u32 = 68;
const LEFT: u32 = 74;
const SHOWN: u32 = 76;
const DELAY: u32 = 78;
const OWNER: u32 = 120;
fn word(m: &mut Machine, r: usize, v: u16) {
    m.residue.d[r] = (m.residue.d[r] & 0xffff0000) | u32::from(v);
}
fn byte(m: &mut Machine, r: usize, v: u8) {
    m.residue.d[r] = (m.residue.d[r] & 0xffffff00) | u32::from(v);
}
fn palette(m: &Machine, t: u32) -> u16 {
    if m.ram.b(t + 54) == 0 { 32 } else { 64 }
}
fn tick(m: &mut Machine, t: u32) -> bool {
    let old = m.ram.b(t + DELAY);
    m.ram.set_b(t + DELAY, old.wrapping_sub(1));
    old as i8 <= 1
}
fn adjust(m: &mut Machine, delta: i8) {
    let v = m.vdp.read(4).wrapping_add_signed(delta);
    m.vdp.write(4, v);
}
/// Routine 0xb25aa: select the one/two-player sound variant from byte D1.
fn sound(m: &mut Machine, p: &Program, t: u32, code: u16) {
    let status = m.ram.b(t + 54);
    byte(m, 1, status);
    let code = if m.ram.w(0x406eec) == 257 {
        if status == 0 {
            code.wrapping_sub(1)
        } else {
            code.wrapping_add(1)
        }
    } else {
        code
    };
    crate::ghost_sprite::sound(m, p, code, 1);
}
/// Routine 0x84202: the coloured, upward text case used by these row headers.
fn title(m: &mut Machine, p: &Program, t: u32, kind: u32, first: bool) {
    let row = (if kind == 0 { 24u16 } else { 25 }).wrapping_sub(m.ram.w(t + ROW));
    let col = m.ram.w(t + COL);
    word(m, 1, col);
    m.vdp.write(5, 1);
    m.vdp.write(4, col as u8);
    m.vdp.write(5, 0);
    m.vdp.write(4, row as u8);
    let mut a = if kind == 0 { 0xb511b } else { 0xb511e };
    let style = if first { 8192u16 } else { 16384 };
    loop {
        let code = p.b(a);
        a += 1;
        if code == 191 {
            break;
        }
        let tile = u16::from(code).wrapping_add(style);
        m.vdp.write(0, tile as u8);
        m.vdp.write(0, (tile >> 8) as u8);
        adjust(m, -1);
    }
}
/// Routine 0xb51c8: initialize the controller +78 result row.
pub fn first_start(m: &mut Machine, p: &Program, t: u32) {
    start(m, p, t, 0)
}
/// Routine 0xb549e: initialize the controller +80 result row.
pub fn second_start(m: &mut Machine, p: &Program, t: u32) {
    start(m, p, t, 1)
}
/// Routine 0xb572a: initialize the controller +86 result row.
pub fn third_start(m: &mut Machine, p: &Program, t: u32) {
    start(m, p, t, 2)
}
fn start(m: &mut Machine, p: &Program, t: u32, kind: u32) {
    let first = m.ram.w(t + 46) == 256;
    if let Some(c) = tasks::spawn(&mut m.ram, t, 3) {
        let name = match (kind, first) {
            (0, true) => 0xb524a,
            (0, false) => 0xb52fe,
            (1, true) => 0xb5520,
            (1, false) => 0xb55d4,
            (2, true) => 0xb57ac,
            _ => 0xb5860,
        };
        m.ram.set_l(c + 20, p.l(name));
        m.ram.set_l(c + 24, p.l(name + 4));
        for (f, v) in [
            (
                46,
                if kind == 0 {
                    if first { 42 } else { 43 }
                } else if kind == 1 {
                    206
                } else {
                    242
                },
            ),
            (
                32,
                m.ram
                    .w(t + ROW)
                    .wrapping_add(if kind == 0 { 4 } else { 3 })
                    .wrapping_shl(3),
            ),
            (
                36,
                m.ram
                    .w(t + COL)
                    .wrapping_add(2)
                    .wrapping_shl(3)
                    .wrapping_neg(),
            ),
            (
                50,
                if kind == 0 {
                    13
                } else if kind == 1 {
                    if first { 10 } else { 11 }
                } else {
                    12
                },
            ),
            (44, 1),
            (40, 4),
            (42, 8),
            (52, 1),
        ] {
            m.ram.set_w(c + f, v);
        }
        m.ram
            .set_l(c + 28, if kind == 1 { 0xb5474 } else { 0xb5446 });
    }
    title(m, p, t, kind, first);
    let owner = m.ram.l(t + OWNER);
    let value = m.ram.w(owner
        + match kind {
            0 => 78,
            1 => 80,
            _ => 86,
        });
    let limit = if kind == 0 { 9 } else { 999 };
    m.ram.set_w(
        t + LEFT,
        if value as i16 > limit {
            limit as u16
        } else {
            value
        },
    );
    m.ram.set_w(t + SHOWN, 0);
    m.ram.set_l(
        t + 28,
        match kind {
            0 => 0xb536e,
            1 => 0xb5646,
            _ => 0xb58d2,
        },
    );
    m.ram.set_b(t + DELAY, if kind == 0 { 12 } else { 4 });
    count(m, p, t, kind);
}
/// Routine 0xb536e: display the first count, then its packed award.
pub fn first_count(m: &mut Machine, p: &Program, t: u32) {
    count(m, p, t, 0)
}
/// Routine 0xb5646: display the second count, then its BCD award.
pub fn second_count(m: &mut Machine, p: &Program, t: u32) {
    count(m, p, t, 1)
}
/// Routine 0xb58d2: display the third count, then its doubled BCD award.
pub fn third_count(m: &mut Machine, p: &Program, t: u32) {
    count(m, p, t, 2)
}
fn count(m: &mut Machine, p: &Program, t: u32, kind: u32) {
    if !tick(m, t) {
        return;
    }
    let old = m.ram.w(t + LEFT);
    m.ram.set_w(t + LEFT, old.wrapping_sub(1));
    if (old as i16) > 0 {
        sound(
            m,
            p,
            t,
            match kind {
                0 => 297,
                1 => 308,
                _ => 305,
            },
        );
        let shown = m.ram.w(t + SHOWN).wrapping_add(1);
        m.ram.set_w(t + SHOWN, shown);
        let row = (if kind == 0 { 23u16 } else { 24 }).wrapping_sub(m.ram.w(t + ROW));
        let col = m.ram.w(t + COL);
        word(m, 1, col);
        if kind == 0 {
            m.vdp.write(5, 1);
            m.vdp.write(4, col as u8);
            m.vdp.write(5, 0);
            m.vdp.write(4, row as u8);
            word(m, 2, shown);
            m.vdp.write(0, shown as u8);
            m.vdp.write(0, palette(m, t) as u8);
        } else {
            m.vdp.write(5, 0);
            m.vdp.write(4, row as u8);
            m.vdp.write(5, 1);
            m.vdp.write(4, col as u8);
            word(m, 1, palette(m, t));
            decimal(m, shown, m.residue.d[1] as u8);
        }
        m.ram.set_b(t + DELAY, if kind == 0 { 12 } else { 4 });
        return;
    }
    let owner = m.ram.l(t + OWNER);
    let points = if kind == 0 {
        let shift = if m.ram.w(owner + 76) as i16 > 1 {
            16
        } else {
            20
        };
        m.residue.d[1] = shift;
        u32::from(m.ram.w(owner + 78)).wrapping_shl(shift)
    } else {
        let points = bcd(m.ram.w(owner + if kind == 1 { 80 } else { 86 })).wrapping_shl(12);
        m.residue.d[1] = 12;
        if kind == 1 {
            points
        } else {
            m.ram.set_l(0x408082, points);
            m.ram.set_l(0x408086, points);
            let doubled = double_bcd(points);
            m.ram.set_l(0x408086, doubled);
            doubled
        }
    };
    crate::player_movement::award_score(m, p, owner, points);
    position_award(m, t, true);
    word(m, 1, palette(m, t));
    packed_score(m, points, m.residue.d[1] as u8);
    m.ram.set_l(
        t + 28,
        match kind {
            0 => 0xb5446,
            1 => 0xb5728,
            _ => 0xb59da,
        },
    );
    m.ram.set_w(0x408078, m.ram.w(0x408078) | m.ram.w(t + 46));
}
/// Routine 0x8532c: convert an unsigned word to five packed decimal digits.
fn bcd(mut value: u16) -> u32 {
    let mut result = 0;
    for shift in (0..20).step_by(4) {
        result |= u32::from(value % 10) << shift;
        value /= 10;
    }
    result
}
fn double_bcd(value: u32) -> u32 {
    let mut result = 0;
    let mut carry = 0u16;
    for shift in (0..32).step_by(8) {
        let v = (value >> shift) as u8;
        let raw = u16::from(v) * 2 + carry;
        let corrected = raw
            + if u16::from(v & 15) * 2 + carry > 9 {
                6
            } else {
                0
            };
        carry = u16::from(corrected > 153);
        let byte = corrected + if carry != 0 { 96 } else { 0 };
        result |= u32::from(byte as u8) << shift;
    }
    result
}
/// Routine 0xb5a50: seven packed digits in two rows, suppressing leading zeroes.
fn packed_score(m: &mut Machine, mut value: u32, palette: u8) {
    value = value.rotate_left(8);
    let mut visible = false;
    for remaining in (0..7).rev() {
        let digit = value as u8 & 15;
        if digit != 0 || visible {
            m.vdp.write(0, digit + 64);
            m.vdp.write(0, palette);
            m.vdp.write(5, 1);
            adjust(m, 1);
            m.vdp.write(0, digit + 96);
            m.vdp.write(0, palette);
            adjust(m, -1);
            m.vdp.write(5, 0);
            adjust(m, -1);
            visible = true;
        } else {
            m.vdp.write(5, 0);
            adjust(m, -1);
        }
        value = value.rotate_left(4);
        if remaining == 1 {
            visible = true;
        }
    }
}
/// Routine 0xb5ab0: three decimal positions, with leading zero suppression.
fn decimal(m: &mut Machine, value: u16, palette: u8) {
    m.vdp.write(5, 0);
    let hundreds = value / 100;
    let tens = (value % 100) / 10;
    let ones = value % 10;
    if hundreds != 0 {
        m.vdp.write(0, hundreds as u8);
        m.vdp.write(0, palette);
    }
    adjust(m, -1);
    if tens != 0 || hundreds != 0 {
        m.vdp.write(0, tens as u8);
        m.vdp.write(0, palette);
    }
    adjust(m, -1);
    m.vdp.write(0, ones as u8);
    m.vdp.write(0, palette);
}
fn position_award(m: &mut Machine, t: u32, advance: bool) {
    m.residue.d[3] = 28;
    word(m, 3, 28u16.wrapping_sub(m.ram.w(t + ROW)));
    word(m, 4, m.ram.w(t + COL).wrapping_add(u16::from(advance)));
    m.vdp.write(5, 0);
    m.vdp.write(4, m.residue.d[3] as u8);
    m.vdp.write(5, 1);
    m.vdp.write(4, m.residue.d[4] as u8);
}
/// Routine 0xb59dc: display the controller's total and mark its row finished.
pub fn total(m: &mut Machine, p: &Program, t: u32) {
    position_award(m, t, false);
    word(m, 1, palette(m, t));
    let owner = m.ram.l(t + OWNER);
    packed_score(m, m.ram.l(owner + 50), m.residue.d[1] as u8);
    m.ram.set_l(t + 28, 0xb5a4e);
    m.ram.set_w(0x408078, m.ram.w(0x408078) | m.ram.w(t + 46));
    sound(m, p, t, 291);
}
