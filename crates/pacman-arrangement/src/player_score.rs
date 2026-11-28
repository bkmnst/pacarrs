//! Player score display and round accounting, routine 0x906a0.
//! Meanings of the task-local counters are inferred from their transfers.
use crate::{Native, program::Program, root::vars, vdp};
use ncv2_core::system::{Machine, global, tasks};
/// Player index byte.
const PLAYER: u32 = 46;
/// Packed eight-digit BCD score and its previous snapshot.
const SCORE: u32 = 50;
const PREVIOUS: u32 = 54;
/// Round counters and previous counter snapshot.
const COUNT: u32 = 80;
const PREVIOUS_COUNT: u32 = 82;
const ROUND_COUNT: u32 = 84;
pub const HANDLERS: &[Native] = &[
    Native::new(0x906a0, display),
    Native::new(0x906aa, round_display),
];

/// Routine 0x906a0: draw eight score digits, or snapshot round deltas.
pub fn display(m: &mut Machine, p: &Program, t: u32) {
    update(m, p, t, true);
}
/// Routine 0x906aa: display scores without repeating the round snapshot.
pub fn round_display(m: &mut Machine, p: &Program, t: u32) {
    update(m, p, t, false);
}
/// Shared body of routines 0x906a0 and 0x906aa.
fn update(m: &mut Machine, p: &Program, t: u32, snapshot: bool) {
    let player = u32::from(m.ram.b(t + PLAYER));
    let phase = m.ram.w(vars::PHASE);
    if phase == 4 && snapshot {
        let base = if player == 0 { 0x406f0e } else { 0x406f12 };
        let r = &mut m.ram;
        let count = r.w(t + COUNT).wrapping_sub(r.w(t + PREVIOUS_COUNT));
        r.set_w(if player == 0 { base + 4 } else { base + 2 }, count);
        r.set_w(
            if player == 0 { base + 8 } else { base + 6 },
            r.w(t + ROUND_COUNT),
        );
        r.set_l(base - 4, r.l(t + SCORE));
        let mut borrow = false;
        for i in (0..4).rev() {
            let src = r.b(t + PREVIOUS + i);
            let dst = r.b(base - 4 + i);
            // SBCD performs decimal correction on the binary subtraction.
            let raw = i16::from(dst) - i16::from(src) - i16::from(borrow);
            let low = i16::from(dst & 15) - i16::from(src & 15) - i16::from(borrow);
            let corrected = raw - if low < 0 { 6 } else { 0 };
            borrow = corrected < 0;
            r.set_b(
                base - 4 + i,
                (corrected - if borrow { 96 } else { 0 }) as u8,
            );
        }
        r.set_l(t + PREVIOUS, r.l(t + SCORE));
        r.set_w(t + PREVIOUS_COUNT, r.w(t + COUNT));
        r.set_w(t + ROUND_COUNT, 0);
        r.set_l(t + 28, 0x906aa);
        return;
    }
    if phase == 20 {
        if m.ram.w(t + 16) as i16 > 0 {
            tasks::kill_descendants(&mut m.ram, p.bytes(0, 0x100000), t)
                .expect("player descendants");
        }
        return;
    }
    if m.ram.w(global(182)) != 0 {
        m.ram.set_b(vars::CREDIT_REDRAW + player, 1);
        m.residue.d[1] = vars::CREDIT_REDRAW + player;
        return;
    }
    let frame = m.ram.w(vars::FRAMES);
    if frame.wrapping_add(3) & 15 == 0 {
        vdp::set(m, 0, if player == 0 { 152 } else { 132 });
        vdp::set(m, 1, 2);
        for i in 0..3 {
            let tile = if frame & 16 == 0 {
                p.b(if player == 0 { 0x90860 } else { 0x90864 } + i)
            } else {
                255
            };
            m.vdp.write(vdp::PORT_NAME, tile);
        }
    }
    vdp::set(m, 1, 3);
    vdp::set(m, 0, if player == 0 { 29 } else { 9 });
    let score = m.ram.l(t + SCORE);
    let mut seen = 0u16;
    let mut last = 0;
    for digit in 0..8 {
        last = ((score >> (28 - digit * 4)) & 15) as u16;
        let tile = if digit < 7 && last == 0 && seen == 0 {
            255
        } else {
            if digit < 7 {
                seen |= last;
            }
            last as u8
        };
        m.vdp.write(vdp::PORT_NAME, tile);
        if digit < 7 {
            let pos = m.vdp.read(vdp::PORT_DATA).wrapping_sub(1);
            m.vdp.write(vdp::PORT_DATA, pos);
        }
    }
    m.residue.d[1] = u32::from(seen);
    m.residue.d[2] = (m.residue.d[2] & 0xffff0000) | u32::from(last);
}
