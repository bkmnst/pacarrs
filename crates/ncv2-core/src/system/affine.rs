//! Shared affine coefficients, routine 0x2d42, called by Arrangement effects.
use super::global;
use crate::Ram;
/// Signed division's low word, retaining the dividend when DIVS overflows.
fn quotient(n: i32, d: i16) -> i16 {
    let q = i64::from(n) / i64::from(d);
    if (-32768..=32767).contains(&q) {
        q as i16
    } else {
        n as i16
    }
}
/// Routine 0x2d42: publish matrix coefficients and translated origins.
/// Sine/cosine are the signed words returned by the shared routine 0x2bee.
pub fn update(ram: &mut Ram, sine: u16, cosine: u16) {
    let scale = ram.w(global(178)) as i16;
    let scale = if scale == 0 { 1 } else { scale };
    let sine = i32::from(sine as i16);
    let cosine = i32::from(cosine as i16);
    let sin8 = quotient(sine << 3, scale);
    let cos8 = quotient(cosine << 3, scale);
    ram.set_w(global(170), sin8 as u16);
    ram.set_w(global(172), sin8.wrapping_neg() as u16);
    ram.set_w(global(166), cos8 as u16);
    ram.set_w(global(168), cos8 as u16);
    let sin64 = i32::from(quotient(sine << 6, scale));
    let cos64 = i32::from(quotient(cosine << 6, scale));
    let y = ram.w(global(174));
    let x = ram.w(global(176));
    let cy = cos64.wrapping_mul(i32::from(y as i16)).wrapping_shl(2);
    let sx = sin64.wrapping_mul(i32::from(x as i16)).wrapping_shl(2);
    let cx = cos64.wrapping_mul(i32::from(x as i16)).wrapping_shl(2);
    let sy = sin64.wrapping_mul(i32::from(y as i16)).wrapping_shl(2);
    let y_origin = ((u32::from(y) << 16) as i32) >> 2;
    let x_origin = ((u32::from(x) << 16) as i32) >> 2;
    ram.set_l(
        global(158),
        (y_origin.wrapping_sub(cy.wrapping_add(sx)) >> 9) as u32,
    );
    ram.set_l(
        global(162),
        (x_origin.wrapping_sub(cx.wrapping_sub(sy)) >> 9) as u32,
    );
}
