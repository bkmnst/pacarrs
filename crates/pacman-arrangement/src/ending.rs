//! Ending scene controller and effect constructors (inferred), 0x8ede2..0x8faa0.
//! All scene state remains in task RAM. Background/palette data are read from ROM.
use crate::{Native, program::Program, vdp};
use ncv2_core::system::{Machine, global, tasks};
/// Handler pointer, sprite coordinates, and animation local fields.
const HANDLER: u32 = 28;
const Y: u32 = 32;
const X: u32 = 36;
const TIMER: u32 = 74;
const PERIOD: u32 = 79;
const DELAY: u32 = 78;
const STREAM: u32 = 120;
const TARGET: u32 = 124;
/// Global palette fade levels.
const LEVELS: u32 = 0x406b00;

pub const HANDLERS: &[Native] = &[
    Native::new(0x8ede2, begin),
    Native::new(0x8f26a, fade_in),
    Native::new(0x8f2e6, scroll_wait),
    Native::new(0x8f346, children_wait),
    Native::new(0x8f3b2, finish),
    Native::new(0x8f3f0, centre),
    Native::new(0x8f420, open),
    Native::new(0x8f57e, palette_transition),
    Native::new(0x8f5b6, effect_wait),
    Native::new(0x8f5d6, close),
    Native::new(0x8f636, shake),
    Native::new(0x8f73c, depart),
    Native::new(0x8f9ec, emit),
    Native::new(0x8fa92, emitter_wait),
    Native::new(0x8faa0, trajectory_begin),
];

/// Routine 0x8f374: prepare the one-frame ending-controller shutdown.
fn prepare_finish(m: &mut Machine, t: u32) {
    for i in 0..4 {
        m.ram
            .set_l(LEVELS + i * 4, if i == 0 { 0x80000080 } else { 0 });
    }
    m.ram.set_w(global(44), 0);
    m.ram.set_w(global(132), 0);
    m.ram.set_l(t + Y, m.ram.l(t + HANDLER));
    m.ram.set_l(t + HANDLER, 0x8f3b2);
    m.ram.set_w(t + 40, 1);
}

/// Shared input checks at 0x8f2b0, 0x8f318 and 0x8f346.
fn skip(m: &Machine) -> bool {
    (m.ram.b(0x406eec) != 0 && m.ram.b(global(37)) & 16 != 0)
        || (m.ram.b(0x406eed) != 0 && m.ram.b(global(39)) & 16 != 0)
}

/// Routine 0x8f26a: fade the ending in while slowly reducing scroll.
pub fn fade_in(m: &mut Machine, p: &Program, t: u32) {
    let delay = m.ram.b(t + DELAY).wrapping_add(1) & 7;
    m.ram.set_b(t + DELAY, delay);
    if delay == 0 && m.ram.w(global(64)) as i16 > 0 {
        m.ram.set_w(global(64), m.ram.w(global(64)).wrapping_sub(1));
    }
    let level = m.ram.l(t + STREAM).wrapping_add(0x04040404);
    m.ram.set_l(t + STREAM, level);
    levels(m, level);
    if level >= 0x20202020 && skip(m) {
        prepare_finish(m, t);
        return;
    }
    if level >= 0x80808080 {
        m.ram.set_l(t + HANDLER, 0x8f2e6);
        scroll_wait(m, p, t);
    }
}

/// Routine 0x8f802 (also 0x8f28e): publish four level longwords with fixed endpoints.
fn levels(m: &mut Machine, value: u32) {
    for i in 0..4 {
        m.ram.set_l(LEVELS + i * 4, value);
    }
    m.ram.set_b(LEVELS, 128);
    m.ram.set_b(LEVELS + 3, 128);
}

