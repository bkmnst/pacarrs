//! Round data expansion and initialization (`0x9ddc6`, inferred).
use crate::{Native, program::Program, task, vdp};
use ncv2_core::system::{Machine, global};
/// Round number.
const ROUND: u32 = 0x406ee4;
pub const HANDLERS: &[Native] = &[Native::new(0x9ddc6, init), Native::new(0x9e1e4, screen)];

/// Routine `0x971bc`: expand paired value/count streams into the maze buffer.
pub fn expand(machine: &mut Machine, p: &Program, source: u32, mut dest: u32) {
    let mut values = source + 2;
    let mut left = p.w(source) as i16;
    let mut counts = values.wrapping_add_signed(i32::from(left));
    let end = dest + 1216;
    loop {
        left = left.wrapping_sub(1);
        if left < 0 {
            break;
        }
        if dest >= end {
            vdp::set(machine, 1, 10);
            vdp::set(machine, 0, 26);
            vdp::write_tiles_up(
                machine,
                (0x9720e..).map(|a| p.b(a)).take_while(|&b| b != vdp::END),
            );
        }
        let value = p.b(values);
        values += 1;
        let first = p.b(counts);
        counts += 1;
        let mut count = u16::from(first & 0x3f);
        if first & 128 != 0 {
            count = (count << 8) | u16::from(p.b(counts));
            counts += 1;
        }
        machine.ram.set_b(dest, value);
        dest += 1;
        if first & 64 == 0 {
            for _ in 0..count {
                machine.ram.set_b(dest, value);
                dest += 1;
            }
        } else {
            for _ in 0..count {
                machine.ram.set_b(dest, p.b(values));
                dest += 1;
                values += 1;
                left = left.wrapping_sub(1);
            }
        }
    }
}

/// Routine `0x9e8c6`: turn the maze's object codes into six-byte records.
pub fn objects(machine: &mut Machine, p: &Program) {
    let r = &mut machine.ram;
    for i in 0..250 {
        r.set_l(0x407a4c + 6 * i, 0x80000000);
    }
    let mut count = 0u16;
    for i in 0..1152u32 {
        let code = r.b(0x4074d2 + i);
        if code == 255 {
            r.set_b(0x4074d2 + i, 0);
            continue;
        }
        let record = 0x407a4c + 6 * u32::from(count);
        let low = code & 31;
        let high = code & 224;
        // The special comparison is retained although masking makes 176 unreachable.
        let bytes = if high == 176 {
            [
                low & 3,
                (low & 3) | high,
                ((low & !3) << 3) | (i / 32) as u8,
                0,
                (31 - i % 32) as u8,
                0,
            ]
        } else {
            [low, code, (31 - i % 32) as u8, 0, (i / 32) as u8, 0]
        };
        for (j, b) in bytes.into_iter().enumerate() {
            r.set_b(record + j as u32, b);
        }
        count = count.wrapping_add(1);
        if count > 250 {
            vdp::set(machine, 1, 12);
            vdp::set(machine, 0, 29);
            vdp::write_tiles_up(
                machine,
                (0x9e980..).map(|a| p.b(a)).take_while(|&b| b != vdp::END),
            );
            machine.halt = Some(ncv2_core::system::Halt::DiagnosticLoop { address: 0x9e990 });
            return;
        }
        r.set_b(0x4074d2 + i, count as u8);
    }
    r.set_w(0x407a48, count);
    r.set_w(0x407a4a, count);
    r.set_w(0x406fe4, count - count / 3);
    r.set_w(0x406fe6, count / 3);
}

