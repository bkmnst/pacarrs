//! Ghost construction and entry effects (inferred), `0x88384..0x892e4`.
//! The maze marker determines initial coordinates and signed spacing.
//! The extra-ghost initializer receives ROM stream 0x8eb22 with a cleared timer;
//! its initializer and continuation share the same five-byte record decoder.
use crate::{Native, program::Program};
use ncv2_core::system::{Machine, tasks};

/// Parent's animation continuation.
const PARENT_ANIMATION: u32 = 0x88cb8;
/// Visibility word, colour word, countdown bytes and rotating sprite bytes.
const VISIBLE: u32 = 52;
const COLOUR: u32 = 50;
const DELAY: u32 = 78;
const PERIOD: u32 = 79;
const FRAMES: u32 = 120;
/// Low sprite code byte.
const CODE: u32 = 47;

/// First linked ghost task.
const GHOST_HEAD: u32 = 0x406e88;
/// Last linked ghost task.
const GHOST_TAIL: u32 = 0x406e8c;
/// Current extra ghost task.
const EXTRA_GHOST: u32 = 0x406ea0;
/// Release progress word (inferred).
const RELEASE_GATE: u32 = 0x406f82;
/// Remaining release count (inferred).
const RELEASE_COUNT: u32 = 0x406f46;
/// Shared spawn Y word.
const SPAWN_Y: u32 = 0x406f74;
/// Shared spawn X word.
const SPAWN_X: u32 = 0x406f76;
/// Signed spawn spacing word.
const SPACING: u32 = 0x406f78;
/// Extra ghost initial speed.
const EXTRA_SPEED: u32 = 0x406f5e;
/// Four nibbles selecting replacement candidates.
const RELEASE_MASK: u32 = 0x406f9a;
/// Kind word of the replaced ghost (inferred).
const REPLACED_KIND: u32 = 0x406f48;
/// Initial release flag byte (inferred).
const FIRST_RELEASE: u32 = 0x406f80;
/// Pointer to the palette group table.
const PALETTES: u32 = 0x406b62;
/// Round number.
const ROUND: u32 = 0x406ee4;

/// Task continuation.
const HANDLER: u32 = 28;

/// Integer Y coordinate.
const Y: u32 = 32;

/// Integer X coordinate.
const X: u32 = 36;

/// Next task in the ghost list.
const NEXT_GHOST: u32 = 116;

/// Movement speed word.
const SPEED: u32 = 58;

/// Task name, whose first word also selects ghost kind.
const NAME: u32 = 20;

/// Signed relative pointer to replaced task.
const REPLACEMENT_OFFSET: u32 = 26;

/// Setup countdown word.
const SETUP_TIMER: u32 = 124;

/// Low colour byte.
const COLOUR_BYTE: u32 = 51;

/// Y divided by eight.
const TILE_Y: u32 = 88;

/// Negated X divided by eight.
const TILE_X: u32 = 89;

pub const HANDLERS: &[Native] = &[
    Native::new(0x88bc8, begin_effect),
    Native::new(0x88cb8, continue_effect),
    Native::new(0x88d6c, align_begin),
    Native::new(0x88e96, align_move),
    Native::new(0x88ed8, exit_turn),
    Native::new(0x88fd2, exit_move),
    Native {
        inherited: ncv2_core::system::Residue {
            d: [0, 0, 0, 0, 65535, 65535, 0, 0],
            ..ncv2_core::system::Residue::NONE
        },
        ..Native::new(0x88dd6, align_turn)
    },
    Native::new(0x88384, setup),
    Native::new(0x88856, release),
    Native::new(0x889e6, retry),
    Native::new(0x88a40, idle),
    Native::new(0x88d2c, effect),
];

/// Routine `0x88a40`: parked entry controller.
pub fn idle(_: &mut Machine, _: &Program, _: u32) {}

/// Routine `0x88d2c`: blink and rotate sprite bytes while the parent animates.
pub fn effect(m: &mut Machine, _: &Program, t: u32) {
    let r = &mut m.ram;
    let parent = r.l(t + tasks::fields::PARENT);
    if r.l(parent + tasks::fields::HANDLER) != PARENT_ANIMATION {
        tasks::kill(r, t).expect("entry effect has no children");
        return;
    }
    r.set_w(t + VISIBLE, !r.w(t + VISIBLE));
    r.set_w(t + COLOUR, r.w(t + COLOUR).wrapping_add(1) & 15);
    let old = r.b(t + DELAY);
    r.set_b(t + DELAY, old.wrapping_sub(1));
    // BLE uses N xor V after byte subtraction, including the 0x80 boundary.
    if old as i8 > 1 {
        return;
    }
    r.set_b(t + DELAY, r.b(t + PERIOD));
    let frames = r.l(t + FRAMES).rotate_left(8);
    r.set_b(t + CODE, frames as u8);
    r.set_l(t + FRAMES, frames);
}