/// Routine 0x8f2e6: reduce scroll according to the task's byte countdown.
pub fn scroll_wait(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(global(64)) == 40 {
        ncv2_core::sound::set_parameter(&mut m.ram, 68, 1);
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | 1;
    }
    let delay = m.ram.b(t + DELAY);
    m.ram.set_b(t + DELAY, delay.wrapping_sub(1));
    if delay as i8 <= 1 {
        let scroll = m.ram.w(global(64));
        if scroll as i16 <= 0 {
            m.ram.set_l(t + HANDLER, 0x8f346);
            children_wait(m, p, t);
            return;
        }
        m.ram.set_w(global(64), scroll.wrapping_sub(1));
        m.ram.set_b(t + DELAY, m.ram.b(t + PERIOD));
    }
    if skip(m) {
        prepare_finish(m, t);
    }
}

/// Routine 0x8f346: wait for all scene children except one, or an input skip.
pub fn children_wait(m: &mut Machine, _p: &Program, t: u32) {
    if skip(m) || m.ram.w(t + 16) as i16 <= 1 {
        prepare_finish(m, t);
    }
}

/// Routine 0x8f3b2: stop both scene sounds and remove the complete family.
pub fn finish(m: &mut Machine, p: &Program, t: u32) {
    let timer = m.ram.w(t + 40).wrapping_sub(1);
    m.ram.set_w(t + 40, timer);
    if timer != 0 {
        return;
    }
    m.ram.set_l(t + HANDLER, m.ram.l(t + Y));
    let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
        p.b(0x1481e + i as u32)
    }));
    for code in [334, 390] {
        ncv2_core::sound::stop(&mut m.ram, &channels, code);
    }
    remove(m, p, t);
}

/// Routine 0x8f828 (also 0x8f3e4): remove all children and the current task.
fn remove(m: &mut Machine, p: &Program, t: u32) {
    tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).unwrap();
    tasks::kill(&mut m.ram, t).unwrap();
}

/// Routine 0x8f3f0: centre the main ending sprite before its opening animation.
pub fn centre(m: &mut Machine, p: &Program, t: u32) {
    let scroll = m.ram.w(global(64));
    m.ram.set_w(t + 42, scroll.wrapping_add(16));
    if scroll == 0 {
        m.ram.set_l(t + HANDLER, 0x8f420);
        m.ram.set_b(t + PERIOD, 20);
        m.ram.set_b(t + DELAY, 0);
        m.ram.set_w(t + TIMER, 2);
        open(m, p, t);
    }
}

/// Routine 0x8f420: open the main sprite and create two retracting effects.
pub fn open(m: &mut Machine, p: &Program, t: u32) {
    let delay = m.ram.b(t + DELAY);
    m.ram.set_b(t + DELAY, delay.wrapping_sub(1));
    if delay as i8 > 1 {
        return;
    }
    m.ram.set_b(t + DELAY, m.ram.b(t + PERIOD));
    let frame = m.ram.w(t + TIMER);
    if frame as i16 >= 0 {
        m.ram.set_b(t + 47, p.b(0x8f440 + u32::from(frame)));
        m.ram.set_w(t + TIMER, frame.wrapping_sub(1));
        return;
    }
    for (name, stop) in [(0x8f4be, -40i16), (0x8f54c, -56)] {
        let Some(c) = crate::task::spawn(m, p, t, 3, 0x8f894, name) else {
            return;
        };
        let r = &mut m.ram;
        for field in [Y, X, 50] {
            r.set_w(c + field, r.w(t + field));
        }
        for (field, value) in [
            (44, 1),
            (46, 143),
            (52, 1),
            (40, 8),
            (42, (-33i16) as u16),
            (120, (-33i16) as u16),
            (124, (-33i16) as u16),
            (58, (-160i16) as u16),
            (68, stop as u16),
        ] {
            r.set_w(c + field, value);
        }
        r.set_w(c + 48, r.w(t + 48).wrapping_sub(1));
    }
    m.ram.set_l(t + HANDLER, 0x8f57e);
    m.ram.set_w(t + TIMER, 0);
    m.ram.set_l(t + TARGET, 0x904c);
    m.ram.set_l(t + STREAM, 0xd84c);
    palette_transition(m, p, t);
}

