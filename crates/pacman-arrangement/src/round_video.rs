//! Round video setup (`0xa6dd0`, `0xbaad8`) and palette bank loader.
use crate::{program::Program, task, vdp};
use ncv2_core::system::{Machine, global};
/// Routine `0x873a2`: select graphics base and repeat the bank across eight slots.
pub fn bank(m: &mut Machine, value: u32, plane_b: bool) {
    m.ram
        .set_l(global(if plane_b { 56 } else { 52 }), value & 0xffff0000);
    for i in 0..8 {
        m.ram.set_w(
            global(if plane_b { 90 } else { 74 }) + 2 * i,
            ((value & 65535) / 8192) as u16,
        );
    }
}
/// Routine `0x843da`: load selected 16-colour banks into shadow/output palettes.
pub fn palettes(m: &mut Machine, p: &Program, index: u16, mask: u16, mode: u32) {
    let mut source = 0x37fc_u32.wrapping_add_signed(i32::from(index as i16) * 48);
    let mut a = 0x409018;
    let mut b = 0x406818;
    let count = mode as u16;
    let flags = mode >> 16;
    let mut remaining = count;
    if flags & 2 != 0 {
        m.ram.set_w(global(72), mask);
    }
    for i in 0..16 {
        if mask & (1 << i) != 0 {
            for j in 0..48 {
                let value = p.b(source + j);
                if flags == 0 || flags == 4 || flags == 12 {
                    m.ram.set_b(a - 24 + j, value);
                }
                if flags == 8 || flags == 12 {
                    m.ram.set_b(b - 24 + j, value);
                }
            }
            source += 48;
            if count != 0 {
                remaining -= 1;
                if remaining == 0 {
                    break;
                }
            }
        } else if count == 0 {
            source += 48;
        }
        a += 48;
        b += 48;
    }
}
/// Shared palette and graphics initialization at `0xa6de4` / `0xbaae0`.
fn common(m: &mut Machine, p: &Program, special: bool) {
    let data = m.ram.l(0x406ec4);
    let header: [u16; 7] = std::array::from_fn(|i| {
        let at = data + i as u32 * 2;
        if at < 0x100000 { p.w(at) } else { m.ram.w(at) }
    });
    bank(
        m,
        (u32::from(header[0]) << 16) | u32::from(header[1]),
        false,
    );
    bank(m, (u32::from(header[2]) << 16) | u32::from(header[3]), true);
    let mode = if special { 12 } else { 8 };
    palettes(m, p, header[4], 15, (mode << 16) | 4);
    let bank = m.ram.w(global(90)) & 3;
    // 0xa6e18/0xbab14: word bank offset, preserving the inherited high word.
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(bank << 6);
    m.ram.set_l(0x406b62, 0xa73d2 + u32::from(bank) * 64);
    let mask = p.w(if special { 0xbab5a } else { 0xa6e5c } + 2 * u32::from(bank));
    palettes(m, p, header[5], mask, (mode << 16) | 4);
    palettes(m, p, header[6], !mask & 0xfff0, (mode << 16) | 8);
    m.residue.d[1] = u32::from(!mask & 0xfff0);
}
/// Routine `0xa739c`: clear the renderer's scratch palette ranges.
pub fn clear(m: &mut Machine) {
    for (start, end) in [(0x409060, 0x409090), (0x4090c0, 0x4091e0)] {
        for at in start..end {
            m.ram.set_b(at, 0);
        }
    }
}
/// Routine `0xa6dd0`: draw the normal round's plane B and spawn its animation.
pub fn normal(m: &mut Machine, p: &Program, current: u32) -> bool {
    vdp::fill_name_plane(m, vdp::Plane::B, 255);
    selected(m, p, current, m.ram.w(0x406ee4))
}

/// Routine 0xa6dc2: render the explicitly selected one-based background index.
/// Unlike 0xa6dd0, this entry retains the previous plane contents before drawing.
pub fn selected(m: &mut Machine, p: &Program, current: u32, index: u16) -> bool {
    if (index.wrapping_sub(1) as i16) < 0 {
        return true;
    }
    common(m, p, false);
    for base in [0x409000, 0x406800, 0x406b66] {
        for i in 0..4 {
            for j in 0..3 {
                m.ram.set_b(base + 48 * i + j, 0);
            }
        }
    }
    for (field, value) in [
        (64, if m.ram.w(0x408028) == 0 { 12 } else { 8 }),
        (66, 20),
        (60, 16),
        (62, 16),
    ] {
        m.ram.set_w(global(field), value);
    }
    let round = m.ram.w(0x406ee4);
    let table = 0xa74d2 + 4 * u32::from(index.wrapping_sub(1));
    let mut source = p.l(table);
    m.ram.set_l(0x4080a2, table + 4);
    vdp::set(m, 0, 64);
    vdp::set(m, 1, 128);
    for _ in 0..32 {
        for _ in 0..38 {
            m.vdp.write(0, p.b(source));
            source += 1;
        }
        vdp::set(m, 1, 128);
        m.vdp.write(5, 0);
        let v = m.vdp.read(4).wrapping_add(1);
        m.vdp.write(4, v);
    }
    clear(m);
    m.ram.set_w(global(72), 65535);
    let Some(t) = task::spawn(
        m,
        p,
        current,
        2,
        p.l(0xa6fcc + 4 * u32::from(round)),
        0xa6fb2,
    ) else {
        return false;
    };
    m.ram.set_w(t + 120, 128);
    m.ram.set_w(t + 124, 1);
    true
}