/// Routine 0x88856: allocate the fifth ghost when the release gate reaches eight.
pub fn release(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(RELEASE_GATE) != 8 {
        return;
    }
    m.ram.set_w(RELEASE_GATE, 12);
    if spawn_extra(m, p, t, 0x889b8, 0x888ee).is_none() {
        return;
    }
    m.ram.set_b(FIRST_RELEASE, 1);
    let count = m.ram.w(RELEASE_COUNT).wrapping_sub(1);
    m.ram.set_w(RELEASE_COUNT, count);
    m.ram
        .set_l(t + HANDLER, if count == 0 { 0x88a40 } else { 0x889e6 });
    if count != 0 {
        retry(m, p, t);
    }
}

/// Routine 0x889e6: wait for the current release and find a ghost to replace.
pub fn retry(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.l(EXTRA_GHOST) != 0
        || [0x406f90, 0x406f94, 0x406f40]
            .iter()
            .any(|&a| m.ram.w(a) as i16 > 0)
    {
        return;
    }
    let mut flags = m.ram.w(RELEASE_MASK);
    for i in 0..4 {
        let slot = p.l(0x8a790 + 4 * i);
        let old = m.ram.l(slot);
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(flags & 15);
        if flags & 15 != 0 {
            m.residue.d[1] = old;
            if old != 0 && (m.ram.w(old + NAME) as i16) < 16 {
                let Some(c) = spawn_extra(m, p, t, 0x88b90, 0x88ac6) else {
                    return;
                };
                m.ram.set_w(REPLACED_KIND, m.ram.w(old + NAME));
                m.ram
                    .set_w(c + REPLACEMENT_OFFSET, c.wrapping_sub(old) as u16);
                m.ram.set_b(FIRST_RELEASE, 0);
                let count = m.ram.w(RELEASE_COUNT).wrapping_sub(1);
                m.ram.set_w(RELEASE_COUNT, count);
                if count == 0 {
                    m.ram.set_l(t + HANDLER, 0x88a40);
                }
                return;
            }
        }
        flags >>= 4;
    }
    m.ram.set_l(t + HANDLER, 0x88a40);
}

/// Routines 0x8886a/0x88a42: common extra-ghost construction (inferred).
fn spawn_extra(m: &mut Machine, p: &Program, t: u32, name: u32, text: u32) -> Option<u32> {
    let Some(c) = tasks::spawn(&mut m.ram, t, 3) else {
        crate::task::overflow(m, p, t);
        return None;
    };
    let r = &mut m.ram;
    r.set_l(r.l(GHOST_TAIL) + 116, c);
    r.set_l(GHOST_TAIL, c);
    r.set_l(c + NEXT_GHOST, 0);
    r.set_l(EXTRA_GHOST, c);
    r.set_l(c + HANDLER, 0x88bc8);
    r.set_w(c + Y, r.w(SPAWN_Y));
    let spacing = r.w(SPACING);
    let half = ((spacing as i16) >> 1) as u16;
    let x = r.w(SPAWN_X).wrapping_sub(spacing).wrapping_sub(half);
    r.set_w(c + X, x);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(half);
    if x as i16 >= 0 {
        crate::vdp::set(m, 1, 3);
        crate::vdp::set(m, 0, 29);
        crate::vdp::write_tiles_up(
            m,
            (text..)
                .map(|a| p.b(a))
                .take_while(|&b| b != crate::vdp::END),
        );
    }
    let r = &mut m.ram;
    for (f, v) in [
        (40, 8),
        (42, 8),
        (52, 8),
        (92, 295),
        (46, 255),
        (44, 1),
        (60, 0),
        (62, 65535),
        (80, 1024),
        (82, 1024),
    ] {
        r.set_w(c + f, v);
    }
    r.set_l(c + 120, 0x8eb22);
    r.set_b(c + 94, 0);
    let colours = r.l(PALETTES) + 6;
    r.set_b(
        c + COLOUR_BYTE,
        if colours < 0x100000 {
            p.b(colours)
        } else {
            r.b(colours)
        },
    );
    for (f, v) in [(85, 224), (64, 2), (65, 2)] {
        r.set_b(c + f, v);
    }
    r.set_w(c + SPEED, r.w(EXTRA_SPEED));
    r.set_b(c + TILE_Y, (r.w(c + Y) >> 3) as u8);
    r.set_b(c + TILE_X, (x.wrapping_neg() >> 3) as u8);
    r.set_w(c + NAME, 16);
    if r.b(ncv2_core::system::global(195)) & 4 == 0 {
        let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
            p.b(0x1481e + i as u32)
        }));
        ncv2_core::sound::request(r, &channels, 0x4164);
    }
    r.set_l(c + NAME, p.l(name));
    r.set_l(c + 24, p.l(name + 4));
    Some(c)
}