/// Routine `0x9ddc6`: load the round descriptors and defer to screen setup.
pub fn init(machine: &mut Machine, p: &Program, current: u32) {
    let r = &mut machine.ram;
    let timer = r.w(current + 40).wrapping_sub(1);
    r.set_w(current + 40, timer);
    if timer != 0 {
        return;
    }
    r.set_l(current + 28, r.l(current + 32));
    for at in [0x406e66, global(4)] {
        r.set_w(at, r.w(at) & 0xfff0);
    }
    let round = r.w(ROUND);
    r.set_w(
        0x406eee,
        (((round << 8) | (round & 255)) ^ 0xabcd).rotate_right(3),
    );
    r.set_w(0x406f7c, 0x0101);
    r.set_w(0x406f82, 0);
    r.set_w(0x406f7e, if (round as i16) <= 2 { 0xf0f0 } else { 0x0cb4 });
    if round >= 1 {
        r.set_w(
            0x406f98,
            if round == 1 {
                0x1e3c
            } else if round == 2 {
                0x0232
            } else {
                0x020a
            },
        );
    }
    machine.residue.d[1] = u32::from(round) * 300;
    let limit = 7200u16.wrapping_sub(round.wrapping_mul(300));
    r.set_w(0x406fdc, if (limit as i16) > 3600 { limit } else { 3600 });
    if let Some(t) = task::spawn(machine, p, current, 2, 0x88384, 0x88368) {
        machine.ram.set_w(t + 124, 4);
    }
    let mut table = p.l(0x9f3b4 + 4 * u32::from(round));
    expand(machine, p, p.l(table), 0x407012);
    table += 4;
    let data = p.l(table);
    table += 4;
    machine.ram.set_l(0x406ea8, data);
    machine.ram.set_w(
        0x406f92,
        p.w(data + 18).wrapping_add(machine.ram.w(0x406ffc)),
    );
    machine.ram.set_w(0x406f90, 0);
    expand(machine, p, p.l(table), 0x4074d2);
    table += 4;
    objects(machine, p);
    if machine.halt.is_some() {
        return;
    }
    let Some(t) = task::spawn(machine, p, current, 2, 0x96786, 0x9df2c) else {
        return;
    };
    machine.ram.set_l(0x406eac, t);
    let r = &mut machine.ram;
    r.set_l(0x4079c2, 0);
    r.set_w(0x4079c6, 65535);
    let mut data = p.l(table);
    table += 4;
    loop {
        let command = p.w(data);
        data += 2;
        if command & 32768 != 0 {
            break;
        }
        if command > 16 {
            return;
        }
        if command < 16 {
            let slot = u32::from(command / 4);
            let dest = 0x407992 + 12 * slot;
            for j in 0..6 {
                let mut value = p.w(data);
                data += 2;
                if j == 1 || j == 4 {
                    value = value.wrapping_neg();
                }
                r.set_w(dest + 2 * j, value);
            }
            r.set_l(0x4079c2, r.l(0x4079c2) | (1 << (8 * slot)));
        } else {
            let index = r.w(0x4079c6).wrapping_add(1);
            r.set_w(0x4079c6, index);
            for (j, base) in [0x4079c8, 0x4079e8, 0x407a08, 0x407a28]
                .into_iter()
                .enumerate()
            {
                let mut value = p.w(data);
                data += 2;
                if j == 1 {
                    value = value.wrapping_neg();
                }
                r.set_w(base + 2 * u32::from(index), value);
            }
        }
    }
    let mut data = p.l(table);
    table += 4;
    for dest in [0x408028, 0x406ef2] {
        r.set_w(dest, p.w(data));
        data += 2;
    }
    r.set_l(0x406ea4, data);
    data += 12;
    for dest in [
        0x406f4c, 0x406f4e, 0x406f50, 0x406f52, 0x406f56, 0x406f58, 0x406f5a, 0x406f5c, 0x406f5e,
        0x406f60, 0x406f62, 0x406f84, 0x406f86, 0x406f9a,
    ] {
        r.set_w(dest, p.w(data));
        data += 2;
    }
    r.set_w(0x406f54, ((u32::from(r.w(0x406f4c)) * 19) >> 4) as u16);
    for dest in (0x406f56..=0x406f60).step_by(2) {
        r.set_w(dest, r.w(dest).wrapping_add(r.w(0x406ffa)));
    }
    let bits = r.w(0x406f9a);
    let count = (0..4).filter(|i| bits >> (4 * i) & 15 != 0).count() as u16;
    r.set_w(0x406f46, count + u16::from(count != 0));
    for dest in [0x406f64, 0x406f68, 0x406f6c, 0x406f70] {
        r.set_l(dest, p.l(data));
        data += 4;
    }
    for dest in [0x406ee6, 0x406fe2] {
        r.set_w(dest, p.w(data));
        data += 2;
    }
    r.set_l(0x406fee, u32::from(p.w(data)) << 4);
    data += 2;
    for dest in [0x406fea, 0x406fec] {
        r.set_w(dest, p.w(data));
        data += 2;
    }
    r.set_l(0x406ec4, p.l(table));
    let difficulty = if r.w(global(182)) != 0 {
        1
    } else {
        r.w(global(258))
    };
    let base = p.l(0x9e1d0 + 4 * u32::from(difficulty));
    let offset = if round == 1 {
        0
    } else if (round as i16) < 5 {
        16
    } else if (round as i16) < 21 {
        32
    } else {
        48
    };
    r.set_w(0x406f8a, p.w(base + offset));
    r.set_b(0x406f89, 0);
    r.set_l(0x406f8c, base + offset + 2);
    r.set_w(0x406f96, p.w(0x9f3ac + (offset >> 3)));
    r.set_l(current + 28, 0x9e1e4);
    // 0x9de96 MULU clears the upper D1 word; the nibble scan leaves
    // the highest selection nibble. D7 receives the difficulty table base.
    machine.residue.d[1] = u32::from(bits >> 12);
    machine.residue.d[7] = base;
}

