//! Intermission scene completion and effects (inferred), 0x87052..0x87b72.
use crate::{Native, program::Program, round_items, round_video, vdp};
use ncv2_core::system::{Machine, global};

pub const HANDLERS: &[Native] = &[
    Native::new(0x86e76, reset_scene),
    Native::new(0x86ea0, reset_scene_children),
    Native::new(0x87052, finish),
    Native::new(0x87976, spin_init),
    Native::new(0x87996, spin),
    Native::new(0x87a12, wipe),
    Native::new(0x87a98, patterned_wipe),
    Native::new(0x87b32, blink),
    Native::new(0x87b72, parked),
];
/// Round number, compared as a signed word by the scene controller.
const ROUND: u32 = 0x406ee4;
/// Task's expected remaining child count.
const EXPECTED_CHILDREN: u32 = 124;

/// Routine 0x87052: clear the overlay and advance once the scene children finish.
pub fn finish(m: &mut Machine, p: &Program, t: u32) {
    if (m.ram.w(ROUND) as i16) < 22 {
        m.ram.set_w(global(60), 16);
        m.ram.set_w(global(62), 16);
        score_screen(m, p);
    }
    if m.ram.w(t + 16) != m.ram.w(t + EXPECTED_CHILDREN) {
        return;
    }
    for (offset, value) in [
        (106, 0),
        (118, 0),
        (124, 1),
        (126, 0),
        (68, 288),
        (70, 223),
        (128, 1),
        (130, 0),
        (134, 4),
        (136, 4),
        (68, 497),
        (70, 235),
    ] {
        m.ram.set_w(global(offset), value);
    }
    score_screen(m, p);
    next_round(m, p, t);
}
/// Routines 0x8706a/0x8713c and continuations 0x8709e/0x87170.
fn score_screen(m: &mut Machine, p: &Program) {
    vdp::set(m, 1, 2);
    vdp::set(m, 0, 20);
    vdp::text_up(m, p, 0x87474);
    for row in (0..32).rev() {
        vdp::set(m, 0, row);
        vdp::set(m, 1, 132);
        for _ in 0..32 {
            m.vdp.write(0, 255);
        }
    }
    vdp::set(m, 1, 3);
    vdp::set(m, 0, 19);
    round_items::digits(m, m.ram.l(0x40814a));
    m.residue.d[5] = u32::MAX;
    m.residue.d[6] = 65535;
    m.residue.d[7] = 65535;
}
/// Routine 0x9da94: clear the three maps and initialize the following round.
fn next_round(m: &mut Machine, p: &Program, t: u32) {
    for (end, length) in [(0x4074d2, 1216), (0x407992, 1216), (0x407a4c, 1500)] {
        for a in end - length..end {
            m.ram.set_b(a, 0);
        }
    }
    m.ram.set_w(ROUND, m.ram.w(ROUND).wrapping_add(1));
    round_video::clear(m);
    m.ram.set_w(global(72), 65535);
    for a in 0x406b00..0x406b20 {
        m.ram.set_b(a, 0);
    }
    if m.ram.w(global(182)) == 0 {
        for i in [0, 1, 3, 16, 17, 19] {
            m.ram.set_b(0x406b00 + i, 128);
        }
        m.ram.set_w(global(194), 0);
    }
    for a in [
        0x406fde, 0x406ff2, 0x406fa4, 0x406fa6, 0x406fc4, 0x406f34, 0x406f36, 0x406f38, 0x406f3e,
        0x406f42, 0x406fe0, 0x406f90, 0x406f40, 0x406f94, 0x406fc6,
    ] {
        m.ram.set_w(a, 0);
    }
    m.ram.set_w(0x406f48, 65535);
    m.ram.set_w(0x406fa8, 8);
    m.ram.set_w(
        0x406f3c,
        p.w(if (m.ram.w(ROUND) as i16) < 11 {
            0xb1c7a
        } else {
            0xb1c64
        }),
    );
    for a in [0x406e80, 0x406e84, 0x406e88, 0x406e8c] {
        m.ram.set_l(a, 0);
    }
    m.ram.set_l(t + 32, m.ram.l(t + 28));
    m.ram.set_l(t + 28, 0x9ddc6);
    m.ram.set_w(t + 40, 1);
    m.residue.d = [0; 8];
    m.residue.d[7] = 65535;
}