/// Routine 0x88384: locate the maze's ghost marker and construct its four ghosts.
pub fn setup(m: &mut Machine, p: &Program, t: u32) {
    for i in 0..5 {
        m.ram.set_l(0x406e90 + 4 * i, 0x4080c8);
    }
    if m.ram.w(ROUND) == 23 {
        special_setup(m, p, t);
        return;
    }
    let timer = m.ram.w(t + SETUP_TIMER).wrapping_sub(1);
    m.ram.set_w(t + SETUP_TIMER, timer);
    if timer != 0 {
        return;
    }
    // 0x883d2 is reached only after the countdown, outside round 23.
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | 224;
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | 248;
    m.ram.set_w(SPACING, 16);
    let mut marker = None;
    for i in 0..1216 {
        let code = m.ram.b(0x407012 + i) & 248;
        if code == 224 {
            m.ram.set_w(SPACING, 0xfff0);
        }
        if code == 240 {
            marker = Some(i);
            break;
        }
    }
    let Some(index) = marker else {
        crate::vdp::set(m, 1, 8);
        crate::vdp::set(m, 0, 29);
        crate::vdp::write_tiles_up(
            m,
            (0x8842a..)
                .map(|a| p.b(a))
                .take_while(|&b| b != crate::vdp::END),
        );
        panic!("original missing-marker diagnostic loops forever at 0x8843c");
    };
    let y = ((index & 31) * 8 + 4) as u16;
    let spacing = m.ram.w(SPACING);
    let mut x = 8u16.wrapping_sub(((index & 0xffe0) >> 2) as u16);
    if spacing as i16 <= 0 {
        x = x.wrapping_sub(16);
    }
    m.residue.d[4] = (m.residue.d[4] & 0xffff0000) | u32::from(y);
    m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(x);
    m.ram.set_w(SPAWN_Y, y);
    m.ram.set_w(SPAWN_X, x);
    for (a, v) in [(0x406f7d, 240), (0x406f7e, 255), (0x406f7f, 255)] {
        m.ram.set_b(a, v);
    }
    for i in 0..4u32 {
        let Some(c) = tasks::spawn(&mut m.ram, t, 3) else {
            crate::task::overflow(m, p, t);
            return;
        };
        let r = &mut m.ram;
        if i == 0 {
            r.set_l(GHOST_HEAD, c);
        } else {
            r.set_l(r.l(GHOST_TAIL) + 116, c);
        }
        r.set_l(GHOST_TAIL, c);
        r.set_l(c + NEXT_GHOST, 0);
        r.set_l(0x406e9c - 4 * i, c);
        r.set_l(c + HANDLER, 0x89890);
        r.set_w(
            c + Y,
            match i {
                0 => y.wrapping_add(8),
                1 => y.wrapping_sub(8),
                _ => y,
            },
        );
        r.set_w(
            c + X,
            match i {
                0 | 1 => x
                    .wrapping_sub(spacing)
                    .wrapping_sub(((spacing as i16) >> 1) as u16),
                2 => x.wrapping_sub(spacing),
                _ => x,
            },
        );
        for (f, v) in [
            (40, 8),
            (42, 8),
            (52, 8),
            (46, 100),
            (44, 1),
            (80, 1024),
            (82, 1024),
        ] {
            r.set_w(c + f, v);
        }
        if i < 3 {
            r.set_b(c + 85, 224);
        }
        r.set_b(c + COLOUR_BYTE, p.b(r.l(PALETTES) + 5 - i));
        r.set_b(c + 64, if i == 3 { 1 } else { 2 });
        r.set_b(c + 65, if i == 3 { 1 } else { 2 });
        r.set_w(c + 60, if i == 3 { 65535 } else { 0 });
        r.set_w(
            c + 62,
            if i < 2 {
                65535
            } else if i == 2 {
                1
            } else {
                0
            },
        );
        r.set_w(c + SPEED, r.w(0x406f5c - 2 * i));
        r.set_w(c + 92, [247, 271, 289, 295][i as usize]);
        r.set_b(c + 94, if i < 2 { 4 } else { 0 });
        r.set_b(c + TILE_Y, (r.w(c + Y) >> 3) as u8);
        r.set_b(c + TILE_X, (r.w(c + X).wrapping_neg() >> 3) as u8);
        let name = [0x8856e, 0x88666, 0x88754, 0x8883a][i as usize];
        r.set_w(c + NAME, 12 - 4 * i as u16);
        r.set_l(c + NAME, p.l(name));
        r.set_l(c + 24, p.l(name + 4));
        if i < 2 {
            m.residue.d[1] =
                (m.residue.d[1] & 0xffff0000) | u32::from(((spacing as i16) >> 1) as u16);
        }
    }
    m.ram.set_l(t + HANDLER, 0x88856);
    release(m, p, t);
}

