//! Continue flow (inferred): entry 0x93dda, countdown 0x94200, timeout
//! scrolling/fade 0x94a6a / 0x94bd4, and palette interpolation 0x94f70.
//! Global 0x406ff4 owns the palette transition task; 0x406eec holds player flags.
use crate::{Native, program::Program, task, vdp};
use ncv2_core::system::sprites::fields::*;
use ncv2_core::system::tasks::fields::{HANDLER, PARENT};
use ncv2_core::system::{Machine, Residue, global, tasks};
/// Active player flags.
const PLAYING: u32 = 0x406eec;
/// Continue palette transition task pointer.
const FADER: u32 = 0x406ff4;
/// Player selector byte.
const PLAYER: u32 = 46;
/// Countdown display word and frame timer.
const DIGIT: u32 = 88;
const TIMER: u32 = 90;
/// Palette group saved in the controller.
const GROUP: u32 = 96;
/// Palette source and destination pointers.
const SOURCE: u32 = 120;
const DEST: u32 = 124;
/// Current ghost chain.
const GHOSTS: u32 = 0x406e88;
pub const HANDLERS: &[Native] = &[
    Native::new(0x93f4a, wait_begin),
    Native::new(0x94ebe, wait_rejoin),
    Native {
        inherited: Residue {
            d: [0, u32::MAX, 0, 0, 0, 0, 0, 0],
            ..Residue::NONE
        },
        ..Native::new(0x93dda, begin)
    },
    Native::new(0x94200, update),
    Native::new(0x94a6a, fade),
    Native::new(0x94bd4, finish_fade),
    Native::new(0x94f70, palette_fade),
];
/// Routine 0x93dda: draw the final score and initialize continue objects.
pub fn begin(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(PLAYING) == 257 {
        two_player_end(m, p, t);
        return;
    }
    m.ram.set_w(global(212), 0);
    let player = m.ram.b(t + PLAYER);
    vdp::set(m, 0, if player == 0 { 152 } else { 133 });
    vdp::set(m, 1, 2);
    for &b in p.bytes(if player == 0 { 0x90860 } else { 0x90864 }, 3) {
        m.vdp.write(0, b);
    }
    let mut score = m.ram.l(t + 50);
    let mut significant = 0u16;
    vdp::set(m, 1, 3);
    vdp::set(m, 0, if player == 0 { 29 } else { 9 });
    for digit in 0..8 {
        score = score.rotate_left(4);
        let value = score as u16 & 15;
        if digit != 7 && value == 0 && significant == 0 {
            m.vdp.write(0, 255);
        } else {
            m.vdp.write(0, value as u8);
            if digit != 7 {
                significant |= value;
            }
        }
        if digit != 7 {
            let row = m.vdp.read(4).wrapping_sub(1);
            m.vdp.write(4, row);
        }
    }
    m.residue.d[1] = significant as u32;
    m.ram.set_l(t + HANDLER, 0x93f4a);
    wait_begin(m, p, t);
}
/// Routine 0x93f4a: wait for mirror/transition effects, then enter continue.
pub fn wait_begin(m: &mut Machine, p: &Program, t: u32) {
    let player = m.ram.b(t + PLAYER);
    if m.ram.w(0x406fc6) != 0 || m.ram.w(0x406ff8) != 0 {
        return;
    }
    m.ram.set_w(0x406ee2, 8);
    m.ram.set_w(global(222) + u32::from(player) * 2, 1);
    if !fader(m, p, t, true) {
        return;
    }
    grayscale(m, 0x406800);
    let config = m.ram.l(0x406b62);
    let group = read_b(m, p, config + 5);
    for i in 0..10 {
        let Some(c) = task::spawn(
            m,
            p,
            t,
            3,
            if i < 9 { 609374 } else { 609580 },
            if i < 9 { 0x94098 } else { 0x94120 },
        ) else {
            return;
        };
        let entry = 0x94c36 + i * 4;
        let r = &mut m.ram;
        r.set_b(c + CODE, p.b(entry));
        r.set_b(c + Y + 1, p.b(entry + 1));
        r.set_w(c + 116, p.w(entry + 2));
        r.set_w(c + X, 0);
        r.set_w(c + 58, if i < 9 { 1280 } else { 1536 });
        r.set_w(c + 62, 32);
        r.set_w(
            c + 68,
            if i < 9 {
                (-100i16) as u16
            } else {
                (-130i16) as u16
            },
        );
        r.set_b(c + COLOUR + 1, group);
        for field in [Y_OFFSET, X_OFFSET, VISIBLE] {
            r.set_w(c + field, 8);
        }
        r.set_w(c + 74, (1 + i * 4) as u16);
        r.set_w(c + 76, 0);
        r.set_w(c + ATTRIBUTES, 1);
    }
    m.ram.set_w(t + GROUP, group as i8 as i16 as u16);
    let offset = (group as i8 as i16 as u16)
        .wrapping_mul(48)
        .wrapping_add(21);
    let source = 0x400000 | u32::from((4221798u32 as u16).wrapping_add(offset));
    let dest = 0x400000 | u32::from((4231168u32 as u16).wrapping_add(offset));
    m.ram.set_l(t + SOURCE, source);
    m.ram.set_l(t + DEST, dest);
    if !letters(m, p, t) {
        return;
    }
    let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
        p.b(0x1481e + i as u32)
    }));
    for code in [345, 332, 333, 335] {
        ncv2_core::sound::stop(&mut m.ram, &channels, code);
    }
    crate::ghost_sprite::sound(m, p, 398, 0);
    m.ram.set_w(t + DIGIT, 9);
    m.ram.set_w(t + TIMER, 80);
    m.ram.set_w(t + 92, 0);
    m.ram.set_w(global(if player == 0 { 214 } else { 216 }), 0);
    m.ram.set_w(t + 100, m.ram.w(global(206)));
    m.ram.set_w(t + 102, m.ram.w(global(208)));
    m.ram.set_l(t + HANDLER, 0x94200);
    m.ram.set_w(global(212), 1);
    update(m, p, t);
}
/// Read a configuration byte from ROM or RAM.
fn read_b(m: &Machine, p: &Program, at: u32) -> u8 {
    if at < 0x400000 { p.b(at) } else { m.ram.b(at) }
}
/// Routine 0x94f22: convert 256 RGB triples in place, with sequential stores.
fn grayscale(m: &mut Machine, base: u32) {
    for i in 0..256 {
        let at = base + i * 3;
        let r = &mut m.ram;
        let red = (u32::from(r.b(at)) * 27) >> 6;
        let green = (u32::from(r.b(at + 1)) * 39) >> 6;
        let blue = (u32::from(r.b(at + 2)) * 9) >> 6;
        let value = (((red + green + blue) * 25) >> 5).min(63) as u8;
        r.set_b(at, value);
        r.set_b(at + 1, value.saturating_sub(6));
        r.set_b(at + 2, value.saturating_sub(16));
        m.residue.d[1] = green;
    }
}
/// Routine 0x93f8c / 0x94354: create the continue palette task.
fn fader(m: &mut Machine, p: &Program, t: u32, enter: bool) -> bool {
    let owner = if enter { m.ram.l(t + PARENT) } else { t };
    // Exit's optional allocation happens before removing the old task.
    let fresh = if enter {
        None
    } else {
        tasks::spawn(&mut m.ram, owner, 2)
    };
    if !enter && fresh.is_none() {
        return true;
    }
    let old = m.ram.l(FADER);
    if old != 0 {
        tasks::kill(&mut m.ram, old).unwrap();
    }
    let c = if let Some(c) = fresh {
        c
    } else {
        let Some(c) = tasks::spawn(&mut m.ram, owner, 2) else {
            task::overflow(m, p, owner);
            return false;
        };
        c
    };
    let r = &mut m.ram;
    r.set_l(c + HANDLER, 610160);
    r.set_l(FADER, c);
    r.set_l(c + SOURCE, if enter { 4221798 } else { 4220928 });
    r.set_l(c + DEST, if enter { 4220928 } else { 4221798 });
    r.set_l(c + 48, 4231168);
    r.set_w(c + 74, 256);
    r.set_w(c + 76, 0);
    r.set_w(c + 42, if enter { 3 } else { 4 });
    r.set_w(c + 44, 128);
    for (i, &b) in p
        .bytes(if enter { 0x93fee } else { 0x943c4 }, 8)
        .iter()
        .enumerate()
    {
        r.set_b(c + 20 + i as u32, b);
    }
    true
}
/// Routine 0x956da: create the fifteen continue letters (inferred).
fn letters(m: &mut Machine, p: &Program, t: u32) -> bool {
    for i in 0..15 {
        let Some(c) = task::spawn(m, p, t, 3, 612214, 0x95756) else {
            return false;
        };
        let at = 0x9568e + i * 5;
        let code = p.b(at);
        let r = &mut m.ram;
        r.set_w(c + Y, 248);
        r.set_w(c + X, (-170i16) as u16);
        r.set_w(c + 58, 64);
        r.set_w(c + COLOUR, 0);
        if code != 255 {
            r.set_b(c + CODE, code);
            r.set_b(c + VISIBLE, code);
        }
        r.set_b(c + 67, p.b(at + 1));
        r.set_b(c + 121, p.b(at + 2));
        r.set_b(c + 125, p.b(at + 3));
        r.set_w(c + 94, p.b(at + 4) as i8 as i16 as u16);
        r.set_w(c + 74, (i + 1) as u16);
        r.set_w(c + 76, (32 + i * 4) as u16);
        r.set_b(c + 54, r.b(t + PLAYER));
    }
    m.residue.d[5] = 92;
    m.residue.d[6] = 16;
    m.residue.d[7] = 65535;
    true
}
/// Routine 0x14d22, specialized to game zero and the current player.
pub(crate) fn record(m: &mut Machine, p: &Program, player: u8) {
    let at = m.ram.l(global(1224));
    m.ram.set_w(at, 5);
    m.ram.set_w(
        at + 2,
        u16::from(p.b(0x14dde)) * 2 + u16::from(player.min(1)),
    );
    m.ram.set_w(at + 4, 0);
    m.ram.set_l(global(1224), at + 4);
}
/// Routine 0x94d94: finish one player while both are active.
fn two_player_end(m: &mut Machine, p: &Program, t: u32) {
    let object = m.ram.l(t + 72);
    if object >= 4197632 {
        m.ram.set_l(object + HANDLER, 605374);
    }
    let player = m.ram.b(t + PLAYER);
    record(m, p, player);
    finish_player(m, p, t);
}
/// Routine 0x94dc2: draw the finished player's banner and wait for a rejoin.
pub(crate) fn finish_player(m: &mut Machine, p: &Program, t: u32) {
    let player = m.ram.b(t + PLAYER);
    for (col, text) in [(2, 0x94f10), (3, 0x94f19)] {
        vdp::set(m, 1, col);
        vdp::set(m, 0, if player == 0 { 29 } else { 9 });
        vdp::text_up(m, p, text);
    }
    m.ram.set_b(PLAYING + u32::from(player != 0), 0);
    m.ram.set_w(global(if player == 0 { 214 } else { 216 }), 0);
    m.ram.set_l(t + HANDLER, 609982);
    m.ram.set_w(t + DIGIT, 120);
}
/// Routine 0x94200: copy palettes, check continue requests, and age the timer.
pub fn update(m: &mut Machine, p: &Program, t: u32) {
    let source = m.ram.l(t + SOURCE);
    let dest = m.ram.l(t + DEST);
    for i in 0..28 {
        m.ram.set_b(dest + i, m.ram.b(source + i));
    }
    for (from, to) in [
        (0x406c20, 0x4068ba),
        (0x406bc0, 0x40685a),
        (0x406b90, 0x40682a),
    ] {
        for i in 0..6 {
            m.ram.set_b(to + i, m.ram.b(from + i));
        }
    }
    let player = m.ram.b(t + PLAYER);
    m.ram.set_b(4222842 + u32::from(player), 1);
    let mut input = 0;
    if m.ram.b(PLAYING) != 0 {
        input |= m.ram.b(global(37));
    }
    if m.ram.b(PLAYING + 1) != 0 {
        input |= m.ram.b(global(39));
    }
    if input & 31 != 0 {
        m.ram.set_w(t + TIMER, 1);
        if (m.ram.w(t + DIGIT) as i16) < 9 {
            m.ram.set_w(t + 118, m.ram.w(t + 118).wrapping_add(1));
        }
    }
    let mut index = 0;
    let first = global(if player == 0 { 218 } else { 214 });
    let mut choice = if m.ram.w(first) != 0 { 1 } else { 0 };
    if choice == 0 {
        index = 2;
        if m.ram.w(global(220)) != 0 {
            choice = 2;
        }
    }
    m.residue.d[1] = choice;
    if choice != 0 {
        m.ram.set_w(global(222) + u32::from(player) * 2, 0);
        if index / 2 == u32::from(player) {
            crate::ghost_sprite::sound(m, p, 333, 1);
        }
        fader(m, p, t, false);
        slow_ghosts(m);
        m.ram.set_l(
            t + HANDLER,
            if index / 2 == u32::from(player) {
                607186
            } else {
                607996
            },
        );
        return;
    }
    let credits = m.ram.w(global(206));
    let other = m.ram.w(global(208));
    m.residue.d[1] = u32::from(other);
    if credits != m.ram.w(t + 100) || other != m.ram.w(t + 102) {
        m.ram.set_w(t + DIGIT, 9);
        m.ram.set_w(t + TIMER, 80);
    }
    m.ram.set_w(t + 100, credits);
    m.ram.set_w(t + 102, other);
    let timer = m.ram.w(t + TIMER);
    m.ram.set_w(t + TIMER, timer.wrapping_sub(1));
    if timer as i16 > 1 {
        return;
    }
    m.ram.set_w(t + TIMER, 80);
    let digit = m.ram.w(t + DIGIT);
    m.ram.set_w(t + DIGIT, digit.wrapping_sub(1));
    if (digit as i16) < 1 {
        timeout(m, p, t);
    }
}
/// Routine 0x95660: reduce every chained ghost's speed, with a 256 floor.
fn slow_ghosts(m: &mut Machine) {
    let mut ghost = m.ram.l(GHOSTS);
    while ghost != 0 {
        let speed = m.ram.w(ghost + 58).wrapping_sub(32);
        m.ram.set_w(ghost + 58, (speed as i16).max(256) as u16);
        ghost = m.ram.l(ghost + 116);
    }
}
/// Routine 0x985b6: create the continue-timeout child on its owner's parent.
fn timeout_child(m: &mut Machine, p: &Program, t: u32) -> bool {
    let owner = m.ram.l(t + PARENT);
    let Some(c) = task::spawn(m, p, owner, 2, 624154, 0x985fa) else {
        return false;
    };
    m.ram.set_w(
        c + 48,
        if m.residue.d[7] == 0x12345678 {
            5
        } else {
            m.ram.w(t + GROUP)
        },
    );
    true
}
/// Routine 0x94a08: enter the timeout fade and execute its first step.
fn timeout(m: &mut Machine, p: &Program, t: u32) {
    let player = m.ram.b(t + PLAYER);
    m.ram.set_w(global(222) + u32::from(player) * 2, 0);
    m.ram.set_w(0x406ee2, 12);
    let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
        p.b(0x1481e + i as u32)
    }));
    ncv2_core::sound::stop(&mut m.ram, &channels, 398);
    crate::ghost_sprite::sound(m, p, 373, 1);
    // On allocation failure 0x985b6 returns with A5 still pointing at the parent.
    let t = if timeout_child(m, p, t) {
        t
    } else {
        m.ram.l(t + PARENT)
    };
    m.ram.set_l(t + HANDLER, 608874);
    m.ram.set_w(t + 74, 67);
    fade(m, p, t);
}
/// Routine 0x94a6a: scroll away the continue display and restore its palette.
pub fn fade(m: &mut Machine, p: &Program, t: u32) {
    let source = m.ram.l(t + SOURCE);
    let dest = m.ram.l(t + DEST);
    if source & 1 == 0 {
        // The leading byte succeeds before the following odd longword faults.
        if (0x400000..0x410000).contains(&dest) {
            let byte = read_b(m, p, source);
            m.ram.set_b(dest, byte);
        }
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x94a74 });
        return;
    }
    for i in 0..21 {
        m.ram.set_b(dest + i, m.ram.b(source + i));
    }
    for (from, to) in [
        (0x406c20, 0x4068ba),
        (0x406bc0, 0x40685a),
        (0x406b90, 0x40682a),
    ] {
        for i in 0..6 {
            m.ram.set_b(to + i, m.ram.b(from + i));
        }
    }
    m.ram.set_w(global(212), 0);
    for field in [64, 60] {
        m.ram
            .set_w(global(field), m.ram.w(global(field)).wrapping_sub(6));
    }
    let col =
        (((m.ram.w(global(64)).wrapping_sub(16) as i16) >> 3).wrapping_add(40) as u16 & 63) as u8;
    vdp::set(m, 1, col);
    for (row, count) in [(194, 29), (130, 28)] {
        vdp::set(m, 0, row);
        for _ in 0..count {
            m.vdp.write(0, 255);
        }
    }
    let old_timer = m.ram.w(t + 74);
    let timer = old_timer.wrapping_sub(1);
    m.ram.set_w(t + 74, timer);
    if old_timer as i16 > 1 {
        return;
    }
    m.ram.set_l(t + HANDLER, 0x94bd4);
    m.ram.set_w(t + DIGIT, 415);
    grayscale(m, 0x406b66);
    record(m, p, m.ram.b(t + PLAYER));
    let destination = if m.ram.b(t + PLAYER) == 0 {
        0x406efe
    } else {
        0x406f04
    };
    m.ram.set_l(destination, m.ram.l(t + 58));
    m.ram.set_w(destination + 4, m.ram.w(t + 62));
    finish_fade(m, p, t);
}