/// Sprite integer/fractional coordinates.
const Y: u32 = 32;
const X: u32 = 36;
/// Sprite tile code and visibility.
const CODE: u32 = 46;
/// Unsigned vertical speed in the spinning state.
const SPEED: u32 = 58;
/// Integer vertical destination.
const TARGET: u32 = 66;
/// Enables reversal of the animation direction.
const REVERSE: u32 = 74;
/// Animation byte countdown and reload value.
const DELAY: u32 = 78;
const RELOAD: u32 = 79;
/// Animation step, tile base and frame index (reused by drawing effects).
const STEP: u32 = 120;
const BASE: u32 = 122;
const FRAME: u32 = 124;

/// Routine 0x87976: initialize the twelve-frame spinning effect (inferred).
pub fn spin_init(m: &mut Machine, p: &Program, t: u32) {
    m.ram.set_w(t + BASE, m.ram.w(t + CODE) & 240);
    m.ram.set_l(t + 28, 0x87996);
    m.ram.set_w(t + FRAME, 4);
    m.ram.set_b(t + DELAY, m.ram.b(t + RELOAD));
    spin(m, p, t);
}
/// Routine 0x87996: move with unsigned acceleration and cycle sprite frames.
pub fn spin(m: &mut Machine, _: &Program, t: u32) {
    let speed = u32::from(m.ram.w(t + SPEED)) << 8;
    let y = m.ram.l(t + Y).wrapping_add(speed);
    if ((y >> 16) as i16) > (m.ram.w(t + TARGET) as i16) {
        m.ram.set_w(t + Y, m.ram.w(t + TARGET));
    } else {
        m.ram.set_l(t + Y, y);
        m.ram.set_l(t + X, m.ram.l(t + X).wrapping_add(49152));
        m.ram.set_w(t + SPEED, m.ram.w(t + SPEED).wrapping_sub(8));
    }
    m.residue.d[1] = speed;
    let delay = m.ram.b(t + DELAY).wrapping_sub(1);
    m.ram.set_b(t + DELAY, delay);
    if delay != 0 {
        return;
    }
    m.ram.set_b(t + DELAY, m.ram.b(t + RELOAD));
    let frame = m.ram.w(t + FRAME).wrapping_add(m.ram.w(t + STEP));
    let wrapped = !(0..=11).contains(&(frame as i16));
    let frame = if (frame as i16) > 11 {
        0
    } else if (frame as i16) < 0 {
        11
    } else {
        frame
    };
    m.ram.set_w(t + FRAME, frame);
    let code = frame.wrapping_add(m.ram.w(t + BASE));
    m.ram.set_w(t + CODE, code);
    m.residue.d[1] = if wrapped {
        u32::from(code)
    } else {
        (speed & 0xffff0000) | u32::from(code)
    };
    if m.ram.w(t + REVERSE) != 0 && frame == 4 && (m.ram.w(global(1202)) as i16) < 8192 {
        m.ram.set_w(t + STEP, m.ram.w(t + STEP).wrapping_neg());
    }
}

