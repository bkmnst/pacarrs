//! Two-player round comparison scene, 0x987d2..0x99456 (roles inferred).
//! The controller tallies shared counters, reveals a winner and resumes the
//! normal round/ending continuation. All strings, animation and map data are ROM data.
use crate::{Native, program::Program, task, vdp};
use ncv2_core::system::{Machine, global, tasks};
pub mod actor;
use actor::create;
const HANDLER: u32 = 28;
const SAVED: u32 = 32;
const TIMER: u32 = 40;
const SKIPPED: u32 = 60;
const VALUE: u32 = 120;
const SECOND: u32 = 124;
const DELAY: u32 = 126;
const SCROLL: u32 = global(64);
const PALETTE_LEVELS: u32 = 0x406b04;
const SCORES: u32 = 0x406f0a;
const COUNTS: u32 = 0x406f12;
const READY: u32 = 0x406f16;
const WINS: u32 = 0x406f2a;
pub const HANDLERS: &[Native] = &[
    Native::new(0x987d2, begin),
    Native::new(0x98a20, reveal),
    Native::new(0x98b52, scroll),
    Native::new(0x98b8a, bounce_first),
    Native::new(0x98bdc, bounce_second),
    Native::new(0x98c3c, count_first),
    Native::new(0x98d98, count_second),
    Native::new(0x98ece, total),
    Native::new(0x98f9e, wait_actor),
    Native::new(0x98fae, stars),
    Native::new(0x991aa, wait),
    Native::new(0x99294, wipe),
    Native::new(0x99368, finish),
];
fn word(m: &mut Machine, reg: usize, value: u16) {
    m.residue.d[reg] = (m.residue.d[reg] & 0xffff0000) | u32::from(value);
}
fn byte(m: &mut Machine, reg: usize, value: u8) {
    m.residue.d[reg] = (m.residue.d[reg] & !255) | u32::from(value);
}
/// Shared input instruction sequence: preserve D1's upper 24 bits.
pub(super) fn skip(m: &mut Machine) -> bool {
    let pressed = (m.ram.b(global(37)) | m.ram.b(global(39))) & 16;
    byte(m, 1, pressed);
    pressed != 0
}
fn clear_skip(m: &mut Machine) {
    for player in [37, 39] {
        m.ram.set_b(global(player), m.ram.b(global(player)) & !16);
    }
}
fn expire(m: &mut Machine, t: u32, field: u32) -> bool {
    let old = m.ram.w(t + field);
    m.ram.set_w(t + field, old.wrapping_sub(1));
    old as i16 <= 1
}
fn sound(m: &mut Machine, p: &Program, code: u16, bit: u8) {
    crate::ghost_sprite::sound(m, p, code, bit);
}
/// Routine 0x987d2: wait two frames, then build the comparison background/actors.
pub fn begin(m: &mut Machine, p: &Program, t: u32) {
    let next = m.ram.w(t + TIMER).wrapping_sub(1);
    m.ram.set_w(t + TIMER, next);
    if next != 0 {
        return;
    }
    m.ram.set_l(t + HANDLER, m.ram.l(t + SAVED));
    m.ram.set_w(t + SKIPPED, 0);
    vdp::fill_name_plane(m, vdp::Plane::B, 253);
    let source = m.ram.l(0x406ec4);
    let read = |m: &Machine, at| if at < 0x100000 { p.w(at) } else { m.ram.w(at) };
    let header = [
        read(m, source),
        read(m, source + 2),
        p.w(0x99a68),
        p.w(0x99a6a),
        read(m, source + 8),
        p.w(0x99a6c),
        p.w(0x99a6e),
    ];
    for (i, value) in header.into_iter().enumerate() {
        m.ram.set_w(0x408056 + i as u32 * 2, value);
    }
    m.ram.set_l(0x406ec4, 0x408056);
    m.ram.set_l(global(48), 0x160000);
    m.ram.set_w(global(124), 1);
    m.ram.set_w(global(126), 0);
    if !crate::round_video::selected(m, p, t, 24) {
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x8426a });
        return;
    }
    m.ram.set_w(global(66), 18);
    m.ram.set_w(SCROLL, 264);
    word(m, 1, 3588);
    crate::round_video::palettes(m, p, 503, 3588, 0xc0004);
    for (handler, name, y, x, code, attr, colour, offset, priority) in [
        (0x99968, 0x988a6, 40, -654i16, 202, 1, 11, 8, 0),
        (0x999ec, 0x98918, 152, -654, 202, 1, 11, 8, 240),
        (0x99a60, 0x9898a, 40, -635, 182, 0, 2, 4, 240),
        (0x99a60, 0x989fc, 152, -635, 182, 0, 2, 4, 240),
    ] {
        let mut fields = vec![
            (32, y),
            (36, x as u16),
            (46, code),
            (44, attr),
            (50, colour),
            (40, offset),
            (42, m.ram.w(SCROLL)),
            (52, 8),
        ];
        if priority != 0 {
            fields.push((48, priority));
        }
        if create(m, p, t, handler, Some(name), &fields).is_none() {
            return;
        }
    }
    m.ram.set_l(t + HANDLER, 0x98a20);
    m.ram.set_l(t + VALUE, 0);
    reveal(m, p, t);
}
/// Routine 0x98a20: fade in and slide the comparison into view.
pub fn reveal(m: &mut Machine, p: &Program, t: u32) {
    if skip(m) {
        for at in PALETTE_LEVELS..PALETTE_LEVELS + 12 {
            m.ram.set_b(at, 128);
        }
        sound(m, p, 403, 0);
        spawn_actor(m, p, t);
        begin_count(m, p, t);
        return;
    }
    m.ram.set_w(SCROLL, m.ram.w(SCROLL).wrapping_add(6));
    let value = m.ram.l(t + VALUE).wrapping_add(0x04040404);
    m.ram.set_l(t + VALUE, value);
    for i in 0..3 {
        m.ram.set_l(PALETTE_LEVELS + i * 4, value);
    }
    if value != 0x80808080 {
        return;
    }
    spawn_actor(m, p, t);
    m.ram.set_l(t + HANDLER, 0x98b52);
    sound(m, p, 403, 0);
    for i in 0..4 {
        m.ram.set_l(0x406f1a + i * 4, m.ram.l(SCORES + i * 4));
    }
}
/// Routine 0x98ad2: create the animated winner-reveal object.
fn spawn_actor(m: &mut Machine, p: &Program, t: u32) -> bool {
    create(
        m,
        p,
        t,
        0x99458,
        Some(0x98b3c),
        &[
            (32, 200),
            (36, (-32i16) as u16),
            (44, 3),
            (40, 32),
            (42, 32),
            (52, 1),
            (50, 7),
            (60, 512),
            (62, 1536),
            (46, 243),
            (48, 112),
        ],
    )
    .is_some()
}
/// Routine 0x98b52: continue the initial slide, then enter the first bounce.
pub fn scroll(m: &mut Machine, p: &Program, t: u32) {
    if skip(m) {
        begin_count(m, p, t);
        return;
    }
    let next = m.ram.w(SCROLL).wrapping_add(6);
    m.ram.set_w(SCROLL, next);
    if (next as i16) < 528 {
        return;
    }
    m.ram.set_l(t + HANDLER, 0x98b8a);
    m.ram.set_w(t + VALUE, 832);
    m.ram.set_w(SCROLL, 528);
    bounce_first(m, p, t);
}
/// Routine 0x98b8a: first fixed-point bounce.
pub fn bounce_first(m: &mut Machine, p: &Program, t: u32) {
    bounce(m, p, t, true);
}
/// Routine 0x98bdc: second fixed-point bounce.
pub fn bounce_second(m: &mut Machine, p: &Program, t: u32) {
    bounce(m, p, t, false);
}
fn bounce(m: &mut Machine, p: &Program, t: u32, first: bool) {
    if skip(m) {
        begin_count(m, p, t);
        return;
    }
    let speed = m.ram.w(t + VALUE);
    m.ram.set_w(t + VALUE, speed.wrapping_sub(64));
    let fixed =
        (u32::from(m.ram.w(SCROLL)) << 16).wrapping_sub((i32::from(speed as i16) as u32) << 8);
    m.residue.d[1] = fixed.rotate_left(16);
    let next = m.residue.d[1] as u16;
    m.ram.set_w(SCROLL, next);
    if (next as i16) < 528 {
        return;
    }
    if first {
        m.ram.set_l(t + HANDLER, 0x98bdc);
        m.ram.set_w(t + VALUE, 384);
        m.ram.set_w(SCROLL, 528);
        bounce_second(m, p, t);
    } else {
        begin_count(m, p, t);
    }
}
/// Routine 0x98c1a: clear skip edges and start the first tally.
fn begin_count(m: &mut Machine, p: &Program, t: u32) {
    clear_skip(m);
    m.ram.set_l(t + HANDLER, 0x98c3c);
    m.ram.set_w(SCROLL, 528);
    m.ram.set_l(t + VALUE, 0);
    m.ram.set_l(t + SECOND, 0);
    count_first(m, p, t);
}
/// Routine 0x98c3c: count the first pair of per-player results.
pub fn count_first(m: &mut Machine, p: &Program, t: u32) {
    count(m, p, t, true);
}
/// Routine 0x98d98: count the second pair of per-player results.
pub fn count_second(m: &mut Machine, p: &Program, t: u32) {
    count(m, p, t, false);
}
fn count(m: &mut Machine, p: &Program, t: u32, first: bool) {
    let base = if first { READY } else { COUNTS };
    let column = if first { 13 } else { 16 };
    let pressed = if first {
        skip(m)
    } else {
        m.ram.w(t + SKIPPED) != 0 || skip(m)
    };
    if pressed {
        clear_skip(m);
        for player in 0..2 {
            position(m, column, 85 - player * 14);
            number3(m, player as u16, m.ram.w(base + u32::from(player) * 2));
        }
        sound(m, p, if first { 294 } else { 308 }, 1);
        m.ram.set_w(t + SKIPPED, 1);
        next_count(m, p, t, first);
        return;
    }
    if !expire(m, t, DELAY) {
        return;
    }
    m.residue.d[7] = 0;
    m.residue.d[6] = 0;
    for (player, field) in [(0u8, VALUE), (1, SECOND)] {
        let value = m.ram.w(t + field);
        word(m, 1, value);
        if (value as i16) <= m.ram.w(base + u32::from(player) * 2) as i16 {
            m.ram.set_w(t + field, value.wrapping_add(1));
            m.residue.d[if player == 0 { 7 } else { 6 }] = 1;
            position(m, column, 85 - player * 14);
            number3(m, u16::from(player), value);
        }
    }
    let changed = (m.residue.d[7] as u16).wrapping_add(m.residue.d[6] as u16);
    word(m, 7, changed);
    if changed == 0 {
        next_count(m, p, t, first);
        return;
    }
    if first {
        sound(
            m,
            p,
            if m.ram.w(t + VALUE + 2) == 0 {
                294
            } else {
                318
            },
            1,
        );
        m.ram.set_w(t + VALUE + 2, !m.ram.w(t + VALUE + 2));
    } else {
        sound(m, p, 308, 1);
    }
    m.ram.set_w(t + DELAY, if first { 1 } else { 5 });
}
fn next_count(m: &mut Machine, p: &Program, t: u32, first: bool) {
    if first {
        m.ram.set_l(t + HANDLER, 0x98d98);
        m.ram.set_l(t + VALUE, 0);
        m.ram.set_l(t + SECOND, 0);
        count_second(m, p, t);
    } else {
        m.ram.set_l(t + HANDLER, 0x98ece);
        m.ram.set_w(t + DELAY, 30);
        total(m, p, t);
    }
}
/// Routine 0x98ece: convert packed BCD scores and print the totals.
pub fn total(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(t + SKIPPED) != 0 || skip(m) {
        clear_skip(m);
        m.ram.set_w(t + DELAY, 0);
        m.ram.set_w(t + SKIPPED, 1);
    }
    if !expire(m, t, DELAY) {
        return;
    }
    for player in 0..2 {
        let at = SCORES + u32::from(player) * 4;
        let bcd = m.ram.l(at);
        let value = (0..8).rev().fold(0u32, |value, shift| {
            value * 10 + ((bcd >> (shift * 4)) & 15)
        });
        m.ram.set_l(at, value);
        position(m, 22, 89 - player * 14);
        number_score(m, u16::from(player), value);
    }
    m.ram.set_l(t + HANDLER, 0x98f9e);
    sound(m, p, 305, 1);
    m.ram.set_w(t + VALUE, 2);
    m.ram.set_w(READY, 0xf0f0);
    wait_actor(m, p, t);
}
/// Routine 0x98f9e: allow the winner actor two frames to observe the totals.
pub fn wait_actor(m: &mut Machine, p: &Program, t: u32) {
    if !expire(m, t, VALUE) {
        return;
    }
    m.ram.set_l(t + HANDLER, 0x98fae);
    stars(m, p, t);
}
/// Routine 0x98fae: wait for the actor's result, then draw the win counters.
pub fn stars(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(COUNTS) != 0x0f0f {
        return;
    }
    for player in 0..2 {
        let wins = m.ram.w(WINS + player * 2);
        let tens = wins / 10;
        let ones = wins % 10;
        m.residue.d[7] = (u32::from(ones) << 16) | u32::from(tens);
        let y = if player == 0 { 94 } else { 139 };
        let mut fields = vec![
            (
                46,
                if tens == 0 {
                    255
                } else {
                    tens.wrapping_add(192)
                },
            ),
            (44, 1),
            (40, 8),
            (42, 8),
            (52, 8),
            (32, y),
            (36, (-256i16) as u16),
            (50, 11),
        ];
        if player != 0 && tens == 0 {
            fields.push((52, 0));
        }
        if create(m, p, t, 0x99966, None, &fields).is_none() {
            return;
        }
        m.residue.d[7] = m.residue.d[7].rotate_left(16);
        let y = if player == 0 {
            110
        } else if (wins as i16) > 9 {
            155
        } else {
            139
        };
        if create(
            m,
            p,
            t,
            0x99966,
            None,
            &[
                (46, ones.wrapping_add(192)),
                (40, 8),
                (42, 8),
                (52, 8),
                (44, 1),
                (32, y),
                (36, (-256i16) as u16),
                (50, 11),
            ],
        )
        .is_none()
        {
            return;
        }
        if player == 0
            && create(
                m,
                p,
                t,
                0x99966,
                None,
                &[
                    (46, 237),
                    (40, 8),
                    (42, 8),
                    (44, 1),
                    (52, 8),
                    (32, 124),
                    (36, (-256i16) as u16),
                    (50, 11),
                ],
            )
            .is_none()
        {
            return;
        }
    }
    m.ram.set_w(t + VALUE, 240);
    m.ram.set_l(t + HANDLER, 0x991aa);
    for i in 0..3 {
        m.ram.set_b(0x40684b + i, 0);
    }
    m.ram.set_b(0x406b01, 255);
    wait(m, p, t);
}
/// Routine 0x991aa: hold the result, enqueue the fade cue, and accept skip.
pub fn wait(m: &mut Machine, p: &Program, t: u32) {
    let skipped = skip(m);
    if skipped {
        clear_skip(m);
    } else {
        let value = m.ram.w(t + VALUE).wrapping_sub(1);
        m.ram.set_w(t + VALUE, value);
        if value != 150 {
            if (value as i16) > 150 {
                return;
            }
            m.ram.set_l(t + HANDLER, 0x99294);
            m.ram.set_w(t + VALUE, 0);
            return;
        }
    }
    if m.ram.w(0x4004fc) == m.ram.w(0x4004fe) {
        m.ram.set_w(0x400500, (-522i16) as u16);
        m.ram.set_w(0x400502, 15388);
        m.ram.set_l(0x4004fc, 256);
    }
    let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
        p.b(0x1481e + i as u32)
    }));
    ncv2_core::sound::request(&mut m.ram, &channels, 403 | 0x2000);
    // At frame 150 BLE consumes the sound routine's flags: a delivered
    // positive command holds for one more frame; a muted request leaves Z set.
    let muted = m.ram.w(ncv2_core::sound::MUTE_CONDITION) != 0
        && m.ram.w(ncv2_core::sound::MUTE_OVERRIDE) == 0;
    if skipped || muted {
        m.ram.set_l(t + HANDLER, 0x99294);
        m.ram.set_w(t + VALUE, 0);
    }
}
/// Routine 0x99294: draw a diamond wipe, then return to normal scene handling.
pub fn wipe(m: &mut Machine, p: &Program, t: u32) {
    let frame = m.ram.w(t + VALUE).wrapping_add(1);
    m.ram.set_w(t + VALUE, frame);
    if (frame as i16) > 56 {
        for at in [0x406b02, 0x406b04, 0x406b08, 0x406b0c] {
            m.ram.set_l(at, 0);
        }
        tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
        m.ram.set_l(global(48), 0x80000);
        m.ram.set_l(t + SAVED, m.ram.l(t + HANDLER));
        m.ram.set_l(t + HANDLER, 0x99368);
        m.ram.set_w(t + TIMER, 2);
        return;
    }
    let mut distance = frame >> 1;
    m.residue.d[7] = 16;
    m.residue.d[4] = 20;
    m.residue.d[6] = 0;
    for _ in 0..16 {
        word(m, 1, distance);
        if (distance as i16) > 0 && (distance as i16) <= 12 {
            byte(m, 1, p.b(0x99286 + u32::from(distance)));
            let tile = m.residue.d[1] as u8;
            vdp::set(m, 0, m.residue.d[7] as u8);
            m.vdp.write(5, 1);
            word(m, 5, m.residue.d[7] as u16);
            m.vdp.write(4, m.residue.d[4] as u8);
            for (select, delta) in [(1, -1i8), (0, -1), (1, 1), (0, 1)] {
                if select == 0 || delta == 1 {
                    m.vdp.write(5, select);
                }
                for _ in 0..=m.residue.d[6] as u16 {
                    m.vdp.write(0, tile);
                    adjust(m, delta);
                }
                word(m, 5, 65535);
            }
        }
        word(m, 7, (m.residue.d[7] as u16).wrapping_add(1));
        distance = distance.wrapping_sub(1);
        word(m, 6, (m.residue.d[6] as u16).wrapping_add(2));
        word(m, 4, (m.residue.d[4] as u16).wrapping_add(1));
    }
}
/// Routine 0x99368: resume the saved handler after the comparison wipe.
pub fn finish(m: &mut Machine, p: &Program, t: u32) {
    let next = m.ram.w(t + TIMER).wrapping_sub(1);
    m.ram.set_w(t + TIMER, next);
    if next == 0 {
        m.ram.set_l(t + HANDLER, m.ram.l(t + SAVED));
        crate::ending_controller::after_results(m, p, t);
    }
}
fn position(m: &mut Machine, column: u8, row: u8) {
    vdp::set(m, 1, column);
    vdp::set(m, 0, row);
}
fn adjust(m: &mut Machine, delta: i8) {
    let v = m.vdp.read(4).wrapping_add_signed(delta);
    m.vdp.write(4, v);
}
/// Routines 0x99434 / 0x99454: a two-tile coloured digit or blank column.
fn digit(m: &mut Machine, player: u16, value: &mut u32, shown: bool) {
    if shown {
        *value = (*value & 0xffff0000)
            | u32::from((*value as u16).wrapping_add(if player == 0 { 36 } else { 100 }));
        m.vdp.write(0, *value as u8);
        m.vdp.write(5, 1);
        adjust(m, 1);
        *value = (*value & !255) | u32::from((*value as u8).wrapping_add(10));
        m.vdp.write(0, *value as u8);
        adjust(m, -1);
        m.vdp.write(5, 0);
    }
    adjust(m, -1);
    m.residue.d[1] = *value;
}
fn div(value: u32, by: u32) -> u32 {
    ((value % by) << 16) | (value / by)
}
/// Routine 0x993fe: three decimal digits with leading blanks.
fn number3(m: &mut Machine, player: u16, value: u16) {
    m.residue.d[3] = 0;
    let mut work = div(u32::from(value), 100);
    let shown = work as u16 != 0;
    if shown {
        m.residue.d[3] = 1;
    }
    digit(m, player, &mut work, shown);
    work = div(u32::from(work.rotate_left(16) as u16), 10);
    let shown = work as u16 != 0 || m.residue.d[3] != 0;
    digit(m, player, &mut work, shown);
    work = work.rotate_left(16);
    digit(m, player, &mut work, true);
}
/// Routine 0x9937a: score digits, retaining the ROM's two-digit high group.
fn number_score(m: &mut Machine, player: u16, value: u32) {
    m.residue.d[3] = 0;
    let mut work = div(value, 10000);
    let high = work as u16;
    if high == 0 {
        digit(m, player, &mut work, false);
    } else {
        if high < 10 {
            digit(m, player, &mut work, true);
        } else {
            let saved = work;
            let mut pair = div(u32::from(high), 10);
            digit(m, player, &mut pair, true);
            pair = pair.rotate_left(16);
            digit(m, player, &mut pair, true);
            work = saved;
        }
        m.residue.d[3] = 1;
    }
    for divisor in [1000, 100, 10] {
        work = div(u32::from(work.rotate_left(16) as u16), divisor);
        let shown = work as u16 != 0 || m.residue.d[3] != 0;
        digit(m, player, &mut work, shown);
        if shown {
            m.residue.d[3] = 1;
        }
    }
    work = work.rotate_left(16);
    digit(m, player, &mut work, true);
}