/// Routine 0x8f57e: blend the ending palette and wait for the effects.
pub fn palette_transition(m: &mut Machine, p: &Program, t: u32) {
    let source = m.ram.l(t + STREAM);
    let target = m.ram.l(t + TARGET);
    let level = m.ram.w(t + TIMER);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(level);
    crate::palette::interpolate(&mut m.ram, p, 16, level as u8, source, target, 0x406ad0);
    m.ram.set_b(0x406b0f, 255);
    let level = level.wrapping_add(2);
    m.ram.set_w(t + TIMER, level);
    if level as i16 > 128 {
        m.ram.set_l(t + HANDLER, 0x8f5b6);
        effect_wait(m, p, t);
    }
}

/// Routine 0x8f5b6: start the closing animation once all child effects finish.
pub fn effect_wait(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(t + 16) as i16 > 0 {
        return;
    }
    m.ram.set_l(t + HANDLER, 0x8f5d6);
    m.ram.set_b(t + PERIOD, 8);
    m.ram.set_b(t + DELAY, 0);
    m.ram.set_w(t + TIMER, 2);
    close(m, p, t);
}

/// Routine 0x8f5d6: close the main sprite before its short shake.
pub fn close(m: &mut Machine, p: &Program, t: u32) {
    let delay = m.ram.b(t + DELAY);
    m.ram.set_b(t + DELAY, delay.wrapping_sub(1));
    if delay as i8 > 1 {
        return;
    }
    m.ram.set_b(t + DELAY, m.ram.b(t + PERIOD));
    let frame = m.ram.w(t + TIMER);
    if frame as i16 >= 0 {
        m.ram.set_b(t + 47, p.b(0x8f5f6 + u32::from(frame)));
        m.ram.set_w(t + TIMER, frame.wrapping_sub(1));
        return;
    }
    crate::ghost_sprite::sound(m, p, 340, 1);
    m.ram.set_w(t + TIMER, 30);
    m.ram.set_l(t + HANDLER, 0x8f636);
    shake(m, p, t);
}

/// Routine 0x8f636: shake, request a frame-indexed sound, and create four followers.
pub fn shake(m: &mut Machine, p: &Program, t: u32) {
    let flags = m.ram.w(0x406e66);
    if flags & 3 == 0 {
        let index = m.ram.w(global(1202)) & 14;
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(index);
        crate::ghost_sprite::sound(m, p, p.w(0x8f5fa + u32::from(index)), 1);
    }
    m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(flags & 1);
    if flags & 1 != 0 {
        let value = m.ram.b(global(1202));
        let offset = m.ram.w(t + 40) as i16;
        if value >= 140 && offset > 30 {
            m.ram.set_w(t + 40, (offset - 1) as u16);
        } else if value <= 112 && offset < 34 {
            m.ram.set_w(t + 40, offset.wrapping_add(1) as u16);
        }
    }
    let timer = m.ram.w(t + TIMER);
    m.ram.set_w(t + TIMER, timer.wrapping_sub(1));
    if timer as i16 > 1 {
        return;
    }
    m.ram.set_l(t + HANDLER, 0x8f73c);
    m.ram.set_w(t + 40, 32);
    for i in 0..4 {
        m.residue.d[7] = 3 - i;
        let Some(c) = crate::task::spawn(m, p, t, 3, 0x8f864, 0x8f716) else {
            return;
        };
        let r = &mut m.ram;
        for field in [Y, X] {
            r.set_w(c + field, r.w(t + field));
        }
        let data = 0x8f834 + i * 12;
        r.set_w(c + 46, p.w(data));
        r.set_w(c + STREAM, p.w(data));
        for (field, offset) in [(40, 2), (42, 4), (50, 6), (48, 8), (TIMER, 10)] {
            r.set_w(c + field, p.w(data + offset));
        }
        r.set_w(c + 44, 1);
        r.set_w(c + 52, 1);
    }
    m.residue.d[7] = 65535;
    m.ram.set_w(t + 58, 32);
    m.ram.set_l(t + STREAM, 0x80808080);
    depart(m, p, t);
}