/// Routine 0xb6d74: final-round object and controller initialization.
pub fn special_setup(m: &mut Machine, p: &Program, t: u32) {
    let channels = ncv2_core::sound::SoundChannels::from_table(std::array::from_fn(|i| {
        p.b(0x1481e + i as u32)
    }));
    ncv2_core::sound::stop(&mut m.ram, &channels, 385);
    let Some(c) = crate::task::spawn(m, p, t, 3, 0xb6e3e, 0xb6dea) else {
        return;
    };
    let r = &mut m.ram;
    for (f, v) in [
        (46, 79),
        (32, 124),
        (36, 32),
        (40, 32),
        (42, 48),
        (44, 3),
        (58, 768),
        (52, 1),
    ] {
        r.set_w(c + f, v);
    }
    r.set_b(c + COLOUR_BYTE, p.b(r.l(PALETTES) + 7));
    r.set_l(t + HANDLER, 0xb6e06);
    r.set_b(0x406eea, 0);
    for a in [0x406fcc, 0x406fd0, 0x406fd4, 0x406fd8] {
        r.set_l(a, 1);
    }
    r.set_w(0x406fca, 0);
}

/// Routine 0x88bc8: construct the two entry-effect children and select the first frame.
/// Both constructors (0x88892 and 0x88a6a) supply stream 0x8eb22 and
/// a zero timer. Later terminal records belong to continuation 0x88cb8.
pub fn begin_effect(m: &mut Machine, p: &Program, t: u32) {
    for i in 0..2 {
        let Some(c) = tasks::spawn(&mut m.ram, t, 3) else {
            crate::task::overflow(m, p, t);
            return;
        };
        let r = &mut m.ram;
        r.set_l(c + HANDLER, 0x88d2c);
        r.set_w(c + Y, r.w(t + Y));
        r.set_w(c + X, r.w(t + X));
        // Sprite data remains in the ROM; the four immediate bytes are
        // read from the immediate operands of the original initializer.
        for (j, at) in (if i == 0 {
            [0x88bec, 0x88bf2, 0x88bf8, 0x88bfe]
        } else {
            [0x88c62, 0x88c68, 0x88c6e, 0x88c74]
        })
        .into_iter()
        .enumerate()
        {
            r.set_b(c + 120 + j as u32, p.b(at + 1));
        }
        for (f, v) in [
            (50, i),
            (44, 2),
            (40, 16),
            (42, 16),
            (52, if i == 0 { 0 } else { 65535 }),
        ] {
            r.set_w(c + f, v);
        }
        r.set_b(c + 78, 1);
        r.set_b(c + 79, 2);
        r.set_w(t + 48, r.w(c + 48).wrapping_sub(if i == 0 { 1 } else { 0 }));
    }
    m.ram.set_l(t + HANDLER, 0x88cb8);
    continue_effect(m, p, t);
}

