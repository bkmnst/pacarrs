//! VDP shadows and their VBlank upload (routines `0x2720`, `0x28f6`,
//! `0x2a32`).
//!
//! Games set video globals (scroll positions, plane and colour modes, a
//! raster-split description); the `0x271a` task folds them into a register
//! shadow at [`SHADOW`] once per frame, and the VBlank interrupt uploads
//! the shadow, the sprite table at [`SPRITES`] and the palette groups
//! marked dirty in [`PALETTE_DIRTY`] from [`PALETTE`].
//!
//! YGV608 port numbers are those of `VdpPorts` (`0x800000 + 2 * port`).
//! The board's 8-bit ports sit on the high data byte, so word writes
//! deliver the high byte only; the shadow therefore keeps each register
//! value in the high byte of a word.

use super::{Machine, global};
use crate::ram::Ram;

/// Register shadow: scroll words (`+0..+20`), R#7..R#12 (`+20`), R#17..R#24
/// (`+32`), R#25..R#38 (`+48`).
pub const SHADOW: u32 = 0x40_5406;
/// R#6 shadow (high byte of the word).
pub const R6_SHADOW: u32 = 0x40_5304;
/// 64 sprites x 4 bytes, uploaded verbatim.
pub const SPRITES: u32 = 0x40_5306;
/// 16 groups of 16 colours x 3 bytes.
pub const PALETTE: u32 = 0x40_9000;
/// Bit `g` set: upload palette group `g` at the next VBlank.
pub const PALETTE_DIRTY: u32 = global(72);
/// CUSKEY gfx bank source (written to `0xc3ff0c`).
pub const GFX_BANK: u32 = global(46);

const PORT_SPRITE: u8 = 1;
const PORT_SCROLL: u8 = 2;
const PORT_PALETTE: u8 = 3;
const PORT_REGISTER_DATA: u8 = 4;
const PORT_REGISTER_SELECT: u8 = 5;
/// Register select flags: auto-increment on write and on read.
const AUTOINC: u8 = 0xc0;

fn g(ram: &Ram, offset: u32) -> u16 {
    ram.w(global(offset))
}

/// Routine `0x2720`: build the register shadow from the video globals.
pub fn build_shadow(ram: &mut Ram) {
    let mut words: Vec<u16> = Vec::with_capacity(48);
    // Plane A then plane B: two scroll pairs (low byte, high byte) and a
    // scaled value for the raster scroll table.
    for (first, second, scaled) in [(62, 60, 52), (66, 64, 56)] {
        for offset in [first, second] {
            let value = g(ram, offset);
            words.push(value << 8);
            words.push(value);
        }
        let long = ram.l(global(scaled));
        let shift = if scaled == 52 && g(ram, 106) == 3 {
            8
        } else {
            7
        };
        words.push((long >> shift) as u16);
    }
    ram.set_w(R6_SHADOW, (ram.l(global(48)) >> 5) as u16);

    let bits = |ram: &Ram, offset: u32, mask: u16, shift: u32| (g(ram, offset) & mask) << shift;
    let registers_7_12: [u16; 6] = [
        bits(ram, 44, 1, 0) | bits(ram, 106, 3, 1) | bits(ram, 156, 1, 3) | bits(ram, 108, 1, 6),
        bits(ram, 110, 1, 0) | bits(ram, 112, 3, 2) | 0xf0,
        bits(ram, 114, 7, 0) | bits(ram, 116, 7, 3) | bits(ram, 118, 3, 6),
        bits(ram, 120, 3, 0)
            | bits(ram, 122, 3, 2)
            | if g(ram, 124) != 0 { 0x20 } else { 0 }
            | bits(ram, 126, 3, 6),
        bits(ram, 128, 1, 0) | bits(ram, 130, 1, 1) | bits(ram, 132, 3, 2),
        bits(ram, 134, 7, 0) | bits(ram, 136, 7, 3),
    ];
    words.extend(registers_7_12.iter().map(|v| v << 8));
    for i in 0..8 {
        let low = g(ram, 74 + 4 * i) & 7;
        let high = g(ram, 76 + 4 * i) & 7;
        words.push(((high << 4) | low) << 8);
    }
    if g(ram, 156) == 0 {
        words.extend([0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 2, 0, 0]);
    } else {
        for (long, a, b) in [(158, 166, 170), (162, 168, 172)] {
            let value = ram.l(global(long));
            words.push((value as u16) << 8);
            words.push(value as u16);
            words.push(((value >> 16) as u16) << 8);
            for offset in [a, b] {
                let value = g(ram, offset);
                words.push(value << 8);
                words.push(value);
            }
        }
    }
    for (i, word) in words.into_iter().enumerate() {
        ram.set_w(SHADOW + 2 * i as u32, word);
    }
}

fn select(machine: &mut Machine, register: u8, value: u8) {
    machine.vdp.write(PORT_REGISTER_SELECT, AUTOINC | register);
    machine.vdp.write(PORT_REGISTER_DATA, value);
}

/// High byte of the shadow word at `address`.
fn high(ram: &Ram, address: u32) -> u8 {
    ram.b(address)
}

