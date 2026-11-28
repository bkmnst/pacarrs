//! Ending presentation script and its timed continuations, 0xb5b74..0xb6d04.
//! Script words are fetched from ROM; task +62 is its cursor, +32 a saved
//! continuation and +40 a countdown. Presentation roles are inferred.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, global, tasks};
pub const HANDLERS: &[Native] = &[
    Native::new(0xb5b74, scene_start),
    Native::new(0xb5ce6, scene_wait),
    Native::new(0xb5d2e, fade_start),
    Native::new(0xb5d6a, fade_in),
    Native::new(0xb5da0, script),
    Native::new(0xb5ea0, clear_wait),
    Native::new(0xb61ae, finish_wait),
];
fn word(m: &mut Machine, r: usize, v: u16) {
    m.residue.d[r] = (m.residue.d[r] & 0xffff0000) | u32::from(v);
}
fn read(m: &Machine, p: &Program, a: u32) -> u8 {
    if a < 0x400000 { p.b(a) } else { m.ram.b(a) }
}
fn long(m: &Machine, p: &Program, a: u32) -> u32 {
    if a < 0x400000 { p.l(a) } else { m.ram.l(a) }
}
fn expired(m: &mut Machine, t: u32) -> bool {
    let n = m.ram.w(t + 40).wrapping_sub(1);
    m.ram.set_w(t + 40, n);
    if n != 0 {
        return false;
    }
    m.ram.set_l(t + 28, m.ram.l(t + 32));
    true
}
fn wait(m: &mut Machine, t: u32, handler: u32, delay: u16) {
    m.ram.set_l(t + 32, m.ram.l(t + 28));
    m.ram.set_l(t + 28, handler);
    m.ram.set_w(t + 40, delay);
}
fn adjust(m: &mut Machine, n: i8) {
    let v = m.vdp.read(4).wrapping_add_signed(n);
    m.vdp.write(4, v);
}
/// Routine 0xb628e: clear the 32 rows of the 16-bit name plane.
pub(crate) fn clear_plane(m: &mut Machine, tile: u16) {
    for row in (0..32).rev() {
        crate::vdp::set(m, 0, row);
        crate::vdp::set(m, 1, 128);
        for _ in 0..64 {
            m.vdp.write(0, tile as u8);
            m.vdp.write(0, (tile >> 8) as u8);
        }
    }
    m.residue.d[6] = 65535;
    m.residue.d[7] = 65535;
}
/// Routines 0xb62be/0xb6328: draw two-column/two-row glyphs, preserving D0-D1.
pub(crate) fn text(
    m: &mut Machine,
    p: &Program,
    row: u8,
    col: u8,
    colour: u16,
    mut at: u32,
    large: bool,
) {
    crate::vdp::set(m, 0, row);
    crate::vdp::set(m, 1, col);
    loop {
        let code = read(m, p, at);
        at += 1;
        if code == 191 {
            return;
        }
        if large {
            m.vdp.write(5, 0);
            adjust(m, -1);
            let base = (u16::from(code) * 4).wrapping_add(colour);
            for (i, tile) in [
                base,
                base.wrapping_add(1),
                base.wrapping_add(2),
                base.wrapping_add(3),
            ]
            .into_iter()
            .enumerate()
            {
                if i == 1 {
                    m.vdp.write(5, 1);
                    adjust(m, 1);
                }
                if i == 2 {
                    adjust(m, -1);
                    m.vdp.write(5, 0);
                    adjust(m, 1);
                }
                if i == 3 {
                    m.vdp.write(5, 1);
                    adjust(m, 1);
                }
                m.vdp.write(0, tile as u8);
                m.vdp.write(0, (tile >> 8) as u8);
            }
            adjust(m, -1);
            m.vdp.write(5, 0);
            adjust(m, -2);
        } else {
            m.vdp.write(0, code);
            if code == 188 {
                m.vdp.write(0, 159);
                m.vdp.write(0, colour as u8);
                adjust(m, 1);
                m.vdp.write(0, 43);
                m.vdp.write(0, colour as u8);
            } else {
                m.vdp.write(0, colour as u8);
                let other = if code == 156 {
                    159
                } else {
                    code.wrapping_add(32)
                };
                adjust(m, 1);
                m.vdp.write(0, other);
                m.vdp.write(0, colour as u8);
            }
            adjust(m, -1);
            m.vdp.write(5, 0);
            adjust(m, -1);
            m.vdp.write(5, 1);
        }
    }
}
/// Routines 0x841e4/0x84202: upward 16-bit glyphs, preserving D0-D2.
pub(crate) fn coloured(m: &mut Machine, p: &Program, mut at: u32, colour: u16, reset: bool) {
    if reset {
        m.vdp.write(5, 0);
        let v = m.vdp.read(4) & 95;
        m.vdp.write(4, v);
    }
    loop {
        let c = read(m, p, at);
        at += 1;
        if c == 191 {
            return;
        }
        let v = u16::from(c).wrapping_add(colour);
        m.vdp.write(0, v as u8);
        m.vdp.write(0, (v >> 8) as u8);
        adjust(m, -1);
    }
}
/// Routine 0xb5b74: initialize ending video and the surrounding objects.
pub fn scene_start(m: &mut Machine, p: &Program, t: u32) {
    if !expired(m, t) {
        return;
    }
    m.ram.set_l(0x406b00, 0);
    m.ram.set_b(0x406b04, 0);
    clear_plane(m, 191);
    for (f, v) in [
        (106, 2),
        (118, 0),
        (124, 1),
        (126, 0),
        (130, 1),
        (68, 497),
        (70, 235),
        (112, 3),
        (132, 0),
        (134, 0),
        (136, 0),
        (128, 1),
        (156, 0),
        (1206, 0),
    ] {
        m.ram.set_w(global(f), v);
    }
    m.ram.set_l(global(52), 1441792);
    m.ram.set_l(global(48), 1441792);
    for i in 0..4 {
        m.ram.set_l(global(74) + i * 4, 0);
    }
    for (index, mask, mode) in [(507, 31, 786437), (317, 224, 786435), (448, 65280, 786440)] {
        word(m, 1, mask);
        m.residue.d[2] = mode;
        crate::round_video::palettes(m, p, index, mask, mode);
    }
    let (mut source, mut a, mut b) = (0x9727, 0x4091ad, 0x4069ad);
    for _ in 0..6 {
        for _ in 0..3 {
            let v = p.b(source);
            source += 1;
            m.ram.set_b(a, v);
            a += 1;
            m.ram.set_b(b, v);
            b += 1;
        }
        a -= 6;
        b -= 6;
        source += 12;
        for _ in 0..3 {
            let v = p.b(source);
            source += 1;
            m.ram.set_b(a, v);
            a += 1;
            m.ram.set_b(b, v);
            b += 1;
        }
        source += 30;
        a += 48;
        b += 48;
    }
    clear_plane(m, 191);
    surround(m, p, t);
    for i in 0..4 {
        m.ram.set_l(0x406b00 + i * 4, 0);
    }
    wait(m, t, 0xb5ce6, 3);
}
/// Routine 0xb6c4c: allocate 32 objects distributed around eight positions.
fn surround(m: &mut Machine, p: &Program, t: u32) -> bool {
    word(m, 5, m.ram.w(0x400cb2) & 16382);
    m.residue.d[7] = 0;
    m.residue.d[6] = 0;
    m.residue.d[4] = 31;
    for _ in 0..32 {
        let Some(c) = crate::task::spawn(m, p, t, 3, 0xb6bc6, 0xb6cc6) else {
            return false;
        };
        let index = m.residue.d[5] as u16;
        let phase = (p.w(0x99a94 + u32::from(index)) % 37) * 2;
        for (f, v) in [
            (32, p.w(0xb6d06 + m.residue.d[6])),
            (36, p.w(0xb6d16 + m.residue.d[7])),
            (74, phase),
            (76, 0),
            (48, 240),
            (52, 1),
            (44, 3),
        ] {
            m.ram.set_w(c + f, v);
        }
        word(m, 5, index.wrapping_add(2) & 16382);
        let next = (m.residue.d[6] as u16).wrapping_add(2);
        word(m, 6, if next as i16 > 14 { 0 } else { next });
        if matches!(m.residue.d[6] as u16, 0 | 8) {
            let next = (m.residue.d[7] as u16).wrapping_add(2);
            word(m, 7, if next as i16 > 14 { 0 } else { next });
        }
        word(m, 4, (m.residue.d[4] as u16).wrapping_sub(1));
    }
    true
}
/// Routine 0xb5ce6: install the ordinary scroll hook after the video delay.
pub fn scene_wait(m: &mut Machine, _: &Program, t: u32) {
    if !expired(m, t) {
        return;
    }
    ordinary(m);
    m.ram.set_l(
        t + 62,
        tasks::vars::OBJECT_LIST + 4 * u32::from(m.ram.w(tasks::vars::OBJECT_COUNT)),
    );
    wait(m, t, 0xb5d2e, 2);
}
fn ordinary(m: &mut Machine) {
    for (f, v) in [(156, 0), (62, 256), (60, 0), (132, 0)] {
        m.ram.set_w(global(f), v);
    }
    m.ram.set_l(global(20), 0xb6392);
}
/// Routine 0xb5d2e: clear and start the uniform fade.
pub fn fade_start(m: &mut Machine, p: &Program, t: u32) {
    if !expired(m, t) {
        return;
    }
    m.ram.set_l(0x406b00, 0);
    m.ram.set_b(0x406b04, 0);
    clear_plane(m, 191);
    m.ram.set_w(global(44), 1);
    m.ram.set_l(t + 28, 0xb5d6a);
    m.ram.set_l(t + 120, 0);
    fade_in(m, p, t);
}
/// Routine 0xb5d6a: increase all five fade words until exactly 0x80808080.
pub fn fade_in(m: &mut Machine, p: &Program, t: u32) {
    let value = m.ram.l(t + 120).wrapping_add(0x04040404);
    m.ram.set_l(t + 120, value);
    for i in 0..5 {
        m.ram.set_l(0x406b00 + i * 4, value);
    }
    if value == 0x80808080 {
        m.ram.set_l(t + 62, 0xb678a);
        m.ram.set_l(t + 28, 0xb5da0);
        script(m, p, t);
    }
}
/// Routine 0xb5ea0: restore the script continuation after clearing the plane.
pub fn clear_wait(m: &mut Machine, _: &Program, t: u32) {
    if !expired(m, t) {
        return;
    }
    m.ram.set_l(0x406b00, 0);
    m.ram.set_w(0x406b04, 0);
    clear_plane(m, 191);
}
/// Routine 0xb61ae: restore the continuation and record completion.
pub fn finish_wait(m: &mut Machine, p: &Program, t: u32) {
    if expired(m, t) {
        finish(m, p);
    }
}
/// Routine 0xb5da0: execute the ROM's ending presentation commands.
pub fn script(m: &mut Machine, p: &Program, t: u32) {
    loop {
        let at = m.ram.l(t + 62);
        let op = long(m, p, at);
        let cursor = at + 4;
        match op as u16 {
            0 | 4 | 16 => {
                let a = long(m, p, cursor);
                let b = long(m, p, cursor + 4);
                let c = long(m, p, cursor + 8);
                let data = long(m, p, cursor + 12);
                m.residue.d[1] = b;
                m.residue.d[2] = c;
                m.ram.set_l(t + 62, cursor + 16);
                if op as u16 == 16 {
                    crate::vdp::set(m, 0, a as u8);
                    crate::vdp::set(m, 1, b as u8);
                    coloured(m, p, data, c as u16, true);
                } else {
                    text(m, p, a as u8, b as u8, c as u16, data, op as u16 == 4);
                }
            }
            20 => {
                m.ram.set_l(t + 62, cursor);
                word(m, 1, 15);
                m.residue.d[2] = 786436;
                crate::round_video::palettes(m, p, 384, 15, 786436);
                for a in [0x409000, 0x406800] {
                    m.ram.set_w(a, 0);
                    m.ram.set_b(a + 2, 0);
                }
                m.ram.set_l(global(52), 950272);
                clear_plane(m, 255);
            }
            12 => {
                ordinary(m);
                m.ram.set_l(t + 62, cursor);
                wait(m, t, 0xb5ea0, 2);
                return;
            }
            8 | 24 => {
                m.ram.set_w(t + 70, u16::from(op as u16 == 24));
                m.ram.set_l(global(20), 0xb63fc);
                m.ram.set_w(global(132), 1);
                m.ram.set_w(global(156), 1);
                m.ram.set_l(t + 66, long(m, p, cursor));
                m.ram.set_l(t + 62, cursor + 4);
                m.ram.set_l(0x406b00, 0x80808080);
                m.ram.set_w(0x406b04, 0x8080);
                m.ram.set_w(global(112), 2);
                for f in [158, 162] {
                    m.ram.set_l(global(f), 0);
                }
                for f in [166, 168] {
                    m.ram.set_w(global(f), 512);
                }
                for f in [170, 172, 174, 176, 178, 180] {
                    m.ram.set_w(global(f), 0);
                }
                m.ram.set_w(t + 120, 1664);
                m.ram.set_w(t + 122, 1);
                m.ram.set_w(t + 124, 16);
                m.ram.set_l(t + 28, 0xb5f58);
                crate::high_region::affine_converge(m, p, t);
                return;
            }
            28 => {
                tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
                m.ram.set_w(global(156), 0);
                m.ram.set_w(global(44), 0);
                for i in 0..4 {
                    m.ram.set_l(0x406b00 + i * 4, 0);
                }
                m.ram.set_l(global(20), 0);
                wait(m, t, 0xb61ae, 3);
                return;
            }
            _ => panic!("unknown ending script command {op:x} at {at:x}"),
        }
    }
}
/// Routine 0x980fc: queue completion statistics, including its D0/D1 quirk.
fn finish(m: &mut Machine, p: &Program) {
    m.residue.d[1] = 1;
    m.residue.d[2] = 9;
    let first = m.ram.b(0x406eec) != 0;
    let second = m.ram.b(0x406eed) != 0;
    let count = u16::from(first) + u16::from(second);
    word(m, 3, count);
    m.residue.d[4] = (m.residue.d[4] & 0xffffff00) | if second { 255 } else { 0 };
    ncv2_core::system::stats::record_counter(m, p.bytes(0, 0x100000), 0, 1, 9, count);
    if first {
        ncv2_core::system::stats::record_end(m, p.bytes(0, 0x100000), 0, 1);
    }
    if second {
        ncv2_core::system::stats::record_end(m, p.bytes(0, 0x100000), 1, 1);
    }
    m.ram.set_w(0x406ee2, 396);
    m.ram.set_w(global(214), 0);
    m.ram.set_w(global(216), 0);
}
