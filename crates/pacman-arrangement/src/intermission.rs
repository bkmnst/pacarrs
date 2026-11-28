//! Intermission display (inferred), routine 0x86978 and its shared text helpers.
//! Palette levels/commands at 0x406b00/0x406b22 and phase at 0x406ee2
//! are shared with the root and palette tasks.
use crate::{Native, program::Program, vdp};
use ncv2_core::system::{Machine, Residue, global, tasks::fields};

/// Task countdown for palette animation.
const TIMER: u32 = 74;
/// Index into the ROM palette-level sequence.
const FRAME: u32 = 76;
/// Saved handler restored after the scene transition.
const RETURN_HANDLER: u32 = 32;
/// Delay before resetting the scene.
const TRANSITION_DELAY: u32 = 40;
/// Palette animation levels in the ROM.
const LEVEL_TABLE: u32 = 0x86964;
/// Root frame clock.
const CLOCK: u32 = 0x406e66;
/// Demo palette countdown (name inferred).
const DEMO_TIMER: u32 = 0x406fdc;
/// Per-bank requested palette levels.
const LEVELS: u32 = 0x406b00;
/// Palette command stream.
const QUEUE: u32 = 0x406b22;
/// Root phase selector.
const PHASE: u32 = 0x406ee2;
/// Pending scene transition (inferred).
const TRANSITION: u32 = 0x406eec;

pub const HANDLERS: &[Native] = &[Native {
    inherited: Residue {
        d: [0, u32::MAX, 0, 0, 0, 0, 0, 0],
        ..Residue::NONE
    },
    ..Native::new(0x86978, display)
}];

/// Routines 0x8698c..0x86c16 and 0x871c0..0x873a0: positioned ROM text,
/// using the existing 0x841ce upward writer. All caller registers are saved.
fn text(m: &mut Machine, p: &Program, source: u32, x: u8, y: u8) {
    vdp::set(m, 1, x);
    vdp::set(m, 0, y);
    vdp::write_tiles_up(m, (source..).map(|a| p.b(a)).take_while(|&v| v != vdp::END));
}