/// Routine 0x8f73c: accelerate away, then fade out and remove the sprite family.
pub fn depart(m: &mut Machine, p: &Program, t: u32) {
    let speed = m.ram.w(t + 58);
    let step = (i32::from(speed as i16) as u32) << 8;
    m.ram.set_l(t + X, m.ram.l(t + X).wrapping_sub(step));
    let speed = speed.wrapping_add(4);
    m.ram
        .set_w(t + 58, if speed as i16 > 448 { 448 } else { speed });
    if m.ram.w(t + X) as i16 > -282 {
        return;
    }
    let level = m.ram.l(t + STREAM);
    if level == 0x80808080 {
        let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
            p.b(0x1481e + i as u32)
        }));
        for code in [334, 390] {
            if m.ram.w(0x4004fc) == m.ram.w(0x4004fe) {
                m.ram.set_w(0x400500, (-522i16) as u16);
                m.ram.set_w(0x400502, 16448);
                m.ram.set_l(0x4004fc, 256);
            }
            ncv2_core::sound::request(&mut m.ram, &channels, code | 8192);
        }
    }
    levels(m, level);
    let (level, borrow) = level.overflowing_sub(0x04040404);
    m.ram.set_l(t + STREAM, level);
    if borrow {
        remove(m, p, t);
    }
}

/// Routine 0x8f9ec: emit one of six trajectory scripts every five ticks.
pub fn emit(m: &mut Machine, p: &Program, t: u32) {
    let delay = m.ram.b(t + DELAY);
    m.ram.set_b(t + DELAY, delay.wrapping_sub(1));
    if delay as i8 <= 1 {
        m.ram.set_b(t + DELAY, 5);
        let next = m.ram.w(t + 76).wrapping_add(1);
        m.ram.set_w(t + 76, next);
        let data = 0x8f9bc + u32::from(next % 6) * 8;
        let Some(c) = crate::task::spawn(m, p, t, 3, 0x8faa0, 0x8fa68) else {
            return;
        };
        let r = &mut m.ram;
        r.set_w(c + Y, p.w(data));
        r.set_w(c + X, p.w(data + 2));
        r.set_l(c + STREAM, p.l(data + 4));
        for (field, value) in [
            (44, 1),
            (50, 14),
            (40, 8),
            (42, 8),
            (52, 1),
            (48, 168),
            (20, 16),
        ] {
            r.set_w(c + field, value);
        }
    }
    let timer = m.ram.w(t + TIMER);
    m.ram.set_w(t + TIMER, timer.wrapping_sub(1));
    if timer as i16 <= 1 {
        m.ram.set_l(t + HANDLER, 0x8fa92);
        emitter_wait(m, p, t);
    }
}

/// Routine 0x8fa92: remove the emitter when all trajectory children finish.
pub fn emitter_wait(m: &mut Machine, _p: &Program, t: u32) {
    if m.ram.w(t + 16) as i16 <= 0 {
        tasks::kill(&mut m.ram, t).unwrap();
    }
}

/// Routine 0x8faa0: create an entry effect and jump into one of six scripts.
pub fn trajectory_begin(m: &mut Machine, p: &Program, t: u32) {
    crate::player_turn::effect(m, p, t);
    m.ram.set_l(t + TARGET, m.ram.l(t + X));
    let (direction, entry, run): (u16, u32, crate::Handler) = match m.ram.l(t + STREAM) {
        0x8fab6 => (771, 0x8fac4, crate::ending_trajectories::stage_8fac4),
        0x8fbaa => (771, 0x8fbb8, crate::ending_trajectories::stage_8fbb8),
        0x8fcae => (771, 0x8fcbc, crate::ending_trajectories::stage_8fcbc),
        0x8fd76 => (257, 0x8fd84, crate::ending_trajectories::stage_8fd84),
        0x8fe6a => (257, 0x8fe78, crate::ending_trajectories::stage_8fe78),
        0x8ff6e => (257, 0x8ff7c, crate::ending_trajectories::stage_8ff7c),
        other => panic!("unknown ending trajectory {other:x}"),
    };
    m.ram.set_w(t + 64, direction);
    m.ram.set_l(t + HANDLER, entry);
    run(m, p, t);
}

