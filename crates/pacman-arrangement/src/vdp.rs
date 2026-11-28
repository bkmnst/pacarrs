//! Direct YGV608 port access as the Arrangement code does it (text into
//! the pattern-name table, register reads and writes).

use ncv2_core::system::Machine;

use crate::program::Program;

pub const PORT_NAME: u8 = 0;
pub const PORT_DATA: u8 = 4;
pub const PORT_SELECT: u8 = 5;
/// Strings end with this tile code.
pub const END: u8 = 0xbf;

/// Name-table plane selected by R#0 bit 6.
#[derive(Debug, Clone, Copy)]
pub enum Plane {
    A,
    B,
}

/// Select register `register` (no auto-increment) and write `value`.
pub fn set(machine: &mut Machine, register: u8, value: u8) {
    machine.vdp.write(PORT_SELECT, register);
    machine.vdp.write(PORT_DATA, value);
}

/// Routines `0x842d2` (A) and `0x842ba` (B): fill a 64×32 name-table
/// plane in 8-bit tile mode and leave R#1 selected with X auto-increment
/// enabled. The final tile advances the hardware pointer to the other plane.
pub fn fill_name_plane(machine: &mut Machine, plane: Plane, tile: u8) {
    let plane_bit = match plane {
        Plane::A => 0,
        Plane::B => 0x40,
    };
    set(machine, 0, plane_bit);
    set(machine, 1, 0x80);
    for _ in 0..32 {
        for _ in 0..64 {
            machine.vdp.write(PORT_NAME, tile);
        }
        set(machine, 1, 0x80);
    }
}

/// Routine `0x8421e`: write tile codes from `text` to the name table until
/// [`END`].
pub fn text(machine: &mut Machine, program: &Program, mut text: u32) {
    loop {
        let code = program.b(text);
        text += 1;
        if code == END {
            return;
        }
        machine.vdp.write(PORT_NAME, code);
    }
}

/// Routine `0x841b0`: write `text` at the current position going *up*
/// (R#0 is decremented after each tile; bits 7 and 5 are cleared first).
pub fn text_up(machine: &mut Machine, program: &Program, text: u32) {
    let vdp = &mut machine.vdp;
    vdp.write(PORT_SELECT, 0);
    let r0 = vdp.read(PORT_DATA) & 0x5f;
    vdp.write(PORT_DATA, r0);
    let tiles = (text..)
        .map(|address| program.b(address))
        .take_while(|&code| code != END);
    write_tiles_up(machine, tiles);
}

/// Routine `0x841ce`: write tiles upward from the current name-table
/// position, using the caller's R#0 selection. The caller supplies the
/// tile codes before the terminator.
pub fn write_tiles_up(machine: &mut Machine, tiles: impl IntoIterator<Item = u8>) {
    let vdp = &mut machine.vdp;
    for code in tiles {
        vdp.write(PORT_NAME, code);
        let r0 = vdp.read(PORT_DATA).wrapping_sub(1);
        vdp.write(PORT_DATA, r0);
    }
}