/// Routine `0xbaad8`: special round tile renderer, including read/modify writes.
pub fn special(m: &mut Machine, p: &Program) {
    vdp::fill_name_plane(m, vdp::Plane::B, 0);
    common(m, p, true);
    m.ram.set_w(global(64), 9);
    m.ram.set_w(global(66), 20);
    vdp::set(m, 1, 0);
    let mut source = 0x407012;
    for _ in 0..38 {
        m.vdp.write(5, 0);
        m.vdp.write(4, 95);
        for row in (0..32).rev() {
            let code = m.ram.b(source);
            source += 1;
            let color = code & 7;
            m.ram.set_w(0x408086, u16::from(color));
            let routine = if code == 0 {
                0xbac9c
            } else {
                p.l(0xbac1c + u32::from((code & 248) >> 1))
            };
            tile(m, routine, source, color, row);
            let value = m.vdp.read(4).wrapping_sub(1);
            m.vdp.write(4, value);
            m.ram.set_w(0x40808a, m.ram.w(0x408086));
        }
        m.vdp.write(5, 1);
        add(m, 1, 1);
    }
    for i in 0..4 {
        let at = 0x4068c0 + 48 * i;
        m.ram.set_l(at, m.ram.l(at) & 255);
    }
    for i in 0..16 {
        m.ram.set_b(0x406b00 + i, 255);
    }
}
/// Port read/modify arithmetic used by `0xbac9e..0xbada0`.
fn add(m: &mut Machine, register: u8, delta: u8) {
    m.vdp.write(5, register);
    let value = m.vdp.read(4).wrapping_add(delta);
    m.vdp.write(4, value);
}
/// Routines `0xbac9c..0xbada0`: tile neighbourhood stamps.
fn tile(m: &mut Machine, routine: u32, source: u32, color: u8, row: u32) {
    match routine {
        0xbac9c => {}
        0xbad88 | 0xbad8e => m.vdp.write(0, 10),
        0xbad94 | 0xbada2 => {
            add(m, 0, 1);
            m.vdp.write(0, if routine == 0xbada2 { 9 } else { 8 });
            add(m, 0, 255);
            m.vdp.write(0, if routine == 0xbada2 { 9 } else { 8 });
        }
        0xbac9e => {
            if !(1..=29).contains(&row) {
                return;
            }
            if m.vdp.read(0) == 0 {
                m.vdp.write(0, color);
            }
            add(m, 0, 1);
            if m.vdp.read(0) == 0 {
                m.vdp.write(0, color);
            }
            add(m, 1, 255);
            if m.vdp.read(0) == 0 {
                m.vdp.write(0, color);
            }
            add(m, 0, 255);
            if m.vdp.read(0) == 0 {
                m.vdp.write(0, color);
            }
            add(m, 1, 1);
            m.vdp.write(5, 0);
        }
        0xbacdc => {
            if m.ram.b(source - 33) & 248 == 16 {
                let value = 9 + color;
                // MOVEQ at 0xbacec; the last ADD.W leaves value + 32.
                m.residue.d[3] = u32::from(value) + 32;
                m.vdp.write(5, 1);
                let saved = m.vdp.read(4);
                if m.ram.w(0x408028) == 0 {
                    add(m, 1, 255);
                }
                add(m, 1, 254);
                let next = m.vdp.read(0);
                add(m, 0, 1);
                m.vdp.write(0, next);
                add(m, 1, 1);
                m.vdp.write(0, value);
                add(m, 1, 1);
                m.vdp.write(0, value + 32);
                add(m, 1, 255);
                add(m, 0, 255);
                m.vdp.write(5, 1);
                m.vdp.write(0, value);
                add(m, 1, 1);
                m.vdp.write(0, value + 32);
                add(m, 1, 1);
                m.vdp.write(0, next.wrapping_sub(1));
                m.vdp.write(4, saved);
                m.vdp.write(5, 0);
            } else {
                let saved = m.vdp.read(4);
                let same = u16::from(color) == m.ram.w(0x40808a);
                let value = if same { 2 } else { 4 } + color;
                // MOVEQ at 0xbad4a/0xbad5a, then two ADD.W #32.
                m.residue.d[3] = u32::from(value) + 64;
                if (same && m.ram.w(0x408028) == 0) || (!same && m.ram.w(0x408028) != 0) {
                    add(m, 0, 1);
                }
                add(m, 1, 255);
                m.vdp.write(0, value);
                add(m, 1, 1);
                m.vdp.write(0, value + 32);
                add(m, 1, 1);
                m.vdp.write(0, value + 64);
                add(m, 1, 255);
                m.vdp.write(5, 0);
                m.vdp.write(4, saved);
            }
        }
        _ => panic!("unknown special tile routine {routine:x}"),
    }
}
