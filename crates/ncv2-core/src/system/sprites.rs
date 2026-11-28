//! Objects and the sprite table (routine `0x13fd6`, the sprite-builder
//! task, spawned by `0x13fbe`).
//!
//! An *object* is a task of kind 3 ([`super::tasks::kind::OBJECT`]); the
//! scheduler lists the objects in run order at
//! [`super::tasks::vars::OBJECT_LIST`].  Each frame the builder sorts them
//! by priority (stable counting sort, invisible objects last) and writes up
//! to 64 sprites into the table the VBlank handler uploads.

use super::global;
use super::tasks::vars::{OBJECT_COUNT, OBJECT_LIST};
use super::video::SPRITES;
use crate::ram::Ram;

/// Object fields (offsets into the task block).
pub mod fields {
    /// Position: integer parts are the high words.
    pub const Y: u32 = 32;
    pub const X: u32 = 36;
    /// Pixel offsets subtracted from the position.
    pub const Y_OFFSET: u32 = 40;
    pub const X_OFFSET: u32 = 42;
    /// Bits 0-1: sprite flip/size attribute bits (R#-dependent).
    pub const ATTRIBUTES: u32 = 44;
    /// Sprite pattern code (byte).
    pub const CODE: u32 = 47;
    /// Sort key, 0 drawn first (byte).
    pub const PRIORITY: u32 = 49;
    /// Low nibble: palette group.
    pub const COLOUR: u32 = 50;
    /// Non-zero: drawn.
    pub const VISIBLE: u32 = 52;
}

/// Counting-sort buckets (257 words) and the sorted list.
pub const BUCKETS: u32 = 0x40_5100;
pub const SORTED: u32 = 0x40_4f00;
/// Scroll applied to all sprites.
pub const SCROLL_X: u32 = global(68);
pub const SCROLL_Y: u32 = global(70);
pub const MAX_SPRITES: u16 = 64;
/// Filler entry for unused sprites (Y bit 8 set: off screen).
pub const UNUSED_SPRITE: u32 = 0x0000_0100;

use fields::*;

/// Bucket of an object: its priority, or 255 when invisible.
fn bucket(ram: &Ram, object: u32) -> u32 {
    if ram.w(object + VISIBLE) == 0 {
        255
    } else {
        u32::from(ram.b(object + PRIORITY))
    }
}

/// Routine `0x13fd6`.
pub fn build(ram: &mut Ram) {
    let count = ram.w(OBJECT_COUNT);
    let mut list = OBJECT_LIST;
    if count >= 2 {
        for i in 0..257 {
            ram.set_w(BUCKETS + 2 * i, 0);
        }
        // Counts at BUCKETS + 2 + 2k, then running sums.
        let counts = BUCKETS + 2;
        for i in 0..u32::from(count) {
            let object = ram.l(OBJECT_LIST + 4 * i);
            let slot = counts + 2 * bucket(ram, object);
            ram.set_w(slot, ram.w(slot).wrapping_add(4));
        }
        for k in 0..255 {
            let sum = ram
                .w(counts + 2 * k + 2)
                .wrapping_add(ram.w(counts + 2 * k));
            ram.set_w(counts + 2 * k + 2, sum);
        }
        // Bucket k's next offset is the running sum of buckets < k.
        for i in 0..u32::from(count) {
            let object = ram.l(OBJECT_LIST + 4 * i);
            let slot = BUCKETS + 2 * bucket(ram, object);
            let offset = ram.w(slot);
            ram.set_w(slot, offset.wrapping_add(4));
            ram.set_l(SORTED + u32::from(offset), object);
        }
        list = SORTED;
    }
    let mut written = 0u16;
    let mut at = SPRITES;
    for i in 0..u32::from(count.min(MAX_SPRITES)) {
        let object = ram.l(list + 4 * i);
        if ram.w(object + VISIBLE) == 0 {
            continue;
        }
        let y = ram
            .w(SCROLL_Y)
            .wrapping_sub(ram.w(object + Y))
            .wrapping_sub(ram.w(object + Y_OFFSET));
        let x = ram
            .w(SCROLL_X)
            .wrapping_sub(ram.w(object + X))
            .wrapping_sub(ram.w(object + X_OFFSET));
        ram.set_b(at, y as u8);
        ram.set_b(at + 1, x as u8);
        let high = (ram.w(object + ATTRIBUTES).rotate_right(6) & 0x0c00)
            | (y & 0x100)
            | ((x & 0x100) << 1)
            | (ram.w(object + COLOUR).rotate_right(4) & 0xf000);
        ram.set_b(at + 2, (high >> 8) as u8);
        ram.set_b(at + 3, ram.b(object + CODE));
        at += 4;
        written += 1;
    }
    while written < MAX_SPRITES {
        ram.set_l(at, UNUSED_SPRITE);
        at += 4;
        written += 1;
    }
}

/// Routine 0x13fd6: build sprites and retain registers read by later tasks.
pub fn build_with_residue(machine: &mut super::Machine) {
    let count = machine.ram.w(OBJECT_COUNT);
    build(&mut machine.ram);
    let r = &machine.ram;
    let d = &mut machine.residue.d;
    if count >= 2 {
        // MOVEQ at 0x13ff4 clears the upper word too. The last sorting
        // iteration loads the bucket's offset before advancing it.
        let object = r.l(OBJECT_LIST + 4 * u32::from(count - 1));
        d[1] = u32::from(r.w(BUCKETS + 2 * bucket(r, object)).wrapping_sub(4));
    }
    let list = if count >= 2 { SORTED } else { OBJECT_LIST };
    for i in 0..u32::from(count.min(MAX_SPRITES)) {
        let object = r.l(list + 4 * i);
        if r.w(object + VISIBLE) != 0 {
            let x = r
                .w(SCROLL_X)
                .wrapping_sub(r.w(object + X))
                .wrapping_sub(r.w(object + X_OFFSET));
            d[1] = (d[1] & 0xffff0000) | u32::from((x & 0x100) << 1);
        }
    }
    // MOVE.W #256,D3 at 0x14082 is unconditional, including an empty list.
    d[3] = (d[3] & 0xffff0000) | 256;
    d[4] = (d[4] & 0xffff0000) | 0x0c00;
    d[5] = (d[5] & 0xffff0000) | 0xf000;
    d[7] = 256;
}
