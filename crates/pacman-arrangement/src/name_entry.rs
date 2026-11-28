//! Pac-Man name entry (0x4055c..0x41568), exclusive to Pac-Man in the
//! six-variant survey. Task +54 is state, +58 repeat timer, +60 letter
//! index, +62..+70 layout/player parameters, +74 selected character,
//! +76 time remaining and +78..+80 the three entered character indices.
use crate::program::Program;
use ncv2_core::system::{Machine, global, tasks};
const STATE: u32 = 54;
const TIMER: u32 = 58;
const LETTER: u32 = 60;
const CHARACTER: u32 = 74;
const PARENT: u32 = 12;
const HANDLER: u32 = 28;
pub const HANDLERS: &[crate::Native] = &[
    crate::Native::new(0x4055c, screen),
    crate::Native::new(0x40da0, player),
    crate::Native::new(0x40cfc, fade),
    crate::Native::new(0x41178, cursor),
    crate::Native::new(0x41302, palette_animation),
];
/// Routine 0x344c: remove a task, retaining the original fault.
fn kill(m: &mut Machine, t: u32) {
    if tasks::kill(&mut m.ram, t).is_err() {
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x344c });
    }
}
/// Routine 0x34a2: remove descendants, retaining the original fault.
fn descendants(m: &mut Machine, p: &Program, t: u32) -> bool {
    if tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).is_err() {
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x34a2 });
        false
    } else {
        true
    }
}
/// Routine 0x3350 and caller install: allocate a child.
fn spawn(m: &mut Machine, t: u32, kind: u16, handler: u32) -> Option<u32> {
    let c = tasks::spawn(&mut m.ram, t, kind)?;
    m.ram.set_l(c + HANDLER, handler);
    Some(c)
}
/// Routine 0x40cfc: fade 768 palette bytes and signal completion.
pub fn fade(m: &mut Machine, _: &Program, t: u32) {
    if m.ram.w(t + STATE) == 0 {
        m.ram.set_w(t + 62, 16384);
        m.ram.set_w(t + STATE, 1);
    }
    let factor = m.ram.w(t + 62).wrapping_sub(128);
    let factor = if (factor as i16) < 0 { 0 } else { factor };
    m.ram.set_w(t + 62, factor);
    let scale = u32::from(factor >> 6);
    for i in 0..384 {
        let high = u32::from(m.ram.b(0x406800 + 2 * i)) * scale;
        let low = u32::from(m.ram.b(0x406801 + 2 * i)) * scale;
        m.ram.set_w(
            0x409000 + 2 * i,
            ((high as u16) & 0xff00) | ((low as u16) >> 8),
        );
        if i == 383 {
            m.residue.d[1] = low >> 8;
        }
    }
    m.residue.d[2] = (m.residue.d[2] & 0xffff0000) | scale;
    m.residue.d[7] = (m.residue.d[7] & 0xffff0000) | 65535;
    m.ram.set_w(global(72), 65535);
    if factor == 0 {
        m.ram.set_w(global(44), 0);
        m.ram.set_w(m.ram.l(t + PARENT) + 76, 1);
        kill(m, t);
    }
}
/// Routine 0x41178: animated cursor sprite.
pub fn cursor(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(t + STATE) == 0 {
        for (f, v) in [
            (32, 32),
            (36, 497u16.wrapping_sub(m.ram.w(t + 62).wrapping_shl(3))),
            (44, 1),
            (48, 16),
            (50, m.ram.w(t + 64).wrapping_add(8)),
            (52, 1),
            (STATE, 1),
        ] {
            m.ram.set_w(t + f, v);
        }
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(m.ram.w(t + 62).wrapping_shl(3));
    }
    let clock = m.ram.w(t + LETTER);
    m.ram.set_b(t + 47, p.b(0x411ce + u32::from(clock >> 2)));
    m.ram.set_w(t + LETTER, clock.wrapping_add(1) & 15);
}
/// Routine 0x41302: mirror six colours, then rotate shadow palette entries.
pub fn palette_animation(m: &mut Machine, _: &Program, t: u32) {
    if m.ram.w(t + STATE) == 0 {
        for base in [0x406860, 0x4068c0] {
            for i in 0..6 {
                for byte in 0..3 {
                    m.ram
                        .set_b(base + 18 - 3 * i + byte, m.ram.b(base + 21 + 3 * i + byte));
                }
            }
            for i in 0..48 {
                m.ram.set_b(base + 0x2800 + i, m.ram.b(base + i));
            }
        }
        m.ram.set_w(global(72), 65535);
        m.ram.set_w(t + STATE, 1);
        return;
    }
    let timer = m.ram.w(t + TIMER);
    m.ram.set_w(t + TIMER, timer.wrapping_sub(1));
    if timer == 0 {
        for base in [0x406863, 0x4068c3] {
            let first = [m.ram.b(base), m.ram.b(base + 1), m.ram.b(base + 2)];
            for i in 0..33 {
                m.ram.set_b(base + i, m.ram.b(base + 3 + i));
            }
            for (i, value) in first.into_iter().enumerate() {
                m.ram.set_b(base + 33 + i as u32, value);
            }
            for (reg, value) in [(1, first[1]), (2, first[2])] {
                m.residue.d[reg] = (m.residue.d[reg] & 0xffffff00) | u32::from(value);
            }
        }
        m.ram.set_w(t + TIMER, 3);
    }
}
/// Routine 0x146b4: queue a sound while preserving caller registers.
fn sound(m: &mut Machine, p: &Program, code: u16) {
    if code != 16650 && m.ram.w(global(182)) != 0 && m.ram.w(global(240)) == 0 {
        return;
    }
    let channel = u32::from(p.b(0x1481e + u32::from(code & 1023)));
    m.ram.set_w(global(864) + channel * 2, code);
}
/// Routine 0x40f54: draw the small selected character, preserving registers.
fn small_character(m: &mut Machine, p: &Program, t: u32, colour: u16) {
    let row = 27u16.wrapping_sub(m.ram.w(t + LETTER).wrapping_add(m.ram.w(t + 62)));
    let col = m.ram.w(t + 64) | 128;
    let tile = p
        .b(0x40fb6 + u32::from(m.ram.w(t + CHARACTER)))
        .wrapping_add(64);
    position(m, row, col);
    for value in [
        tile,
        (colour << 4) as u8,
        tile.wrapping_add(32),
        (colour << 4) as u8,
    ] {
        m.vdp.write(0, value);
    }
}
/// Routine 0x4103a: draw the large selected character and retain register residue.
fn large_character(m: &mut Machine, p: &Program, t: u32, colour: u16) {
    let mut row = 27u16.wrapping_sub(
        m.ram
            .w(t + LETTER)
            .wrapping_mul(2)
            .wrapping_add(m.ram.w(t + 66)),
    );
    let col = m.ram.w(t + 68) | 128;
    let original = m.ram.w(t + CHARACTER);
    let index = (original & 0xff00) | u16::from(p.b(0x410be + u32::from(original)));
    let mut tile = index.wrapping_shl(2).wrapping_add(766) | (colour.rotate_right(4) & 0xf000);
    position(m, row, col);
    write_tile(m, tile);
    tile = (tile & 0xff00) | u16::from((tile as u8).wrapping_add(1));
    write_tile(m, tile);
    row = row.wrapping_sub(1);
    tile = tile.wrapping_sub(3);
    position(m, row, col);
    write_tile(m, tile);
    tile = (tile & 0xff00) | u16::from((tile as u8).wrapping_add(1));
    write_tile(m, tile);
    for (reg, value) in [(1, col), (2, tile), (3, colour.rotate_right(4) & 0xf000)] {
        m.residue.d[reg] = (m.residue.d[reg] & 0xffff0000) | u32::from(value);
    }
}
/// VDP setup used at 0x40f84 and 0x4107c.
fn position(m: &mut Machine, row: u16, col: u16) {
    m.vdp.write(5, 0xc0);
    m.vdp.write(4, row as u8);
    m.vdp.write(4, col as u8);
}
/// Paired byte/word writes to the eight-bit VDP data port.
fn write_tile(m: &mut Machine, tile: u16) {
    m.vdp.write(0, tile as u8);
    m.vdp.write(0, (tile >> 8) as u8);
}
/// Routine 0x40f22: confirm the selected character.
fn confirm(m: &mut Machine, p: &Program, t: u32) {
    let colour = m.ram.w(t + 72);
    small_character(m, p, t, colour);
    large_character(m, p, t, colour);
    sound(m, p, 0x4000 | 268);
    let index = m.ram.w(t + LETTER);
    let character = m.ram.w(t + CHARACTER);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(character);
    m.ram.set_b(t + 78 + u32::from(index), character as u8);
}
/// Routine 0x40da0: handle one player's initials and copy them to ranking RAM.
pub fn player(m: &mut Machine, p: &Program, t: u32) {
    match m.ram.w(t + STATE) {
        0 => {
            let colour = if m.ram.w(t + 70) == 0 { 2 } else { 4 };
            m.ram.set_w(t + 72, colour);
            m.ram.set_w(t + CHARACTER, 10);
            let d1 = m.ram.w(t + 64);
            let d2 = m.ram.w(t + 70);
            m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(d1);
            m.residue.d[2] = (m.residue.d[2] & 0xffff0000) | u32::from(d2);
            if let Some(c) = spawn(m, t, 3, 0x41178) {
                m.ram.set_w(c + 62, d1);
                m.ram.set_w(c + 64, d2);
            }
            for i in 0..3 {
                m.ram.set_b(t + 78 + i, 39);
            }
            m.ram.set_w(t + 76, 1800);
            m.ram.set_w(t + STATE, 1);
        }
        1 => {
            let input = global(if m.ram.w(t + 70) == 0 { 36 } else { 38 });
            let remaining = m.ram.w(t + 76).wrapping_sub(1);
            m.ram.set_w(t + 76, remaining);
            if (remaining as i16) < 0 {
                confirm(m, p, t);
                m.ram.set_w(t + STATE, 2);
                return;
            }
            if m.ram.b(input) & 3 == 0 {
                m.ram.set_w(t + TIMER, 0);
                if (m.ram.w(m.ram.l(t + PARENT) + 78) as i16) < 0 {
                    confirm(m, p, t);
                    m.ram.set_w(t + STATE, 2);
                    return;
                }
            }
            let timer = m.ram.w(t + TIMER).wrapping_sub(1);
            m.ram.set_w(t + TIMER, timer);
            if (timer as i16) < 0 {
                for bit in 0..2 {
                    if m.ram.b(input) & (1 << bit) != 0 {
                        sound(m, p, 0x4000 | 267);
                        let old = m.ram.w(t + CHARACTER);
                        let next = if bit == 0 {
                            if old.wrapping_add(1) >= 40 {
                                0
                            } else {
                                old + 1
                            }
                        } else if old == 0 {
                            39
                        } else {
                            old - 1
                        };
                        m.ram.set_w(t + CHARACTER, next);
                        m.ram.set_w(t + TIMER, 15);
                        m.ram.set_w(m.ram.l(t + PARENT) + 78, 300);
                    }
                }
                if (m.ram.w(t + TIMER) as i16) < 0 {
                    m.ram.set_w(t + TIMER, 0);
                }
            }
            let colour = if remaining & 2 == 0 {
                5
            } else {
                m.ram.w(t + 72)
            };
            small_character(m, p, t, colour);
            large_character(m, p, t, colour);
            if m.ram.b(input + 1) & 16 != 0 {
                confirm(m, p, t);
                m.ram.set_w(m.ram.l(t + PARENT) + 78, 300);
                let letter = m.ram.w(t + LETTER).wrapping_add(1);
                m.ram.set_w(t + LETTER, letter);
                if letter == 3 {
                    m.ram.set_w(t + STATE, 2);
                }
            }
        }
        2 => {
            let target = m.ram.l(if m.ram.w(t + 70) == 0 {
                0x407008
            } else {
                0x40700c
            });
            for i in 0..3 {
                m.ram
                    .set_b(target + i, p.b(0x41012 + u32::from(m.ram.b(t + 78 + i))));
            }
            m.residue.d[7] = 0;
            if descendants(m, p, t) {
                kill(m, t);
            }
        }
        _ => {}
    }
}