/// Routine 0x88cb8: consume entry records and switch to normal ghost motion.
pub fn continue_effect(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    r.set_b(t + 49, (r.w(t + X) & 511).wrapping_sub(220) as u8);
    let old = r.b(t + DELAY);
    r.set_b(t + DELAY, old.wrapping_sub(1));
    if old as i8 > 1 {
        return;
    }
    let stream = r.l(t + FRAMES);
    let attr = p.b(stream);
    if attr != 255 {
        for (f, i) in [(45, 0), (47, 1), (41, 2), (43, 3), (78, 4)] {
            r.set_b(t + f, p.b(stream + i));
        }
        r.set_l(t + FRAMES, stream + 5);
        return;
    }
    for (f, v) in [(54, 0), (95, 0)] {
        r.set_b(t + f, v);
    }
    for (f, v) in [(64, 3), (60, 1), (62, 0), (52, 1)] {
        r.set_w(t + f, v);
    }
    r.set_l(t + HANDLER, 0x898cc);
    crate::player_turn::effect(m, p, t);
    if m.ram.l(t + HANDLER) == crate::task::PARKED {
        return;
    }
    crate::ghost_sprite::update(m, p, t);
}

/// Routine 0x88d6c: choose the vertical entry direction.
pub fn align_begin(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let down = (r.w(t + Y) as i16) > (r.w(SPAWN_Y) as i16);
    r.set_w(t + 64, if down { 257 } else { 771 });
    r.set_l(t + FRAMES, if down { 0xffff8000 } else { 0x8000 });
    r.set_w(t + 34, 0);
    let target = (r.w(t + 46) & 240) + if down { 1 } else { 7 };
    r.set_w(t + 124, target);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(target);
    r.set_l(t + HANDLER, 0x88dd6);
    r.set_b(t + DELAY, 4);
    if r.w(t + Y) == r.w(SPAWN_Y) {
        align_arrived(m, p, t);
    } else {
        align_turn(m, p, t);
    }
}
/// Routine 0x88dd6: rotate toward the vertical entry direction.
pub fn align_turn(m: &mut Machine, p: &Program, t: u32) {
    if paused(m, p, t) {
        return;
    }
    let r = &mut m.ram;
    let delay = r.b(t + DELAY).wrapping_sub(1);
    r.set_b(t + DELAY, delay);
    if delay != 0 {
        refresh(m, p, t);
        return;
    }
    r.set_b(t + DELAY, 3);
    let mut code = r.w(t + 46);
    if r.w(SPACING) as i16 > 0 {
        code = code.wrapping_add(1);
        if code & 15 > 11 {
            code &= 240;
        }
    } else {
        code = code.wrapping_sub(1);
        if (code as i16) < 15 {
            code = (code.wrapping_add(1) & 15) + 11;
        }
    }
    r.set_w(t + 46, code);
    let target = r.w(t + 124);
    let bank = code & 240;
    let mut center = target;
    let mut next = m.residue.d[4] as u16;
    let mut prev = m.residue.d[5] as u16;
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(target & 240);
    if bank != target & 240 {
        center = (target & 15) | bank;
        next = center.wrapping_add(1);
        if next as i16 > 11 {
            next = 0;
            m.residue.d[4] = 0; // 0x88e66 MOVEQ clears the high word too.
        }
        next |= bank;
        prev = center.wrapping_sub(1);
        if (prev as i16) < 0 {
            prev = 11;
            m.residue.d[5] = 11; // 0x88e70 MOVEQ.
        }
        prev |= bank;
        m.residue.d[4] = (m.residue.d[4] & 0xffff0000) | u32::from(next);
        m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from(prev);
    }
    m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(center); // 0x88e46..0x88e5a.
    if [center, next, prev].contains(&code) {
        m.ram.set_l(t + HANDLER, 0x88e96);
        align_move(m, p, t);
    } else {
        refresh(m, p, t);
    }
}
/// Routine 0x88e96: move half a pixel toward the shared spawn Y.
pub fn align_move(m: &mut Machine, p: &Program, t: u32) {
    if paused(m, p, t) {
        return;
    }
    if m.ram.w(t + Y) == m.ram.w(SPAWN_Y) {
        align_arrived(m, p, t);
        return;
    }
    m.ram
        .set_l(t + Y, m.ram.l(t + Y).wrapping_add(m.ram.l(t + FRAMES)));
    state_sprite(m, p, t);
    crate::ghost_sprite::update(m, p, t);
}
/// Routine 0x88eca: begin the horizontal entry turn.
fn align_arrived(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_l(t + HANDLER, 0x88ed8);
    m.ram.set_b(t + DELAY, 4);
    exit_turn(m, p, t);
}
/// Routine 0x88ed8: rotate toward the horizontal release direction.
pub fn exit_turn(m: &mut Machine, p: &Program, t: u32) {
    if paused(m, p, t) {
        return;
    }
    let r = &mut m.ram;
    let old = r.b(t + DELAY);
    r.set_b(t + DELAY, old.wrapping_sub(1));
    if old as i8 > 1 {
        if r.w(0x406f94) != 0 {
            crate::ghost_sprite::special(m, p, t);
        }
        return;
    }
    r.set_b(t + DELAY, 3);
    let mut code = r.w(t + 46);
    let release = if r.w(SPACING) as i16 > 0 {
        if (9..=11).contains(&(code & 15)) {
            true
        } else {
            code = code.wrapping_add(1);
            if code & 15 > 11 {
                code &= 240;
            }
            r.set_w(t + 46, code);
            (9..=11).contains(&(code & 15)) || r.w(0x406f94) != 0
        }
    } else if code & 15 == 4 {
        r.w(0x406f94) != 0
    } else {
        code = code.wrapping_sub(1);
        if code & 15 == 15 {
            code = (code.wrapping_add(1) & 15) + 11;
        }
        r.set_w(t + 46, code);
        code & 15 == 4 || r.w(0x406f94) != 0
    };
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(code & 15);
    if !release {
        state_sprite(m, p, t);
        return;
    }
    m.ram
        .set_w(t + 64, if m.ram.w(SPACING) as i16 > 0 { 0 } else { 514 });
    m.ram.set_l(t + HANDLER, 0x88fd2);
    m.ram.set_w(t + 38, 0);
    exit_move(m, p, t);
}
/// Routine 0x88fd2: leave the entry lane and install normal movement.
pub fn exit_move(m: &mut Machine, p: &Program, t: u32) {
    if paused(m, p, t) {
        return;
    }
    let right = m.ram.w(SPACING) as i16 > 0;
    let target = m.ram.w(SPAWN_X).wrapping_add(if right { 65528 } else { 8 });
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(target);
    let x = m.ram.w(t + X) as i16;
    if (right && x < (target as i16)) || (!right && x > target as i16) {
        m.ram.set_l(
            t + X,
            m.ram
                .l(t + X)
                .wrapping_add(if right { 32768 } else { 0xffff8000 }),
        );
        state_sprite(m, p, t);
        crate::ghost_sprite::update(m, p, t);
        return;
    }
    let r = &mut m.ram;
    r.set_w(t + 38, 0);
    let kind = r.w(t + NAME);
    let speed = if kind as i16 >= 32 {
        let v = r
            .w(0x406f56 + u32::from(kind.wrapping_sub(32) >> 1))
            .wrapping_add(r.w(0x406f62));
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(v);
        v
    } else {
        r.w(0x406f56 + u32::from(kind >> 1))
    };
    r.set_w(t + SPEED, speed);
    r.set_w(t + 64, if right { 1 } else { 513 });
    r.set_w(t + 62, if right { 65535 } else { 1 });
    r.set_w(t + 80, 1024);
    r.set_w(t + 82, 1024);
    r.set_w(t + 60, 0);
    if kind == 12 && r.w(RELEASE_GATE) == 0 {
        r.set_w(RELEASE_GATE, 4);
    }
    r.set_l(t + HANDLER, 0x898cc);
    if kind == 16
        && r.b(t + 54) != 1
        && r.w(0x406f94) == 0
        && r.w(0x406ee2) == 0
        && r.b(0x4008c3) & 1 == 0
    {
        // Routine 0x14756 returns bit 15 when the channel already owns the sound.
        let channel = p.b(0x1481e + 345);
        if r.w(0x400100 + u32::from(channel) * 2) & 0x8000 == 0 {
            crate::ghost_sprite::sound(m, p, 345, 0);
        }
    }
}
/// Routine 0x88dd6/0x88e96/0x88ed8/0x88fd2: phase gates.
fn paused(m: &mut Machine, p: &Program, t: u32) -> bool {
    match m.ram.w(0x406ee2) {
        8 => true,
        12 => {
            crate::ghost_sprite::depart(m, p, t);
            true
        }
        _ => false,
    }
}
/// Routine 0x88df2: choose the special or ordinary state sprite update.
fn refresh(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.w(0x406f94) != 0 {
        crate::ghost_sprite::special(m, p, t);
    } else {
        state_sprite(m, p, t);
    }
}
/// Routine 0x8911c: swap desired ghost state and convert its sprite code.
pub fn state_sprite(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    let state = r.b(t + 54);
    if state == 2 {
        return;
    }
    if state != r.b(t + 95) {
        let desired = r.b(t + 95);
        r.set_b(t + 54, desired);
        r.set_b(t + 95, state);
        m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(desired);
        if desired == 1 {
            let colour = r.l(PALETTES) + 6;
            r.set_b(
                t + 51,
                if colour < 0x100000 {
                    p.b(colour)
                } else {
                    r.b(colour)
                },
            );
            r.set_b(t + 98, 1);
            convert_sprite(m, p, t, true);
        }
    }
    restore_state(m, p, t);
}
/// Routine 0x891fa: restore the saved state when frightened time expires.
pub fn restore_state(m: &mut Machine, p: &Program, t: u32) {
    let r = &mut m.ram;
    if r.b(t + 54) == 1 && r.w(0x406f90) == 0 {
        r.set_b(t + 54, r.b(t + 95));
        let kind = r.w(t + NAME);
        let index = if kind as i16 >= 32 {
            kind.wrapping_sub(32)
        } else {
            kind
        };
        let colour = r.l(PALETTES) + u32::from((index >> 2) + 2);
        r.set_b(
            t + 51,
            if colour < 0x100000 {
                p.b(colour)
            } else {
                r.b(colour)
            },
        );
        convert_sprite(m, p, t, false);
        m.ram.set_b(t + 100, 0);
        m.ram.set_b(t + 99, 0);
    }
}
/// Routines 0x89154/0x89232: preserve frame number while changing sprite bank.
fn convert_sprite(m: &mut Machine, p: &Program, t: u32, frightened: bool) {
    let r = &mut m.ram;
    let code = r.w(t + 46);
    let bank = code & 240;
    let kind = r.w(t + NAME);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(bank);
    if r.w(t + 44) >= 2 && kind > 16 {
        // 0x891c0/0x892a2 dispatch through the combined-frame converters.
        let value = if frightened {
            u16::from(p.b(0x892fa + u32::from(code & 31)))
        } else if code as i16 >= 192 {
            let reduced = if code >= 231 { (code & 7) + 16 } else { code } & 31;
            if reduced <= 11 {
                reduced.wrapping_add(p.w(0x89372 + u32::from(kind - 32)))
            } else {
                reduced
            }
        } else {
            code
        };
        m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | u32::from(value);
    }
    let new = match r.w(t + 44) {
        0 => {
            if frightened {
                code & 15
            } else {
                code
            }
        }
        1 => {
            if bank == 128 {
                if frightened {
                    if kind as i16 >= 16 { 131 } else { 130 }
                } else if kind as i16 >= 16 {
                    132
                } else {
                    128
                }
            } else {
                (code & 15)
                    | if frightened {
                        if kind as i16 >= 16 { 176 } else { 144 }
                    } else if kind as i16 >= 16 {
                        160
                    } else {
                        96
                    }
            }
        }
        _ => {
            if frightened && kind > 16 {
                // 0x892e6: combined ghosts use a ROM frame conversion.
                // A zero table byte leaves D0's masked frame unchanged.
                let frame = p.b(0x892fa + u32::from(code & 31));
                if frame == 0 {
                    code & 15
                } else {
                    u16::from(frame)
                }
            } else if !frightened && kind > 16 {
                let mut frame = code;
                // 0x8931a leaves D0 unchanged unless its reduced frame is <= 11.
                if (code as i16) >= 192 {
                    let adjusted = if code >= 231 { (code & 7) + 16 } else { code } & 31;
                    if (adjusted as i16) <= 11 {
                        frame = adjusted.wrapping_add(p.w(0x89372 + u32::from(kind - 32)));
                    }
                }
                frame
            } else {
                (code & 7)
                    | if frightened {
                        if kind < 16 { 208 } else { 224 }
                    } else if kind < 16 {
                        152
                    } else {
                        216
                    }
            }
        }
    };
    r.set_w(t + 46, new);
    for f in [104, 112] {
        r.set_w(t + f, 0);
    }
    r.set_l(t + 108, 0);
    r.set_w(t + 106, 32767);
}