/// Routine `0x28f6`: upload scroll values, registers and the gfx bank from
/// the shadow.
pub fn upload_shadow(machine: &mut Machine) {
    let mut at = SHADOW;
    for scroll_control in [0xcf, 0xdf] {
        select(machine, 2, scroll_control);
        for address in [0x00, 0x80] {
            select(machine, 4, address);
            for _ in 0..2 {
                let value = high(&machine.ram, at);
                machine.vdp.write(PORT_SCROLL, value);
                at += 2;
            }
        }
        select(machine, 4, 0xc0);
        let value = high(&machine.ram, at);
        at += 2;
        for _ in 0..32 {
            machine.vdp.write(PORT_SCROLL, value);
        }
    }
    for (register, address, count) in [
        (7, SHADOW + 20, 6),
        (17, SHADOW + 32, 8),
        (25, SHADOW + 48, 14),
    ] {
        machine.vdp.write(PORT_REGISTER_SELECT, AUTOINC | register);
        for i in 0..count {
            let value = high(&machine.ram, address + 2 * i);
            machine.vdp.write(PORT_REGISTER_DATA, value);
        }
    }
    machine.gfx_bank = (machine.ram.w(GFX_BANK) & 3) as u8;
}

/// Routine `0x2a32`: VBlank upload of R#6, the sprite table, the register
/// shadow ([`upload_shadow`]) and the dirty palette groups.
pub fn vblank_upload(machine: &mut Machine) {
    let r6 = machine.ram.b(R6_SHADOW);
    select(machine, 6, r6);
    select(machine, 3, 0);
    for i in 0..256 {
        let value = machine.ram.b(SPRITES + i);
        machine.vdp.write(PORT_SPRITE, value);
    }
    upload_shadow(machine);
    machine.vdp.write(PORT_REGISTER_SELECT, 5);
    let dirty = machine.ram.w(PALETTE_DIRTY);
    for group in (0..16u32).rev() {
        if dirty & (1 << group) == 0 {
            continue;
        }
        machine.vdp.write(PORT_REGISTER_DATA, (group * 16) as u8);
        for i in 0..48 {
            let value = machine.ram.b(PALETTE + 48 * group + i);
            machine.vdp.write(PORT_PALETTE, value);
        }
    }
    machine.ram.set_w(PALETTE_DIRTY, 0);
}

/// Routine `0x18e80`: fill the service name table with 2048 copies of a
/// tile word. The byte store sends the low byte first, then the word store
/// sends the high byte over the 8-bit port.
pub fn fill_service_name_table(machine: &mut Machine, tile: u16) {
    let [high, low] = tile.to_be_bytes();
    machine.vdp.write(PORT_REGISTER_SELECT, AUTOINC);
    machine.vdp.write(PORT_REGISTER_DATA, 0);
    machine.vdp.write(PORT_REGISTER_DATA, 0x80);
    for _ in 0..2048 {
        machine.vdp.write(0, low);
        machine.vdp.write(0, high);
    }
}

/// Word-sized cursor used by the service tile string decoder.
#[derive(Clone, Copy, Debug)]
pub struct ServiceTextCursor {
    /// Initial column (D0), to which each new line returns.
    pub line_start: u16,
    /// Current line number (D1), incremented by a newline.
    pub line: u16,
    /// Column (D2), decremented as characters advance.
    pub column: u16,
    /// Row (D3) used for VDP writes.
    pub row: u16,
}

/// Routine `0x18fd0`: interpret one service text byte. Returns true on
/// `0xff` (the original sets Z). Coordinates remain words even though
/// only their low bytes reach the VDP.
pub fn write_service_character(
    machine: &mut Machine,
    cursor: &mut ServiceTextCursor,
    character: u8,
    attributes: u8,
) -> bool {
    match character {
        0xff => return true,
        0xfe => {
            cursor.column = cursor.line_start;
            cursor.line = cursor.line.wrapping_add(1);
            cursor.row = cursor.line;
            return false;
        }
        0xfd => {}
        _ => {
            machine.vdp.write(PORT_REGISTER_SELECT, AUTOINC);
            machine.vdp.write(PORT_REGISTER_DATA, cursor.column as u8);
            machine.vdp.write(PORT_REGISTER_DATA, cursor.row as u8);
            machine.vdp.write(0, character);
            machine.vdp.write(0, attributes);
        }
    }
    cursor.column = cursor.column.wrapping_sub(1);
    false
}

/// Routine `0x18f88`: draw a service text stream with the low nibble of
/// D0 shifted into the high nibble of the tile attribute byte.
pub fn draw_service_text_with_colour(machine: &mut Machine, text: &[u8], colour: u16) {
    draw_service_text_inner(machine, text, (colour << 4) as u8);
}

/// Routine `0x18f9a`: draw a service text stream with zero tile attributes.
pub fn draw_service_text(machine: &mut Machine, text: &[u8]) {
    draw_service_text_inner(machine, text, 0);
}

fn draw_service_text_inner(machine: &mut Machine, text: &[u8], attributes: u8) {
    let line_start = 27u16.wrapping_sub(u16::from(text[0]));
    let line = u16::from(text[1]);
    let mut cursor = ServiceTextCursor {
        line_start,
        line,
        column: line_start,
        row: line,
    };
    for &character in &text[2..] {
        if write_service_character(machine, &mut cursor, character, attributes) {
            return;
        }
    }
    panic!("unterminated service text");
}

/// Routine `0x1941e`: initialize the VDP's 64 hardware sprite entries
/// to `[0, 0, 1, 0]`, starting at sprite-table byte zero.
pub fn reset_service_sprites(machine: &mut Machine) {
    machine.vdp.write(PORT_REGISTER_SELECT, 0xc6);
    machine.vdp.write(PORT_REGISTER_DATA, 0);
    machine.vdp.write(PORT_REGISTER_SELECT, 0xc3);
    machine.vdp.write(PORT_REGISTER_DATA, 0);
    for _ in 0..64 {
        for value in [0, 0, 1, 0] {
            machine.vdp.write(PORT_SPRITE, value);
        }
    }
}