/// Routine `0x8750a`: draw the prompt, or create the demo label objects.
pub fn prompt(m: &mut Machine, p: &Program, current: u32) {
    m.ram.set_w(global(44), 1);
    if m.ram.w(global(182)) == 0 {
        vdp::set(m, 1, 36);
        vdp::set(m, 0, 29);
        vdp::write_tiles_up(
            m,
            (0x874c0..).map(|a| p.b(a)).take_while(|&b| b != vdp::END),
        );
        vdp::set(m, 1, 37);
        vdp::set(m, 0, 29);
        vdp::write_tiles_up(
            m,
            (0x874dd..).map(|a| p.b(a)).take_while(|&b| b != vdp::END),
        );
        prompt_symbols(m, p);
        return;
    }
    for i in 0..8 {
        let Some(t) = task::spawn(m, p, current, 3, 0x87d18, 0x8757e) else {
            return;
        };
        let r = &mut m.ram;
        r.set_b(t + 47, p.b(0x874fa + 2 * i));
        r.set_b(t + 33, p.b(0x874fb + 2 * i));
        for (field, value) in [(36, (-152i16) as u16), (40, 0), (42, 4), (52, 1), (50, 0)] {
            r.set_w(t + field, value);
        }
        r.set_b(t + 79, ((8 - i) & 7) as u8);
        r.set_b(t + 78, 0);
    }
}
/// Routine `0x9e1e4`: construct the round's live objects and start the delay.
pub fn screen(m: &mut Machine, p: &Program, current: u32) {
    let descriptor = m.ram.l(0x406ec4);
    if p.l(descriptor + 4) == 991232 {
        crate::round_video::special(m, p);
    } else if !crate::round_video::normal(m, p, current) {
        return;
    }
    prompt(m, p, current);
    let r = &mut m.ram;
    r.set_w(global(72), 65535);
    r.set_w(global(44), 1);
    r.set_w(0x406ee2, 65535);
    for i in 0..768 {
        r.set_b(0x406b66 + i, r.b(0x406800 + i));
    }
    let groups = r.l(0x406b62);
    r.set_l(0x406eda, 4221696 + u32::from(p.b(groups + 2)));
    for i in 0..8 {
        r.set_w(
            0x406eb4 + 2 * i,
            (p.b(groups + i) as i8 as i16 as u16).wrapping_mul(48),
        );
    }
    r.set_l(
        0x406ed6,
        4220928u32.wrapping_add(u32::from(r.w(0x406eb8).wrapping_add(27))),
    );
    m.residue.d[5] = 0;
    m.residue.d[4] = 0;
    let mut flags = r.l(0x4079c2);
    m.residue.d[7] = flags;
    let mut slot = 0u32;
    loop {
        if flags & 15 != 0 {
            let data = 0x407992 + 12 * slot;
            for reverse in [false, true] {
                let Some(t) = task::spawn(
                    m,
                    p,
                    current,
                    3,
                    0xaf576,
                    if reverse { 0x9e3d8 } else { 0x9e336 },
                ) else {
                    return;
                };
                let r = &mut m.ram;
                let from = if reverse { 6 } else { 0 };
                let to = 6 - from;
                for (field, value) in [
                    (32, r.w(data + from)),
                    (36, r.w(data + from + 2)),
                    (40, 16),
                    (42, 20),
                    (52, 1),
                    (46, p.w(0x9e8b4 + 2 * slot)),
                    (44, 2),
                    (66, r.w(data + to)),
                    (68, r.w(data + to + 2)),
                    (70, r.w(data + to + 4)),
                ] {
                    r.set_w(t + field, value);
                }
                r.set_b(t + 51, p.b(groups + u32::from(p.w(0x9e8be + 2 * slot))));
                r.set_l(t + 124, 0x9e8b4 + 2 * slot);
                r.set_b(t + 78, 4);
                let x = (r.w(t + 36) & 511).wrapping_sub(212);
                r.set_w(t + 48, (x & 0xff00) | u16::from((x as u8).wrapping_add(1)));
                r.set_b(t + 79, ((slot * 8) & 15) as u8);
                r.set_b(t + 26, (slot + 1) as u8);
            }
        }
        m.residue.d[4] = (m.residue.d[4] & 0xffff0000) | ((m.residue.d[4] + 8) & 15);
        m.residue.d[5] =
            (m.residue.d[5] & 0xffff0000) | u32::from((m.residue.d[5] as u16).wrapping_add(2));
        flags >>= 8;
        m.residue.d[7] = flags;
        slot += 1;
        if flags == 0 {
            break;
        }
    }
    let count = m.ram.w(0x4079c6) as i16;
    if count >= 0 {
        m.residue.d[5] = u32::from(p.b(groups + 2) as i8 as i16 as u16);
    }
    for index in 0..=count {
        let offset = 2 * index as u32;
        let y = m.ram.w(0x4079c8 + offset);
        let x = m.ram.w(0x4079e8 + offset);
        let kind = m.ram.b(0x407a29 + offset);
        m.ram.set_w(0x40802a, y);
        m.ram.set_w(0x40802c, x);
        let color = p.b(groups + 2) as i8 as i16 as u16;
        let adjust = (p.b(0x9e6d4 + u32::from(kind)) as i8 as i16 as u16).wrapping_sub(16);
        for (i, base) in [(-7i16) as u16, 1, 8, 16].into_iter().enumerate() {
            if let Some(t) = optional_spawn(
                m,
                p,
                current,
                3,
                0x9f218,
                [0x9e4b6, 0x9e52c, 0x9e5a2, 0x9e618][i],
            ) {
                let r = &mut m.ram;
                for (field, value) in [
                    (32, y),
                    (36, x),
                    (50, color),
                    (44, 0),
                    (48, 0),
                    (40, base.wrapping_add(adjust)),
                    (42, 10),
                    (52, 1),
                    (46, 53 + i as u16),
                ] {
                    r.set_w(t + field, value);
                }
                r.set_b(t + 78, [4, 2, 1, 3][i]);
            }
        }
        if let Some(t) = optional_spawn(m, p, current, 3, 0x9f182, 0x9e6b8) {
            let r = &mut m.ram;
            for (field, value) in [
                (32, y),
                (36, x),
                (50, color),
                (44, 2),
                (48, 254),
                (52, 1),
                (76, 168),
            ] {
                r.set_w(t + field, value);
            }
            let offset = x.wrapping_neg() & 0xfff8;
            let address = (i32::from(offset as i16) as u32 & 0xffff0000)
                | u32::from((offset << 2).wrapping_add(y >> 3));
            r.set_l(t + 66, address.wrapping_add(4222994));
            r.set_b(t + 64, kind);
            r.set_b(t + 47, p.b(0x9e6d0 + u32::from(kind)));
            r.set_b(t + 41, p.b(0x9e6d4 + u32::from(kind)));
            let v = p.b(0x9e6d8 + u32::from(kind));
            r.set_b(t + 72, v);
            r.set_b(t + 43, v.wrapping_add(16));
        }
    }
    if task::spawn(m, p, current, 2, 0x9e9ca, 0x9e704).is_none() {
        return;
    }
    let r = &mut m.ram;
    for i in 0..16 {
        r.set_b(0x406b00 + i, 0);
        r.set_b(0x406b10 + i, 1);
    }
    if r.w(global(182)) == 0 {
        for i in [0, 1, 3] {
            r.set_b(0x406b00 + i, 255);
            r.set_b(0x406b10 + i, 128);
        }
    }
    for at in [0x406ee2, current + 48, 0x406ef0, current + 58] {
        r.set_w(at, 0);
    }
    r.set_w(current + 56, 65535);
    r.set_l(current + 32, r.l(current + 28));
    r.set_l(current + 28, 0x9e79a);
    r.set_w(current + 40, 24);
    m.residue.d[7] = 65535;
}