/// Routine 0x411d2: draw a two-tile ROM string, preserving data registers.
fn text(m: &mut Machine, p: &Program, x: u16, y: u16, colour: u16, mut at: u32, large: bool) {
    let mut row = 27u16.wrapping_sub(x);
    let col = y | 128;
    loop {
        let character = p.b(at);
        at += 1;
        if character == 255 {
            break;
        }
        if large {
            let tile = (if character == 32 {
                1520
            } else {
                u16::from(character.wrapping_sub(65)) * 4 + 834
            }) | (colour.rotate_right(4) & 0xf000);
            position(m, row, col);
            write_tile(m, tile);
            write_tile(m, tile.wrapping_add(1));
            row = row.wrapping_sub(1);
            position(m, row, col);
            write_tile(m, tile.wrapping_sub(2));
            write_tile(m, tile.wrapping_sub(1));
            row = row.wrapping_sub(1);
        } else {
            let tile = match character {
                32 => 159,
                0..65 => character.wrapping_add(16),
                65..87 => character.wrapping_add(9),
                _ => character.wrapping_add(41),
            };
            let tile = u16::from(tile) | (colour.rotate_right(4) & 0xf000);
            position(m, row, col);
            write_tile(m, tile);
            write_tile(
                m,
                (tile & 0xff00) | u16::from((tile as u8).wrapping_add(32)),
            );
            row = row.wrapping_sub(1);
        }
    }
}
/// Routine 0x13cde: draw the word-coded ROM title with row/skip markers.
fn word_text(m: &mut Machine, p: &Program, x: u16, mut y: u16, mut at: u32) {
    let start = 27u16.wrapping_sub(x);
    let mut row = start;
    loop {
        let tile = p.w(at);
        at += 2;
        match tile {
            65535 => break,
            65534 => {
                row = start;
                y = y.wrapping_add(1);
            }
            65533 => row = row.wrapping_sub(1),
            _ => {
                position(m, row, y);
                write_tile(m, tile);
                row = row.wrapping_sub(1);
            }
        }
    }
}
/// Routine 0x410e6 using 0xb1b30: convert RAM glyphs and draw them.
fn ram_text(
    m: &mut Machine,
    p: &Program,
    t: u32,
    count: u16,
    coordinates: (u16, u16),
    colour: u16,
    source: u32,
) {
    let (x, y) = coordinates;
    for i in 0..u32::from(count) {
        m.ram.set_b(
            t + 80 + i,
            p.b(0xb1b3a + u32::from(m.ram.b(source + i) & 127)),
        );
    }
    m.ram.set_b(t + 80 + u32::from(count), 255);
    let mut row = 27u16.wrapping_sub(x);
    for i in 0..u32::from(count) {
        let tile = m.ram.b(t + 80 + i);
        if tile == 255 {
            break;
        }
        let tile = u16::from(tile) | (colour.rotate_right(4) & 0xf000);
        position(m, row, y | 128);
        write_tile(m, tile);
        write_tile(
            m,
            (tile & 0xff00) | u16::from((tile as u8).wrapping_add(32)),
        );
        row = row.wrapping_sub(1);
    }
}
/// Routine 0xb1798: ranking-screen video and palette setup (inferred).
fn setup(m: &mut Machine, p: &Program) {
    m.ram.set_l(0x406b00, 0);
    m.ram.set_b(0x406b04, 0);
    for row in (0..32).rev() {
        m.vdp.write(5, 0);
        m.vdp.write(4, row);
        m.vdp.write(5, 1);
        m.vdp.write(4, 128);
        for _ in 0..64 {
            write_tile(m, 191);
        }
    }
    for (f, v) in [
        (106, 2),
        (118, 0),
        (124, 1),
        (126, 0),
        (130, 1),
        (68, 497),
        (70, 235),
        (112, 0),
        (132, 0),
        (134, 0),
        (136, 0),
        (128, 1),
        (156, 0),
        (1206, 0),
    ] {
        m.ram.set_w(global(f), v);
    }
    m.ram.set_l(global(52), 0x160000);
    m.ram.set_l(global(48), 0x160000);
    for i in 0..4 {
        m.ram.set_l(global(74) + i * 4, 0);
    }
    for (index, mask, mode) in [
        (507, 31, 0xc0005),
        (317, 224, 0xc0003),
        (448, 65280, 0xc0008),
    ] {
        crate::round_video::palettes(m, p, index, mask, mode);
    }
    for i in 0..4 {
        m.ram.set_l(0x406b00 + i * 4, 0);
    }
    m.ram.set_w(global(72), 65535);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | 65280;
    m.residue.d[2] = 0xc0008;
    m.residue.d[6] = 65535;
    m.residue.d[7] = 65535;
}
/// Routine 0xb6c4c: allocate the thirty-two background objects needed here.
fn background(m: &mut Machine, p: &Program, t: u32) {
    let mut random = m.ram.w(global(1202)) & 16382;
    let mut column = 0;
    let mut row = 0;
    for iteration in 0..32 {
        m.residue.d[4] = 31 - iteration;
        m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(random);
        m.residue.d[6] = column;
        m.residue.d[7] = row;
        let Some(c) = spawn(m, t, 3, 0xb6bc6) else {
            crate::task::overflow(m, p, t);
            return;
        };
        for (f, v) in [
            (32, p.w(0xb6d06 + column)),
            (36, p.w(0xb6d16 + row)),
            (74, (p.w(0x99a94 + u32::from(random)) % 37) * 2),
            (76, 0),
            (48, 240),
            (52, 1),
            (44, 3),
        ] {
            m.ram.set_w(c + f, v);
        }
        for i in 0..8 {
            m.ram.set_b(c + 20 + i, p.b(0xb6cc6 + i));
        }
        random = random.wrapping_add(2) & 16382;
        column += 2;
        if column > 14 {
            column = 0;
        }
        if column == 0 || column == 8 {
            row += 2;
            if row > 14 {
                row = 0;
            }
        }
    }
    m.residue.d[4] = 65535;
    m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(random);
    m.residue.d[6] = column;
    m.residue.d[7] = row;
}
/// Routine 0x40d74: create one player's name editor.
fn editor(m: &mut Machine, t: u32, layout: [u16; 5]) {
    for (reg, value) in (1..=5).zip(layout) {
        m.residue.d[reg] = (m.residue.d[reg] & 0xffff0000) | u32::from(value);
    }
    if let Some(c) = spawn(m, t, 2, 0x40da0) {
        for (f, v) in [62, 64, 66, 68, 70].into_iter().zip(layout) {
            m.ram.set_w(c + f, v);
        }
    }
}
/// Routine 0x4055c: name-entry screen controller and ranking layout.
pub fn screen(m: &mut Machine, p: &Program, t: u32) {
    for base in [0x406860, 0x4068c0] {
        for i in 0..48 {
            m.ram.set_b(base + 0x2800 + i, m.ram.b(base + i));
        }
    }
    m.ram.set_w(global(72), m.ram.w(global(72)) | 20);
    match m.ram.w(t + STATE) {
        0 => {
            m.ram.set_w(global(44), 0);
            m.ram.set_w(t + STATE, 1);
        }
        1 => {
            setup(m, p);
            background(m, p, t);
            for i in 0..8 {
                m.ram.set_w(global(74 + 2 * i), 0);
                m.ram.set_w(global(90 + 2 * i), 0);
            }
            for (f, v) in [
                (72, 65535),
                (46, 0),
                (106, 2),
                (108, 0),
                (112, 0),
                (116, 0),
                (114, 0),
                (118, 0),
                (120, 0),
                (122, 0),
                (128, 1),
                (130, 0),
                (134, 0),
                (136, 0),
                (156, 0),
                (60, 0),
                (62, 0),
                (132, 1),
                (44, 0),
            ] {
                m.ram.set_w(global(f), v);
            }
            m.ram.set_w(t + STATE, 2);
        }
        2 => {
            m.vdp.write(5, 0xc0);
            m.vdp.write(4, 0);
            m.vdp.write(4, 128);
            for _ in 0..2048 {
                write_tile(m, 159);
            }
            spawn(m, t, 2, 0x41302);
            m.ram.set_w(t + STATE, 3);
        }
        3 => {
            let ranks = [m.ram.w(0x407004), m.ram.w(0x407006)];
            let both = ranks[0] != 0 && ranks[1] != 0;
            text(m, p, 1, if both { 1 } else { 2 }, 13, 0x41596, true);
            if both {
                m.ram.set_w(t + 68, ranks[0] - 1);
                m.ram.set_w(t + 70, ranks[1] - 1);
                m.ram
                    .set_w(t + 74, if ranks.contains(&1) { 393 } else { 394 });
                for (x, y, c, a) in [
                    (4, 16, 1, 0x41603),
                    (2, 24, 0, 0x41618),
                    (4, 5, 2, 0x41631),
                    (18, 5, 4, 0x41638),
                ] {
                    text(m, p, x, y, c, a, false);
                }
            } else {
                let player = if ranks[0] != 0 { 0 } else { 1 };
                let rank = ranks[player] - 1;
                m.ram.set_w(t + 64, (player + 1) as u16);
                m.ram.set_w(t + 66, if player == 0 { 2 } else { 4 });
                m.ram.set_w(t + 62, rank);
                m.ram.set_w(t + 74, if rank == 0 { 393 } else { 394 });
                text(m, p, 8, 6, 1, p.l(0x41576 + u32::from(rank) * 4), false);
                for (x, y, c, a) in [
                    (5, 9, m.ram.w(t + 66), 0x415f8),
                    (4, 13, 1, 0x41603),
                    (2, 20, 0, 0x41618),
                ] {
                    text(m, p, x, y, c, a, false);
                }
                let source = global(u32::from(p.w(0x41582 + 2 * u32::from(rank))));
                ram_text(m, p, t, 8, (15, 9), m.ram.w(t + 66), source);
            }
            sound(m, p, 0x4000 | m.ram.w(t + 74));
            for rank in 0..3u16 {
                let y = if both { 27 + 3 * rank } else { 23 + 4 * rank };
                let colour = if both {
                    if m.ram.w(t + 68) == rank {
                        2
                    } else if m.ram.w(t + 70) == rank {
                        4
                    } else {
                        5
                    }
                } else if m.ram.w(t + 62) == rank {
                    m.ram.w(t + 66)
                } else {
                    5
                };
                if colour == 5 {
                    let offset = match rank {
                        0 => 318,
                        1 => 560,
                        _ => 574,
                    };
                    ram_text(m, p, t, 3, (17, y), colour, global(offset));
                }
                text(m, p, 3, y, colour, 0x415a4 + u32::from(rank) * 4, false);
                let offset = match rank {
                    0 => 310,
                    1 => 552,
                    _ => 566,
                };
                ram_text(m, p, t, 8, (7, y), colour, global(offset));
                ram_text(m, p, t, 3, (22, y), colour, global(offset + 11));
                m.residue.d[7] = (m.residue.d[7] & 0xffff0000) | u32::from(colour);
            }
            if both {
                for player in 0..2 {
                    let rank = m.ram.w(t + 68 + player * 2);
                    let x = 3 + 14 * player;
                    let colour = 2 + 2 * player;
                    text(
                        m,
                        p,
                        x as u16,
                        8,
                        1,
                        p.l(0x4156a + u32::from(rank) * 4),
                        false,
                    );
                    let source = global(u32::from(p.w(0x41582 + 2 * u32::from(rank))));
                    ram_text(
                        m,
                        p,
                        t,
                        8,
                        (5 + 14 * player as u16, 12),
                        colour as u16,
                        source,
                    );
                    text(
                        m,
                        p,
                        1 + 14 * player as u16,
                        12,
                        colour as u16,
                        0x415f2,
                        false,
                    );
                    word_text(m, p, 4 + 14 * player as u16, 21, 0x41588);
                }
                m.ram.set_w(t + 72, m.ram.w(t + 16));
                for player in 0..2 {
                    let rank = m.ram.w(t + 68 + player * 2);
                    editor(
                        m,
                        t,
                        [17, 27 + 3 * rank, 4 + 14 * player as u16, 19, player as u16],
                    );
                }
                m.residue.d[2] = u32::from(m.ram.w(t + 70)) * 3;
                m.residue.d[2] =
                    (m.residue.d[2] & 0xffff0000) | u32::from(27 + 3 * m.ram.w(t + 70));
            } else {
                word_text(m, p, 11, 18, 0x41588);
                m.ram.set_w(t + 72, m.ram.w(t + 16));
                editor(
                    m,
                    t,
                    [17, 23 + 4 * m.ram.w(t + 62), 11, 16, m.ram.w(t + 64) - 1],
                );
            }
            m.ram.set_w(global(44), 1);
            m.ram.set_w(t + 78, 300);
            m.ram.set_w(t + STATE, 4);
        }
        4 => {
            m.ram.set_w(t + 78, m.ram.w(t + 78).wrapping_sub(1));
            if m.ram.w(t + 72) == m.ram.w(t + 16) {
                m.ram.set_w(t + TIMER, 20);
                m.ram.set_w(t + STATE, 5);
            }
        }
        5 => {
            let timer = m.ram.w(t + TIMER);
            m.ram.set_w(t + TIMER, timer.wrapping_sub(1));
            if timer == 0 {
                if m.ram.w(0x4004fc) == m.ram.w(0x4004fe) {
                    m.ram.set_w(0x400500, (-522i16) as u16);
                    m.ram.set_w(0x400502, 15388);
                    m.ram.set_l(0x4004fc, 256);
                }
                sound(m, p, 0x2000 | m.ram.w(t + 74));
                spawn(m, t, 2, 0x40cfc);
                m.ram.set_w(global(178), 256);
                m.ram.set_w(t + STATE, 6);
            }
        }
        6 => {
            for (f, v) in [(72, 65535), (156, 1), (174, 2304), (176, 1792), (180, 0)] {
                m.ram.set_w(global(f), v);
            }
            m.ram
                .set_w(global(178), m.ram.w(global(178)).wrapping_add(1));
            ncv2_core::system::angles::transform(m, p.bytes(0, 0x100000));
            if m.ram.w(t + 76) != 0 && descendants(m, p, t) {
                kill(m, t);
            }
        }
        _ => {}
    }
}
