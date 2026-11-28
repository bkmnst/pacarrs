//! Round palette cycles (inferred), 0xa7100/0xa714e and 0xa7296/0xa72e8.
//! +120/+124 are source/target pointers; +74/+76 are levels/cursors.
use crate::{Native, palette, program::Program};
use ncv2_core::system::{Machine, global};
/// Phase gates palette movement at eight.
const PHASE: u32 = 0x406ee2;
/// Round descriptor pointer.
const DESCRIPTOR: u32 = 0x406b62;
/// Colour source and refresh flags.
const COLOURS: u32 = 0x406800;
const REFRESH: u32 = 0x406b00;
/// Task-local palette pointers, levels, delay, direction and saved source.
const SOURCE: u32 = 120;
const TARGET: u32 = 124;
const LEVEL: u32 = 74;
const SECOND: u32 = 76;
const DELAY: u32 = 78;
const PERIOD: u32 = 79;
const DIRECTION: u32 = 42;
const OUTPUT: u32 = 48;
const GROUP: u32 = 52;
pub const HANDLERS: &[Native] = &[
    Native::new(0xa7100, init_interpolation),
    Native::new(0xa714e, interpolate),
    Native::new(0xa7296, init_rotation),
    Native::new(0xa72e8, rotate),
];
/// Routine 0xa7100: initialize ROM palette interpolation.
pub fn init_interpolation(m: &mut Machine, p: &Program, t: u32) {
    for field in [DIRECTION, SOURCE] {
        m.ram.set_l(t + field, 41743);
    }
    m.ram.set_l(t + TARGET, 41791);
    m.ram.set_w(t + SECOND, 11);
    m.ram.set_w(t + LEVEL, 0);
    let group = p.b(m.ram.l(DESCRIPTOR) + 32) as i8 as i16 as u16;
    m.ram.set_w(t + GROUP, group);
    let offset = group.wrapping_mul(48).wrapping_add(3);
    m.ram.set_l(
        t + OUTPUT,
        COLOURS.wrapping_add_signed(i32::from(offset as i16)),
    );
    m.ram.set_l(t + 28, 0xa714e);
    interpolate(m, p, t);
}
/// Routine 0xa714e: blend eight colours and advance through the ROM palettes.
pub fn interpolate(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(PHASE) as i16 >= 8 {
        return;
    }
    let mut level = m.ram.w(t + LEVEL);
    let source = m.ram.l(t + SOURCE);
    let target = m.ram.l(t + TARGET);
    let output = m.ram.l(t + OUTPUT);
    palette::interpolate(&mut m.ram, p, 8, level as u8, source, target, output);
    // 0x84d38 restores D1 and the source/target pointers.
    let at = REFRESH.wrapping_add_signed(i32::from(m.ram.w(t + GROUP) as i16));
    let old = m.ram.b(at);
    let value = if old >= 127 { 128 } else { old };
    m.ram.set_b(
        at,
        value.wrapping_add(u8::from(m.ram.b(global(5)) & 1 != 0)),
    );
    // 0xa7190 SNE writes only the low byte; 0x84d38 preserves D3.
    m.residue.d[3] =
        (m.residue.d[3] & 0xffffff00) | if m.ram.b(global(5)) & 1 != 0 { 255 } else { 0 };
    level = level.wrapping_add(8);
    if level as i16 > 128 {
        level = 0;
        m.ram.set_l(t + SOURCE, target);
        let cursor = m.ram.w(t + SECOND).wrapping_add(1);
        m.ram.set_w(t + SECOND, cursor);
        if cursor & 16 == 0 {
            m.ram.set_l(t + TARGET, target + 48);
        } else {
            m.ram.set_l(t + TARGET, m.ram.l(t + DIRECTION));
            m.ram.set_w(t + SECOND, 11);
        }
        m.residue.d[1] = 0;
    } else {
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(level);
    }
    m.ram.set_w(t + LEVEL, level);
}
/// Routine 0xa7296: initialize a rotating group and opposing levels.
pub fn init_rotation(m: &mut Machine, p: &Program, t: u32) {
    let group = u32::from(p.b(m.ram.l(DESCRIPTOR) + 35));
    m.ram.set_l(t + TARGET, REFRESH + group);
    m.ram.set_l(t + SOURCE, COLOURS + group * 48 + 9);
    m.ram.set_b(t + DELAY, 8);
    m.ram.set_b(t + PERIOD, 8);
    m.ram.set_w(t + LEVEL, 122);
    m.ram.set_w(t + SECOND, 138);
    m.ram.set_w(t + DIRECTION, 1);
    m.ram.set_l(t + 28, 0xa72e8);
    rotate(m, p, t);
}
/// Routine 0xa72e8: rotate four colours and pulse two adjacent palette ranges.
pub fn rotate(m: &mut Machine, _: &Program, t: u32) {
    if m.ram.w(PHASE) as i16 >= 8 {
        return;
    }
    let old = m.ram.b(t + DELAY);
    m.ram.set_b(t + DELAY, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    m.ram.set_b(t + DELAY, m.ram.b(t + PERIOD));
    let at = m.ram.l(t + SOURCE);
    let first: [u8; 3] = std::array::from_fn(|i| m.ram.b(at + i as u32));
    for i in 0..9 {
        m.ram.set_b(at + i, m.ram.b(at + i + 3));
    }
    for (i, v) in first.into_iter().enumerate() {
        m.ram.set_b(at + 9 + i as u32, v);
    }
    let direction = m.ram.w(t + DIRECTION);
    for (field, dest, subtract) in [(LEVEL, at - 6, false), (SECOND, at + 12, true)] {
        let level = m.ram.w(t + field);
        // Both callers avoid the transform's special 128-copy path.
        palette::transform(
            &mut m.ram,
            if level == 128 { 129 } else { level as u8 },
            1,
            dest + 870,
            dest,
            false,
        );
        let next = if subtract {
            level.wrapping_sub(direction)
        } else {
            level.wrapping_add(direction)
        };
        // 0xa7368/0xa737a leave SECOND minus direction in D3.W; transform saves D3.
        m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(next);
        m.ram.set_w(t + field, next);
        m.residue.d[1] =
            (m.residue.d[1] & 0xffff0000) | u32::from(if level == 128 { 129 } else { level });
        if subtract && (next as i16 <= 122 || next as i16 >= 138) {
            m.ram.set_w(t + DIRECTION, direction.wrapping_neg());
        }
    }
    m.ram.set_b(m.ram.l(t + TARGET), 255);
}
