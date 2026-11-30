//! Ending scene setup, scripted strips and result headers, 0xb30fa..0xb4fdc.
//! Roles inferred. +32 saves the handler, +40 is a delay, +62 a ROM cursor.
use crate::{Native, program::Program};
use ncv2_core::system::{Halt, Machine, global, tasks};
pub const HANDLERS: &[Native] = &[
    Native::new(0xb30fa, begin),
    Native::new(0xb3134, video_start),
    Native::new(0xb32a2, raster_start),
    Native::new(0xb3342, fade),
    Native::new(0xb33b4, script),
    Native::new(0xb4066, header_first),
    Native::new(0xb4296, wait_first),
    Native::new(0xb42bc, header_second),
    Native::new(0xb44ce, wait_second),
    Native::new(0xb44f4, header_third),
    Native::new(0xb475a, wait_third),
    Native::new(0xb4780, header_total),
    Native::new(0xb495a, finish),
    Native::new(0xb50a0, result_winner),
    Native::new(0xb50be, result_draw),
    Native::new(0xb50dc, result_loser),
    Native::new(0xb50f8, crate::high_region::parked),
];
fn word(m: &mut Machine, r: usize, v: u16) {
    m.residue.d[r] = (m.residue.d[r] & 0xffff0000) | u32::from(v);
}
fn long(m: &Machine, p: &Program, a: u32) -> u32 {
    if a < 0x400000 { p.l(a) } else { m.ram.l(a) }
}
fn wait(m: &mut Machine, t: u32, handler: u32, delay: u16) {
    m.ram.set_l(t + 32, m.ram.l(t + 28));
    m.ram.set_l(t + 28, handler);
    m.ram.set_w(t + 40, delay);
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
fn palettes(m: &mut Machine, p: &Program, index: u16, mask: u16, mode: u32) {
    word(m, 1, mask);
    m.residue.d[2] = mode;
    crate::round_video::palettes(m, p, index, mask, mode);
}
/// Routine 0xb30fa: set the initial fade bytes and defer video setup.
pub fn begin(m: &mut Machine, _: &Program, t: u32) {
    m.ram.set_l(0x406b00, 0x80000080);
    for i in 1..4 {
        m.ram.set_l(0x406b00 + i * 4, 0);
    }
    m.ram.set_w(global(44), 0);
    wait(m, t, 0xb3134, 1);
}
/// Routines 0xb35e4/0xb3614: clear each 32-by-32 name plane.
fn clear(m: &mut Machine, tile: u8, plane_b: bool) {
    for row in (0..32).rev() {
        crate::vdp::set(m, 0, row | if plane_b { 64 } else { 0 });
        for col in (0..32).rev() {
            crate::vdp::set(m, 1, col);
            m.vdp.write(0, tile);
            m.vdp.write(0, if plane_b { 112 } else { 128 });
        }
    }
    if plane_b {
        m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | 64;
    }
    m.residue.d[6] = 65535;
    m.residue.d[7] = 65535;
}
/// Routine 0xb3134: configure the ending video and create falling objects.
pub fn video_start(m: &mut Machine, p: &Program, t: u32) {
    if !expired(m, t) {
        return;
    }
    clear(m, 191, false);
    clear(m, 0, true);
    for (f, v) in [
        (106, 1),
        (118, 0),
        (124, 1),
        (126, 0),
        (128, 1),
        (130, 0),
        (68, 497),
        (70, 235),
        (60, 0),
        (62, 0),
        (64, 0),
        (66, 0),
        (112, 0),
        (132, 0),
        (134, 0),
        (136, 0),
        (156, 0),
    ] {
        m.ram.set_w(global(f), v);
    }
    m.ram.set_l(global(52), 1441792);
    m.ram.set_l(global(48), 524288);
    m.ram.set_l(global(56), 16384);
    for i in 0..4 {
        m.ram.set_l(global(74) + i * 4, 0);
        m.ram.set_l(global(90) + i * 4, 131074);
    }
    m.ram.set_l(0x406b62, 0xa7412);
    for (index, mask, mode) in [
        (507, 31, 786437),
        (317, 224, 786435),
        (448, 65280, 786440),
        (315, 96, 786434),
    ] {
        palettes(m, p, index, mask, mode);
    }
    for i in 0..7 {
        for j in 0..3 {
            m.ram
                .set_b(0x40682d + i * 48 + j, m.ram.b(0x40681e + i * 48 + j));
        }
    }
    for i in 0..4 {
        m.ram.set_l(0x406b00 + i * 4, 0);
    }
    falling(m, p, t);
    wait(m, t, 0xb32a2, 2);
}
/// Routine 0xb380e: twelve ROM-described objects and their raster hook.
fn falling(m: &mut Machine, p: &Program, t: u32) {
    m.residue.d[7] = 11;
    for i in 0..12 {
        let Some(c) = crate::task::spawn(m, p, t, 2, 0xb3994, 0xb3856) else {
            return;
        };
        for (j, f) in [32, 36, 46, 50].into_iter().enumerate() {
            m.ram.set_w(c + f, p.w(0xb392c + i * 8 + j as u32 * 2));
        }
        m.ram.set_w(c + 76, 12);
        m.ram.set_w(c + 74, 0);
        word(m, 7, (m.residue.d[7] as u16).wrapping_sub(1));
    }
    m.ram.set_l(global(20), 0xb3886);
    m.ram.set_w(global(114), 7);
    m.ram.set_w(global(116), 0);
}
/// Routine 0xb32a2: clear the planes and spawn the raster-offset task.
pub fn raster_start(m: &mut Machine, p: &Program, t: u32) {
    if !expired(m, t) {
        return;
    }
    clear(m, 191, false);
    clear(m, 0, true);
    m.ram.set_l(t + 28, 0xb3342);
    m.ram.set_l(t + 120, 0);
    if let Some(c) = tasks::spawn(&mut m.ram, t, 2) {
        m.ram.set_l(c + 28, 0xb38f8);
        for i in 0..5 {
            m.ram.set_l(0x408064 + i * 4, 0);
        }
        m.ram.set_l(c + 20, p.l(0xb3316));
        m.ram.set_l(c + 24, p.l(0xb331a));
    }
    crate::ghost_sprite::sound(m, p, 409, 0);
}
/// Routine 0xb3342: move the five raster words during the fade.
pub fn fade(m: &mut Machine, p: &Program, t: u32) {
    for (a, delta) in [
        (0x40808e, -38913i32),
        (0x408092, -32768),
        (0x408096, 22528),
        (0x40809a, -22528),
        (0x40809e, 32768),
    ] {
        m.ram.set_l(a, m.ram.l(a).wrapping_add_signed(delta));
    }
    m.ram.set_w(global(44), 1);
    let v = m.ram.l(t + 120).wrapping_add(0x04040404);
    m.ram.set_l(t + 120, v);
    for i in 0..4 {
        m.ram.set_l(0x406b00 + i * 4, v);
    }
    if v >= 0x80808080 {
        m.ram.set_w(t + 74, 0);
        m.ram.set_l(t + 28, 0xb33b4);
        m.ram.set_l(t + 62, 0xb3d14);
        script(m, p, t);
    }
}
/// Routine 0xb33b4: consume scene commands until a wait or result display.
pub fn script(m: &mut Machine, p: &Program, t: u32) {
    loop {
        let at = m.ram.l(t + 62);
        let op = long(m, p, at);
        let mut cursor = at + 4;
        // Allocation overflow in 0xb3a52 returns with A0 at its error
        // text. The next command then faults on an odd table lookup.
        if op as u16 & 1 != 0 {
            m.halt = Some(Halt::CpuFault { address: 0xb33ba });
            return;
        }
        match op as u16 {
            0 | 4 | 8 | 28 => {
                let ghost = matches!(op as u16, 0 | 4);
                let handler = if ghost { 0xb3732 } else { 0xb364a };
                if let Some(c) = tasks::spawn(&mut m.ram, t, 3) {
                    m.ram.set_l(c + 28, handler);
                    let row = long(m, p, cursor) as u16;
                    cursor += 4;
                    let col = long(m, p, cursor) as u16;
                    cursor += 4;
                    let tile = long(m, p, cursor) as u16;
                    cursor += 4;
                    let stream = long(m, p, cursor);
                    cursor += 4;
                    for (f, v) in [
                        (66, row),
                        (32, 0),
                        (68, col),
                        (36, col.wrapping_mul(8).wrapping_add(22).wrapping_neg()),
                        (80, tile),
                        (64, 771),
                        (58, if ghost { 512 } else { 768 }),
                        (52, 1),
                        (42, 8),
                    ] {
                        m.ram.set_w(c + f, v);
                    }
                    m.ram.set_l(c + 120, stream);
                    if ghost {
                        let colour = long(m, p, cursor) as u16;
                        cursor += 4;
                        m.ram.set_w(c + 50, colour);
                        if colour == 14 {
                            m.ram.set_b(c + 54, 1);
                        }
                        m.ram.set_l(c + 20, p.l(0xb345a));
                        m.ram.set_l(c + 24, p.l(0xb345e));
                        let kind = long(m, p, cursor) as u16;
                        cursor += 4;
                        m.ram.set_w(c + 20, kind);
                        m.ram.set_w(c + 44, if kind as i16 > 28 { 2 } else { 1 });
                        m.ram.set_w(c + 40, if kind as i16 > 28 { 16 } else { 8 });
                    } else {
                        m.ram.set_w(c + 50, if op as u16 == 28 { 9 } else { 8 });
                        m.ram.set_w(c + 44, 1);
                        m.ram.set_w(c + 40, 8);
                        let name = if op as u16 == 28 { 0xb359c } else { 0xb350e };
                        m.ram.set_l(c + 20, p.l(name));
                        m.ram.set_l(c + 24, p.l(name + 4));
                    }
                }
                m.ram.set_l(t + 62, cursor);
            }
            12 | 16 => {
                let success = rise(m, p, t);
                m.ram.set_l(t + 62, if success { cursor } else { 0x8426c });
            }
            20 => {
                let delay = long(m, p, cursor) as u16;
                cursor += 4;
                m.ram.set_w(t + 40, delay);
                m.ram.set_l(t + 62, cursor);
                m.ram.set_l(t + 28, 0xb35ce);
                crate::high_region::scroll_wait(m, p, t);
                return;
            }
            24 => {
                letters(m, p, t);
                return;
            }
            _ => {
                let target = p.l(0xb33c0u32.wrapping_add_signed(i32::from(op as u16 as i16)));
                if target & 1 != 0 {
                    m.halt = Some(Halt::CpuFault { address: 0xb33be });
                    return;
                }
                panic!("invalid scene script target {target:x} at {at:x}")
            }
        }
    }
}
/// Routine 0xb3a52: create the player and four rising ghosts.
fn rise(m: &mut Machine, p: &Program, t: u32) -> bool {
    for i in 0..5 {
        let name = [0xb3aaa, 0xb3b22, 0xb3ba0, 0xb3c1e, 0xb3c9c][i];
        let Some(c) = crate::task::spawn(m, p, t, 3, if i == 0 { 0xb3cb8 } else { 0xb3ce0 }, name)
        else {
            return false;
        };
        for (f, v) in [
            (
                32,
                if i == 0 {
                    255
                } else {
                    288 + (i as u16 - 1) * 20
                },
            ),
            (36, (-280i16) as u16),
            (40, 8),
            (52, 1),
            (64, 257),
            (50, if i == 0 { 8 } else { 9 + i as u16 }),
            (44, 1),
        ] {
            m.ram.set_w(c + f, v);
        }
        if i > 0 {
            m.ram.set_w(c + 124, (-280i16) as u16);
            m.ram.set_w(c + 58, 270 + i as u16 * 2);
            m.ram.set_w(c + 20, (i as u16 - 1) * 4);
        }
    }
    true
}
/// Routine 0xb3fd0: allocate seven result-caption letters.
fn letters(m: &mut Machine, p: &Program, t: u32) {
    m.residue.d[7] = 6;
    word(m, 2, 16);
    let mut source = 0xb3fb4;
    for i in 0..7 {
        if let Some(c) = tasks::spawn(&mut m.ram, t, 3) {
            m.ram.set_l(c + 28, 0xb5124);
            m.ram.set_l(c + 20, p.l(0xb4046));
            m.ram.set_l(c + 24, p.l(0xb404a));
            m.ram.set_w(c + 66, p.w(source));
            m.ram.set_w(c + 46, p.w(source + 2));
            source += 4;
            for (f, v) in [
                (32, 0),
                (36, (-32i16) as u16),
                (50, 3),
                (44, 1),
                (40, 8),
                (52, 1),
                (58, 256),
                (60, m.residue.d[2] as u16),
                (74, 6 - i),
            ] {
                m.ram.set_w(c + f, v);
            }
            m.ram.set_b(c + 43, p.b(0xb516c + u32::from(6 - i)));
        }
        word(m, 2, (m.residue.d[2] as u16).wrapping_add(8));
        word(m, 7, (m.residue.d[7] as u16).wrapping_sub(1));
    }
    m.ram.set_l(t + 28, 0xb4066);
    m.ram.set_w(t + 40, 60);
    header_first(m, p, t);
}
/// Routine 0xb4066: draw the first result heading and its player rows.
pub fn header_first(m: &mut Machine, p: &Program, t: u32) {
    header(m, p, t, 0)
}
/// Routine 0xb42bc: draw the second result heading and its player rows.
pub fn header_second(m: &mut Machine, p: &Program, t: u32) {
    header(m, p, t, 1)
}
/// Routine 0xb44f4: draw the third result heading and its player rows.
pub fn header_third(m: &mut Machine, p: &Program, t: u32) {
    header(m, p, t, 2)
}
/// Routine 0xb4780: draw the total heading and its player rows.
pub fn header_total(m: &mut Machine, p: &Program, t: u32) {
    header(m, p, t, 3)
}
fn header(m: &mut Machine, p: &Program, t: u32, kind: usize) {
    if kind == 0 {
        let old = m.ram.w(t + 40);
        m.ram.set_w(t + 40, old.wrapping_sub(1));
        if old as i16 > 1 {
            return;
        }
        m.ram.set_l(global(48), 1441792);
    } else if !expired(m, t) {
        return;
    }
    let (row, col, colour, caption) = [
        (18, 4, 16, 0xb6743),
        (19, 11, 0, 0xb674b),
        (22, 18, 96, 0xb6755),
        (16, 25, 80, 0xb6764),
    ][kind];
    word(m, 1, col);
    word(m, 2, colour);
    crate::high_ending_script::text(m, p, row as u8, col as u8, colour, caption, false);
    let items: &[(u8, u8, u32)] = match kind {
        0 => &[(17, 5, 0xb50fa), (11, 5, 0xb50ff)],
        1 => &[(18, 12, 0xb5104), (10, 12, 0xb50ff)],
        2 => &[(21, 19, 0xb510b), (15, 19, 0xb5110), (8, 19, 0xb50ff)],
        _ => &[(15, 26, 0xb5116)],
    };
    let tag = [4096, 0, 24576, 20480][kind];
    for &(row, col, text) in items {
        crate::vdp::set(m, 1, col);
        crate::vdp::set(m, 0, row);
        crate::high_ending_script::coloured(m, p, text, tag, false);
    }
    if kind == 0 {
        palettes(m, p, 307, 8192, 786433);
        m.ram.set_b(0x406b0d, 255);
    }
    if kind == 2 {
        palettes(m, p, 257, 4096, 786433);
        m.ram.set_b(0x406b0c, 255);
    }
    spawn_rows(m, p, t, kind);
    let handler = [0xb4296, 0xb44ce, 0xb475a, 0xb495a][kind];
    m.ram.set_l(t + 28, handler);
    match kind {
        0 => wait_first(m, p, t),
        1 => wait_second(m, p, t),
        2 => wait_third(m, p, t),
        _ => finish(m, p, t),
    }
}
/// Routines 0xb411a/0xb4352/0xb45de/0xb47de: one or two player result rows.
fn spawn_rows(m: &mut Machine, p: &Program, t: u32, kind: usize) {
    m.ram.set_w(0x408078, 0);
    let mode = m.ram.w(0x406eec);
    let indices: &[usize] = if mode == 257 {
        &[0, 1]
    } else if m.ram.b(0x406eec) != 0 {
        &[0]
    } else {
        &[1]
    };
    for &player in indices {
        let branch = if mode == 257 { 2 + player } else { player };
        let names = [
            [0xb417e, 0xb41d6, 0xb422e, 0xb4282],
            [0xb43b6, 0xb440e, 0xb4466, 0xb44ba],
            [0xb4642, 0xb469a, 0xb46f2, 0xb4746],
            [0xb4842, 0xb489a, 0xb48f2, 0xb4946],
        ];
        let Some(c) = tasks::spawn(&mut m.ram, t, 2) else {
            continue;
        };
        m.ram
            .set_l(c + 28, [0xb51c8, 0xb549e, 0xb572a, 0xb59dc][kind]);
        m.ram.set_w(
            c + 66,
            if mode == 257 {
                if player == 0 { 4 } else { 18 }
            } else {
                11
            },
        );
        m.ram.set_w(c + 68, [7, 14, 21, 27][kind]);
        m.ram.set_w(c + 46, if player == 0 { 256 } else { 1 });
        m.ram.set_b(c + 54, player as u8);
        m.ram.set_l(c + 120, m.ram.l(0x406e70 + player as u32 * 4));
        let name = names[kind][branch];
        m.ram.set_l(c + 20, p.l(name));
        m.ram.set_l(c + 24, p.l(name + 4));
    }
}
/// Routine 0xb4296: await the first result rows.
pub fn wait_first(m: &mut Machine, _: &Program, t: u32) {
    row_wait(m, t, 0xb42bc, 24)
}
/// Routine 0xb44ce: await the second result rows.
pub fn wait_second(m: &mut Machine, _: &Program, t: u32) {
    row_wait(m, t, 0xb44f4, 24)
}
/// Routine 0xb475a: await the third result rows.
pub fn wait_third(m: &mut Machine, _: &Program, t: u32) {
    row_wait(m, t, 0xb4780, 36)
}
fn row_wait(m: &mut Machine, t: u32, next: u32, delay: u16) {
    if m.ram.w(0x408078) == m.ram.w(0x406eec) {
        wait(m, t, next, delay);
    }
}
/// Routine 0xb495a: compare two-player scores, create the result sprites,
/// and enter the existing ending fade countdown.
pub fn finish(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(0x408078) != m.ram.w(0x406eec) {
        return;
    }
    if m.ram.w(0x406eec) == 257 {
        palettes(m, p, 496, 49664, 786435);
        for a in [0x406b09, 0x406b0e, 0x406b0f] {
            m.ram.set_b(a, 255);
        }
        let first = m.ram.l(m.ram.l(0x406e70) + 50);
        let second = m.ram.l(m.ram.l(0x406e74) + 50);
        m.residue.d[1] = second;
        if first == second {
            for i in 0..2 {
                if !result_sprite(
                    m,
                    p,
                    t,
                    ResultSprite {
                        handler: 0xb50be,
                        name: [0xb4d80, 0xb4dec][i],
                        code: 108 + i as u16,
                        colour: 15,
                        y: 126,
                        x: -342,
                        offset: if i == 0 { -6 } else { 26 },
                    },
                ) {
                    return;
                }
            }
        } else {
            let first_wins = (first as i32) > (second as i32);
            let names = if first_wins {
                [0xb4a18, 0xb4a84, 0xb4af0, 0xb4b5c]
            } else {
                [0xb4bcc, 0xb4c38, 0xb4ca4, 0xb4d10]
            };
            for (i, name) in names.into_iter().enumerate() {
                let winner = i < 2;
                let y = if first_wins == winner { 64 } else { 192 };
                if !result_sprite(
                    m,
                    p,
                    t,
                    ResultSprite {
                        handler: if winner { 0xb50a0 } else { 0xb50dc },
                        name,
                        code: 76 + i as u16,
                        colour: if winner { 9 } else { 14 },
                        y,
                        x: if first_wins { -352 } else { -342 },
                        offset: if i % 2 == 0 { -6 } else { 26 },
                    },
                ) {
                    return;
                }
            }
        }
        for (stage, a) in [0x406f2a, 0x406f2c].into_iter().enumerate() {
            let n = u32::from(m.ram.w(a));
            m.residue.d[7] = ((n % 10) << 16) | (n / 10);
            let tens = (n / 10) as u16;
            let Some(c) = tasks::spawn(&mut m.ram, t, 3) else {
                crate::task::overflow(m, p, t);
                return;
            };
            number(
                m,
                c,
                if tens == 0 { 255 } else { 192 + tens },
                if stage == 0 { 94 } else { 139 },
                if stage == 1 && tens == 0 { 0 } else { 8 },
            );
            m.residue.d[7] = m.residue.d[7].rotate_left(16);
            let Some(c) = tasks::spawn(&mut m.ram, t, 3) else {
                crate::task::overflow(m, p, t);
                return;
            };
            number(
                m,
                c,
                (m.residue.d[7] as u16).wrapping_add(192),
                if stage == 0 {
                    110
                } else if m.ram.w(a) as i16 > 9 {
                    155
                } else {
                    139
                },
                8,
            );
            if stage == 0 {
                let Some(c) = tasks::spawn(&mut m.ram, t, 3) else {
                    crate::task::overflow(m, p, t);
                    return;
                };
                number(m, c, 237, 124, 8);
            }
        }
    }
    m.ram.set_l(t + 28, 0xb4fdc);
    m.ram.set_w(t + 40, 240);
    crate::high_region::ending_fade_wait(m, p, t);
}
struct ResultSprite {
    handler: u32,
    name: u32,
    code: u16,
    colour: u16,
    y: u16,
    x: i16,
    offset: i16,
}
fn result_sprite(m: &mut Machine, p: &Program, t: u32, spec: ResultSprite) -> bool {
    let ResultSprite {
        handler,
        name,
        code,
        colour,
        y,
        x,
        offset,
    } = spec;
    let Some(c) = crate::task::spawn(m, p, t, 3, handler, name) else {
        return false;
    };
    for (f, v) in [
        (46, code),
        (50, colour),
        (32, y),
        (36, x as u16),
        (40, offset as u16),
        (42, 16),
        (52, 1),
        (44, 2),
    ] {
        m.ram.set_w(c + f, v);
    }
    true
}
fn number(m: &mut Machine, c: u32, code: u16, y: u16, visible: u16) {
    m.ram.set_l(c + 28, 0xb50f8);
    for (f, v) in [
        (46, code),
        (40, 8),
        (42, 8),
        (52, visible),
        (44, 1),
        (32, y),
        (36, (-256i16) as u16),
        (50, 6),
    ] {
        m.ram.set_w(c + f, v);
    }
}

/// Routine 0xb50a0: slide the winning result words into their final position.
pub fn result_winner(m: &mut Machine, _: &Program, t: u32) {
    result_arrive(m, t, 3, -272, 0x99948);
}
/// Routine 0xb50be: slide the tied result words into their final position.
pub fn result_draw(m: &mut Machine, _: &Program, t: u32) {
    result_arrive(m, t, 2, -288, 0x99948);
}
/// Routine 0xb50dc: slide the losing result words into place, then hold them.
pub fn result_loser(m: &mut Machine, _: &Program, t: u32) {
    result_arrive(m, t, 1, -272, 0xb50f8);
}
fn result_arrive(m: &mut Machine, t: u32, step: u16, target: i16, next: u32) {
    const X: u32 = 36;
    let x = m.ram.w(t + X).wrapping_add(step);
    m.ram.set_w(t + X, x);
    if x as i16 >= target {
        m.ram.set_w(t + X, target as u16);
        m.ram.set_l(t + 28, next);
    }
}