/// Routine 0x8ede2, including the text continuations 0x8ee22 and 0x8ee62.
pub fn begin(m: &mut Machine, p: &Program, t: u32) {
    for (row, text) in [(2, 0x8ee16), (3, 0x8ee56)] {
        vdp::set(m, 1, row);
        vdp::set(m, 0, 20);
        vdp::text_up(m, p, text);
    }
    for i in 0..14 {
        m.ram.set_b(0x408056 + i, p.b(0x8f9ae + i));
    }
    m.ram.set_l(0x406ec4, 0x408056);
    m.ram.set_l(global(48), 0x80000);
    for (offset, value) in [(124, 1), (126, 0), (132, 1)] {
        m.ram.set_w(global(offset), value);
    }
    // 0xa6dc2 retains the existing plane while selecting background 25.
    // On allocation failure, 0xa6dc2 reaches 0x8426a before restoring
    // its MOVEM frame. RTS consumes saved D0, whose low word is 25.
    // MOVE.W retains its incoming high word, so the return PC is always odd.
    if !crate::round_video::selected(m, p, t, 25) {
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x8426a });
        return;
    }
    for column in 0..9 {
        for row in (0..32).rev() {
            vdp::set(m, 1, 29 + column);
            vdp::set(m, 0, row | 64);
            let tile = m.vdp.read(0);
            vdp::set(m, 1, 38 + column);
            vdp::set(m, 0, row | 64);
            m.vdp.write(0, tile);
        }
    }
    m.residue.d[4] = 38;
    m.residue.d[5] = 47;
    m.residue.d[6] = 65535;
    m.residue.d[7] = 65535;
    m.ram
        .set_w(global(64), m.ram.w(global(64)).wrapping_add(72));
    crate::round_video::palettes(m, p, 855, 0x8000, 0xc0001);
    crate::round_video::palettes(m, p, 327, 0x4000, 0xc0001);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | 0x4000;
    m.ram.set_l(t + HANDLER, 0x8f26a);
    m.ram.set_l(t + STREAM, 0);
    levels(m, 0);
    m.ram.set_w(global(44), 1);
    m.ram.set_b(t + DELAY, 5);
    m.ram.set_b(t + PERIOD, 5);
    let Some(c) = crate::task::spawn(m, p, t, 3, 0x8f3f0, 0x8efae) else {
        return;
    };
    for (field, value) in [
        (Y, 124),
        (X, (-8i16) as u16),
        (40, 32),
        (42, 32),
        (50, 15),
        (52, 1),
        (48, 160),
        (46, 66),
        (44, 3),
    ] {
        m.ram.set_w(c + field, value);
    }
    for (name, x, colour, kind) in [
        (0x8f02c, -408i16, 6, 0),
        (0x8f0b2, -428, 7, 4),
        (0x8f138, -448, 12, 8),
        (0x8f1be, -468, 13, 12),
    ] {
        let Some(c) = crate::task::spawn(m, p, t, 3, 0x8f95a, name) else {
            return;
        };
        for (field, value) in [
            (Y, 124),
            (X, x as u16),
            (40, 8),
            (42, 8),
            (50, colour),
            (52, 1),
            (48, 128),
            (46, 106),
            (44, 1),
            (58, 160),
            (20, kind),
        ] {
            m.ram.set_w(c + field, value);
        }
        m.ram.set_b(c + 54, 1);
    }
    let Some(c) = crate::task::spawn(m, p, t, 2, 0x8f9ec, 0x8f208) else {
        return;
    };
    m.ram.set_w(c + TIMER, 472);
    ncv2_core::sound::set_parameter(&mut m.ram, 96, 40);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | 40;
    crate::ghost_sprite::sound(m, p, 390, 0);
    crate::ghost_sprite::sound(m, p, 334, 1);
}