/// Routine `0x87600`: round-specific prompt symbols and `0x877a4` stamps.
fn prompt_symbols(m: &mut Machine, p: &Program) {
    let round = m.ram.w(ROUND);
    for (x, codes) in if (round as i16) > 2 {
        [(36, [95, 94]), (37, [127, 126])]
    } else {
        [(36, [112, 114]), (37, [113, 115])]
    } {
        vdp::set(m, 0, 145);
        vdp::set(m, 1, x);
        for code in codes {
            m.vdp.write(0, code);
        }
    }
    let mut bits = m.ram.w(0x406ee6);
    let mut y = 9u8;
    while bits & 7 != 0 {
        let code = p.b(0x87712 + u32::from(bits & 7));
        vdp::set(m, 0, y);
        vdp::set(m, 1, 36);
        m.vdp.write(0, code);
        let value = m.vdp.read(4).wrapping_add(1);
        m.vdp.write(4, value);
        m.vdp.write(0, code.wrapping_add(1));
        let value = m.vdp.read(4).wrapping_sub(1);
        m.vdp.write(4, value);
        m.vdp.write(5, 0);
        let value = m.vdp.read(4).wrapping_add(1);
        m.vdp.write(4, value);
        m.vdp.write(0, code.wrapping_add(2));
        m.vdp.write(5, 1);
        let value = m.vdp.read(4).wrapping_add(1);
        m.vdp.write(4, value);
        m.vdp.write(0, code.wrapping_add(3));
        bits >>= 4;
        y += 2;
    }
    if round == 23 {
        for (x, text) in [(36, 0x8774e), (37, 0x87792)] {
            vdp::set(m, 1, x);
            vdp::set(m, 0, 22);
            vdp::write_tiles_up(m, (text..).map(|a| p.b(a)).take_while(|&b| b != vdp::END));
        }
    }
}

/// Routine `0x3350` at `0x9e450..0x9e62e`: optional objects skip overflow.
fn optional_spawn(
    m: &mut Machine,
    p: &Program,
    parent: u32,
    kind: u16,
    handler: u32,
    name: u32,
) -> Option<u32> {
    let t = ncv2_core::system::tasks::spawn(&mut m.ram, parent, kind)?;
    m.ram.set_l(t + 28, handler);
    for i in 0..8 {
        m.ram.set_b(t + 20 + i, p.b(name + i));
    }
    Some(t)
}
