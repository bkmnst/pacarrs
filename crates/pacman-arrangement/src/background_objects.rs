//! Diagonally scrolling objects (role inferred), routines 0xb6bc6 and
//! 0xb6e3c. Positions, visibility and animation fields are verified against
//! the original. This family belongs to Pac-Man Arrangement's closure.
use crate::{Native, program::Program};
use ncv2_core::system::Machine;

pub const HANDLERS: &[Native] = &[Native::new(0xb6bc6, scroll), Native::new(0xb6e3c, parked)];
/// Fixed-point object coordinates (integer word followed by fraction).
const Y: u32 = 32;
const X: u32 = 36;
/// Current pair offset into the animation table, and frame countdown.
const FRAME: u32 = 74;
const TIMER: u32 = 76;
/// Object code, palette byte and visibility word.
const CODE: u32 = 47;
const COLOUR: u32 = 51;
const VISIBLE: u32 = 52;

/// Routine 0xb6bc6: scroll half a pixel, clip, then advance animation.
pub fn scroll(m: &mut Machine, p: &Program, t: u32) {
    let y = m.ram.l(t + Y).wrapping_sub(0x8000);
    let x = m.ram.l(t + X).wrapping_sub(0x8000);
    m.ram.set_l(t + Y, y);
    m.ram.set_l(t + X, x);
    let y = m.ram.w(t + Y) & 511;
    m.ram.set_w(t + Y, y);
    m.residue.d[4] = (m.residue.d[4] & 0xffff0000) | u32::from(y);
    let mut x = m.ram.w(t + X);
    if (x as i16) <= -296 {
        x = x.wrapping_add(512);
        m.ram.set_w(t + X, x);
    }
    m.ram.set_w(
        t + VISIBLE,
        u16::from((x as i16) <= 44 && (24..=304).contains(&y)),
    );
    let old_timer = m.ram.w(t + TIMER);
    let timer = old_timer.wrapping_sub(1);
    m.ram.set_w(t + TIMER, timer);
    if old_timer as i16 > 1 {
        return;
    }
    let mut frame = m.ram.w(t + FRAME).wrapping_add(2);
    let mut code = p.b(0xb6d26u32.wrapping_add_signed(i32::from(frame as i16)));
    if code == 0 {
        frame = 0;
        code = p.b(0xb6d26);
    }
    m.residue.d[1] = (m.residue.d[1] & 0xffffff00) | u32::from(code);
    m.ram.set_b(t + CODE, code);
    m.ram.set_b(t + COLOUR, p.b(0xb6d27 + u32::from(frame)));
    m.ram.set_w(t + FRAME, frame);
    m.ram.set_w(t + TIMER, 16);
}

/// Routine 0xb6e3c: retain the task without changing its state.
pub fn parked(_: &mut Machine, _: &Program, _: u32) {}