/// Routine 0x87a12: reveal a ROM tile ramp on consecutive columns (inferred).
pub fn wipe(m: &mut Machine, p: &Program, t: u32) {
    if !draw_tick(m, t) {
        return;
    }
    let origin = m.ram.w(t + REVERSE).wrapping_sub(29);
    vdp::set(m, 1, m.ram.b(t + STEP + 1));
    for _ in 0..=m.ram.w(t + BASE) {
        vdp::set(m, 0, 130);
        let mut index = origin;
        for _ in 0..28 {
            index = index.wrapping_add(1);
            if (index as i16) < 0 {
                m.vdp.read(0);
            } else {
                index = index.min(13);
                m.vdp.write(0, p.b(0x87a8a + u32::from(index)));
            }
        }
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(index);
        m.vdp.write(5, 1);
        let column = m.vdp.read(4).wrapping_add(1);
        m.vdp.write(4, column);
    }
    m.residue.d[5] = 65535;
    m.residue.d[6] = 13;
    m.residue.d[7] = (m.residue.d[7] & 0xffff0000) | 65535;
    if (m.ram.w(t + REVERSE) as i16) >= 364 {
        remove(m, t);
    }
}
/// Shared byte countdown and signed expiry used by 0x87a12/0x87a98.
fn draw_tick(m: &mut Machine, t: u32) -> bool {
    let old = m.ram.b(t + DELAY);
    let count = old.wrapping_sub(1);
    m.ram.set_b(t + DELAY, count);
    if (old as i8) > 1 {
        return false;
    }
    m.ram.set_b(t + DELAY, m.ram.b(t + RELOAD));
    m.ram
        .set_w(t + REVERSE, m.ram.w(t + REVERSE).wrapping_add(1));
    true
}
/// Native system routine 0x344c; these effect objects have no child tasks.
fn remove(m: &mut Machine, t: u32) {
    if ncv2_core::system::tasks::kill(&mut m.ram, t).is_err() {
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x344c });
    }
}

/// Routine 0x87a98: reveal alternating ROM patterns on selected columns.
pub fn patterned_wipe(m: &mut Machine, p: &Program, t: u32) {
    if !draw_tick(m, t) {
        return;
    }
    let origin = m.ram.w(t + REVERSE).wrapping_sub(29);
    let columns = m.ram.w(t + STEP);
    for column in 0..=columns {
        vdp::set(m, 1, p.b(0x87b18 + u32::from(column)));
        vdp::set(m, 0, 130);
        let mut index = origin;
        for _ in 0..28 {
            index = index.wrapping_add(1);
            if (index as i16) < 0 {
                m.vdp.read(0);
            } else {
                index = index.min(16);
                let table = if (columns - column) & 1 != 0 {
                    0x87b20
                } else {
                    0x87b29
                };
                m.vdp.write(0, p.b(table + u32::from(index >> 1)));
            }
        }
        m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(index);
    }
    m.residue.d[5] = 65535;
    m.residue.d[6] = 16;
    m.residue.d[7] = (m.residue.d[7] & 0xffff0000) | 65535;
    if (m.ram.w(t + REVERSE) as i16) >= 224 {
        remove(m, t);
    }
}

/// Visibility word toggled by the blinking movement effect.
const VISIBLE: u32 = 52;
/// Signed speed used by blinking movement.
const BLINK_SPEED: u32 = 60;
/// Routine 0x87b32: blink while moving to a signed integer destination.
pub fn blink(m: &mut Machine, _: &Program, t: u32) {
    m.ram.set_w(t + VISIBLE, !m.ram.w(t + VISIBLE));
    let speed = i32::from(m.ram.w(t + BLINK_SPEED) as i16) << 8;
    m.ram
        .set_l(t + Y, m.ram.l(t + Y).wrapping_add(speed as u32));
    let target = m.ram.w(t + TARGET);
    m.residue.d[1] = (m.residue.d[1] & 0xffff0000) | u32::from(target);
    let position = m.ram.w(t + Y) as i16;
    if if speed > 0 {
        (target as i16) > position
    } else {
        (target as i16) < position
    } {
        return;
    }
    m.ram.set_w(t + Y, target);
    m.ram.set_l(t + 28, 0x87b72);
    if (m.ram.w(t + BLINK_SPEED) as i16) < 0 {
        remove(m, t);
    }
}

/// Routine 0x87b72: the parked effect performs no writes or register changes.
pub fn parked(_: &mut Machine, _: &Program, _: u32) {}