/// Routine 0x86c6e with character lookup 0xb1aa6: display one score record.
fn record(m: &mut Machine, p: &Program, source: u32) {
    for i in 0..7 {
        let value = m.ram.b(source + i);
        if (value as i8) <= 9 {
            m.vdp.write(0, value.wrapping_add(192));
        }
        decrement(m, 1);
    }
    decrement(m, 2);
    for (offset, skip_space) in [(9, false), (14, true)] {
        for i in 0..3 {
            let value = p.b(0xb1ab0 + u32::from(m.ram.b(source + offset + i) & 127));
            if !skip_space || value != 49 {
                let (mapped, carry) = value.overflowing_add(192);
                m.vdp.write(
                    0,
                    if carry {
                        mapped.wrapping_sub(192)
                    } else {
                        mapped
                    },
                );
            }
            decrement(m, 1);
        }
        if !skip_space {
            decrement(m, 2);
        }
    }
    m.residue.d[7] = 65535;
}
/// Routine 0x86c7e and related port arithmetic: decrement selected R#0.
fn decrement(m: &mut Machine, by: u8) {
    let value = m.vdp.read(4).wrapping_sub(by);
    m.vdp.write(4, value);
}
/// Routine 0x871c0: credits and optional cabinet counter.
fn credits(m: &mut Machine, p: &Program) {
    text(m, p, 0x8741c, 36, 28);
    text(m, p, 0x8741c, 37, 28);
    let credit = m.ram.b(global(202));
    let price = m.ram.b(global(203));
    m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(price);
    if price == 255 {
        text(m, p, 0x8744c, 37, 28);
        return;
    }
    text(m, p, if credit < 2 { 0x87428 } else { 0x87434 }, 37, 28);
    vdp::set(m, 0, 20);
    vdp::set(m, 1, 37);
    m.vdp.write(0, credit);
    if price != 1 {
        m.vdp.write(5, 0);
        decrement(m, 1);
        let v = m.vdp.read(4) & 31;
        m.vdp.write(4, v);
        m.vdp.write(0, 50);
        m.vdp.write(5, 0);
        decrement(m, 1);
        let v = m.vdp.read(4) & 31;
        m.vdp.write(4, v);
        m.vdp.write(0, price);
    }
    let counter = m.ram.w(global(206));
    if counter != 0 {
        text(m, p, 0x87440, 36, 28);
        m.vdp.write(5, 0);
        let value = m.vdp.read(4).wrapping_add(3);
        m.vdp.write(4, value);
        let value = m.vdp.read(4) & 31;
        m.vdp.write(4, value);
        m.vdp.write(
            0,
            if (counter as i16) > 9 {
                9
            } else {
                counter as u8
            },
        );
    }
}
/// Routine 0x86e52: clear levels and arrange the one-tick scene transition.
pub fn transition(m: &mut Machine, t: u32) {
    for at in LEVELS..LEVELS + 16 {
        m.ram.set_b(at, 0);
    }
    m.ram
        .set_l(t + RETURN_HANDLER, m.ram.l(t + fields::HANDLER));
    m.ram.set_l(t + fields::HANDLER, 0x86e76);
    m.ram.set_w(t + TRANSITION_DELAY, 1);
}
/// Routine 0x86978: update debug scores, palette animation and credit text.
pub fn display(m: &mut Machine, p: &Program, t: u32) {
    if m.ram.b(global(37)) & 16 != 0 && m.ram.b(global(39)) & 16 != 0 {
        for (source, x) in [
            (0x869c0, 14),
            (0x86a08, 16),
            (0x86a50, 18),
            (0x86a98, 20),
            (0x86ae0, 22),
            (0x86b28, 15),
            (0x86b6c, 17),
            (0x86bb6, 19),
            (0x86c00, 21),
        ] {
            text(m, p, source, x, 87);
        }
        for (offset, x) in [(970, 17), (988, 19), (1006, 21)] {
            vdp::set(m, 1, x);
            vdp::set(m, 0, 83);
            record(m, p, global(offset));
        }
    }
    if m.ram.w(global(182)) != 0 {
        let timer = m.ram.w(DEMO_TIMER).wrapping_sub(1);
        m.ram.set_w(DEMO_TIMER, timer);
        if (timer as i16) < 0 {
            for i in 0..16 {
                m.ram.set_b(LEVELS + i, m.ram.b(LEVELS + i).wrapping_sub(4));
            }
            m.residue.d[7] = 65535;
            if m.ram.b(LEVELS) == 0 {
                m.ram.set_w(PHASE, 396);
            }
        }
    }
    let old = m.ram.w(t + TIMER);
    m.ram.set_w(t + TIMER, old.wrapping_sub(1));
    if (old as i16) <= 1 {
        let frame = m.ram.w(t + FRAME);
        let level = p.b(LEVEL_TABLE + u32::from(frame >> 1));
        for i in [1, 2, 9] {
            m.ram.set_b(LEVELS + i, level);
        }
        for (offset, colour) in [(0, 87), (8, 135)] {
            m.ram.set_w(QUEUE + offset, 4);
            m.ram.set_w(QUEUE + offset + 2, colour);
            m.ram.set_l(QUEUE + offset + 4, 0);
        }
        if level == 128 {
            m.ram.set_w(t + TIMER, 720);
            m.ram.set_w(t + FRAME, 0);
        } else {
            m.ram.set_w(t + FRAME, frame.wrapping_add(1));
        }
    }
    credits(m, p);
    let source = if m.ram.w(CLOCK) & 63 < 16 {
        0x86da0
    } else if m.ram.w(global(206)) == 0
        && (m.ram.b(global(202)) as i8) < (m.ram.b(global(203)) as i8)
        && m.ram.l(global(214)) == 0
        && m.ram.l(global(218)) == 0
    {
        0x87400
    } else {
        0x87458
    };
    text(m, p, source, 27, 28);
    if m.ram.w(TRANSITION) != 0 {
        transition(m, t);
    }
}