/// Routine 0x94bd4: fade to black and request the end-of-game phase.
pub fn finish_fade(m: &mut Machine, _: &Program, t: u32) {
    let mut level = m.ram.w(t + DIGIT).wrapping_sub(4);
    if (level as i16) < 0 {
        m.ram.set_w(0x406ee2, 396);
        level = 0;
        m.ram.set_w(global(214), 0);
        m.ram.set_w(global(216), 0);
    }
    if (level as i16) <= 255 {
        if (level as i16) > 128 {
            let source = m.ram.l(t + SOURCE).wrapping_sub(870);
            let dest = m.ram.l(t + DEST);
            crate::palette::transform(&mut m.ram, level as u8, 7, source, dest, false);
            let group = m.ram.w(t + GROUP) & 31;
            let dirty = 1u32 << group;
            m.ram.set_w(global(72), m.ram.w(global(72)) | dirty as u16);
            m.residue.d[1] = dirty;
        } else {
            for i in 0..12 {
                m.ram.set_b(0x406b04 + i, level as u8);
            }
            m.residue.d[7] = 65535;
        }
    }
    m.ram.set_w(t + DIGIT, level);
}

/// Routine 0x94f70: interpolate the continue palettes and remove the completed fader.
pub fn palette_fade(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_w(global(72), 65535);
    let requested = m.ram.w(t + 76).wrapping_add(m.ram.w(t + 42));
    let end = m.ram.w(t + 44);
    let done = requested as i16 > end as i16;
    let level = if done { end } else { requested };
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(level);
    if done {
        m.ram.set_l(FADER, 0);
    } else {
        m.ram.set_w(t + 76, level);
    }
    let (count, source, target, output) = (
        m.ram.w(t + 74),
        m.ram.l(t + SOURCE),
        m.ram.l(t + DEST),
        m.ram.l(t + 48),
    );
    crate::palette::interpolate(&mut m.ram, p, count, level as u8, source, target, output);
    if done {
        tasks::kill(&mut m.ram, t).unwrap();
    }
}

/// Saved final score and stage in the per-player controller.
const FINAL_SCORE: u32 = 58;
const FINAL_STAGE: u32 = 62;
/// Routine 0x94ebe: wait for a rejoin or timeout, then retain the final result.
/// The countdown is cleared before decrement when the player has started.
pub fn wait_rejoin(m: &mut Machine, _p: &Program, t: u32) {
    let player = u32::from(m.ram.b(t + PLAYER));
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | player;
    if m.ram.w(global(218) + player * 2) != 0 {
        m.ram.set_w(t + DIGIT, 0);
    }
    let before = m.ram.w(t + DIGIT);
    let remaining = before.wrapping_sub(1);
    m.ram.set_w(t + DIGIT, remaining);
    // BGT uses SUBQ overflow as well as the result sign (0x8000 expires).
    if before as i16 > 1 {
        return;
    }
    m.ram.set_l(t + HANDLER, 0x900d4);
    let result = if player == 0 { 0x406efe } else { 0x406f04 };
    m.ram.set_l(result, m.ram.l(t + FINAL_SCORE));
    m.ram.set_w(result + 4, m.ram.w(t + FINAL_STAGE));
}