/// Routine 0x86e76: reset both scene planes after the transition delay.
pub fn reset_scene(m: &mut Machine, p: &Program, t: u32) {
    let delay = m.ram.w(t + 40).wrapping_sub(1);
    m.ram.set_w(t + 40, delay);
    if delay != 0 {
        return;
    }
    m.ram.set_l(t + 28, m.ram.l(t + 32));
    if ncv2_core::system::tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).is_err() {
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x34a2 });
        return;
    }
    for offset in [114, 116] {
        m.ram.set_w(global(offset), 0);
    }
    vdp::fill_name_plane(m, vdp::Plane::B, 255);
    m.ram.set_l(global(20), 0);
    reset_scene_children(m, p, t);
}

/// Routine 0x86ea0: remove scene children, reset the foreground and launch the next scene.
pub fn reset_scene_children(m: &mut Machine, p: &Program, t: u32) {
    if ncv2_core::system::tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t).is_err() {
        m.halt = Some(ncv2_core::system::Halt::CpuFault { address: 0x34a2 });
        return;
    }
    for (offset, value) in [(124, 1), (126, 0), (132, 0)] {
        m.ram.set_w(global(offset), value);
    }
    vdp::fill_name_plane(m, vdp::Plane::A, 255);
    for a in 0x406b04..0x406b10 {
        m.ram.set_b(a, 0);
    }
    for a in 0x406b14..0x406b20 {
        m.ram.set_b(a, 1);
    }
    m.ram.set_w(0x406f8a, 0);
    m.ram.set_b(0x406f89, 0);
    m.ram.set_b(0x406eea, 0);
    if m.ram.w(global(182)) != 0 {
        m.ram
            .set_w(ROUND, if m.ram.b(global(580)) & 1 != 0 { 7 } else { 17 });
    }
    vdp::set(m, 1, 2);
    vdp::set(m, 0, 20);
    vdp::text_up(m, p, 0x87474);
    begin_scene(m, p, t);
}

/// Routine 0x86f4c: clear the score overlay and start the next demonstration.
/// Includes constructors 0x3e378, 0x3e942 and 0x8eb96.
fn begin_scene(m: &mut Machine, p: &Program, t: u32) {
    for a in 0x406b00..0x406b10 {
        m.ram.set_b(a, 0);
    }
    for (offset, value) in [(60, 16), (62, 16), (64, 12), (66, 12)] {
        m.ram.set_w(global(offset), value);
    }
    for row in (0..32).rev() {
        vdp::set(m, 0, row);
        vdp::set(m, 1, 132);
        for _ in 0..32 {
            m.vdp.write(0, 255);
        }
    }
    vdp::set(m, 1, 3);
    vdp::set(m, 0, 19);
    m.residue.d[1] = 0;
    round_items::digits(m, m.ram.l(0x40814a));
    m.residue.d[5] = u32::MAX;
    m.residue.d[6] = 65535;
    m.residue.d[7] = 65535;
    let round = m.ram.w(ROUND);
    if ![0, 1, 22].contains(&round) {
        next_round(m, p, t);
        return;
    }
    m.ram.set_w(t + 124, m.ram.w(t + 16));
    let (handler, name) = match round {
        0 => (0x3e396, None),
        1 => (0x3e960, None),
        _ => (0x8ede2, Some(0x8ebbe)),
    };
    if let Some(c) = ncv2_core::system::tasks::spawn(&mut m.ram, t, 2) {
        m.ram.set_l(c + 28, handler);
        if let Some(name) = name {
            for i in 0..8 {
                m.ram.set_b(c + 20 + i, p.b(name + i));
            }
            for (end, length) in [(0x4074d2, 1216), (0x407992, 1216), (0x407a4c, 1500)] {
                for a in end - length..end {
                    m.ram.set_b(a, 0);
                }
            }
            m.residue.d = [0; 8];
        } else {
            m.ram.set_w(c + 62, round);
        }
    } else if round == 22 {
        crate::task::overflow(m, p, t);
    }
    m.ram.set_l(t + 28, 0x87052);
    finish(m, p, t);
}
