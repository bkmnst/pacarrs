//! The per-frame palette fader and command consumer (`0x84d98`), and
//! the shared RGB transform (`0x844f0`). The VBlank uploader uses the
//! shadow at `0x409000` for groups marked dirty by the fader.

use ncv2_core::Ram;
use ncv2_core::system::video::{PALETTE, PALETTE_DIRTY};
use ncv2_core::system::{Machine, Residue};

use crate::Native;
use crate::program::Program;
use crate::root;

pub mod vars {
    /// Original RGB bytes for 16 groups of 16 colours.
    pub const SOURCE: u32 = 0x40_6800;
    /// Requested level per group. 0xff forces a refresh at the current level.
    pub const TARGET_LEVEL: u32 = 0x40_6b00;
    /// Last applied level per group.
    pub const CURRENT_LEVEL: u32 = 0x40_6b10;
    /// Eight-byte commands: code word, signed offset word, one skipped
    /// byte and three RGB bytes. A zero code ends the stream.
    pub const QUEUE: u32 = 0x40_6b22;
    /// Exclusive end of the area cleared after consuming commands.
    pub const QUEUE_END: u32 = 0x40_6b62;
}

const GROUPS: u32 = 16;
const GROUP_COLOURS: u16 = 16;
const RGB_BYTES: u32 = 3;
const COPY_LEVEL: u8 = 128;
const D1_SIGN: u32 = 0x8000_0000;

pub const HANDLERS: &[Native] = &[Native {
    inherited: Residue {
        d: [0, D1_SIGN, 0, 0, 0, 0, 0, 0],
        ..Residue::NONE
    },
    ..Native::new(root::MAIN, main)
}];

/// Routine `0x844f0`: scale or copy RGB colours between RAM addresses.
///
/// At level 128, D1 bit 31 selects the wide-copy path. For that path the
/// original jump table supports fewer than sixteen full blocks and the
/// original requires even addresses when it uses longword transfers.
/// Source and destination must have room for the actual transfer count.
/// Either path can process more than `count` colours.
pub fn transform(
    ram: &mut Ram,
    level: u8,
    count: u16,
    mut source: u32,
    mut destination: u32,
    d1_bit31: bool,
) {
    let blocks = u32::from(count / GROUP_COLOURS);
    let tail = u32::from(count % GROUP_COLOURS);
    if level == COPY_LEVEL && d1_bit31 {
        if blocks != 0 {
            // Each table entry includes eight-colour MOVEM transfers for
            // the requested full blocks and one extra block of 16 colours.
            for _ in 0..2 * (blocks + 1) {
                let bytes: [u8; 24] = std::array::from_fn(|i| ram.b(source + i as u32));
                for (i, byte) in bytes.into_iter().enumerate() {
                    ram.set_b(destination + i as u32, byte);
                }
                source += 24;
                destination += 24;
            }
        }
        // The tail subtracts one before dividing by four, and gets its byte
        // remainder from the original tail. A nonzero multiple of four
        // loses one four-colour transfer.
        for _ in 0..3 * (tail.saturating_sub(1) / 4) {
            ram.set_l(destination, ram.l(source));
            source += 4;
            destination += 4;
        }
        for i in 0..RGB_BYTES * (tail % 4) {
            ram.set_b(destination + i, ram.b(source + i));
        }
        return;
    }

    // Both SUBQ at the loop head and DBF at the end decrement the block
    // counter. With a nonzero remainder the table enters the unrolled
    // block one colour early.
    let colours = blocks.div_ceil(2) * u32::from(GROUP_COLOURS) + tail + u32::from(tail != 0);
    for i in 0..RGB_BYTES * colours {
        let byte = ram.b(source + i);
        let result = match level {
            0..COPY_LEVEL => ((u16::from(byte) * u16::from(level)) >> 7) as u8,
            COPY_LEVEL => byte,
            _ => {
                let increase = (u16::from(byte ^ 63) * u16::from(level - 127)) >> 7;
                byte.wrapping_add(increase as u8)
            }
        };
        ram.set_b(destination + i, result);
    }
}

/// Routine `0x84d98`: apply palette levels, then consume the command
/// stream. The final queue clear leaves all data registers zero.
pub fn main(machine: &mut Machine, _program: &Program, _task: u32) {
    let ram = &mut machine.ram;
    let d1_bit31 = machine.residue.d[1] & D1_SIGN != 0;
    let mut dirty = 0;
    for group in 0..GROUPS {
        let target = ram.b(vars::TARGET_LEVEL + group);
        let current = ram.b(vars::CURRENT_LEVEL + group);
        let level = if target == 0xff {
            ram.set_b(vars::TARGET_LEVEL + group, current);
            current
        } else if target == current {
            continue;
        } else {
            target
        };
        let offset = RGB_BYTES * u32::from(GROUP_COLOURS) * group;
        transform(
            ram,
            level.wrapping_add(u8::from(level > COPY_LEVEL)),
            GROUP_COLOURS,
            vars::SOURCE + offset,
            PALETTE + offset,
            d1_bit31,
        );
        dirty |= 1 << group;
        ram.set_b(vars::CURRENT_LEVEL + group, level);
    }
    ram.set_w(PALETTE_DIRTY, ram.w(PALETTE_DIRTY) | dirty);

    let mut command = vars::QUEUE;
    loop {
        match ram.w(command) {
            0 => break,
            4 => write_colour(ram, command, PALETTE),
            8 => write_colour(ram, command, vars::SOURCE),
            12 => {
                write_colour(ram, command, vars::SOURCE);
                write_colour(ram, command, PALETTE);
            }
            code => unreachable!("unknown palette command {code:#06x}"),
        }
        command += 8;
    }
    for address in vars::QUEUE..vars::QUEUE_END {
        ram.set_b(address, 0);
    }
    machine.residue.d = [0; 8];
}

/// Routine `0x84d98`, command cases at `0x8519e`, `0x851b0` and
/// `0x851c2`: write the RGB bytes at the command's signed displacement.
fn write_colour(ram: &mut Ram, command: u32, base: u32) {
    let colour = base.wrapping_add_signed(i32::from(ram.w(command + 2) as i16));
    for i in 0..RGB_BYTES {
        ram.set_b(colour + i, ram.b(command + 5 + i));
    }
}

/// Routine `0x84d38`: interpolate `count` RGB colours, preserving the
/// original signed-byte subtraction and word multiplication truncation.
pub fn interpolate(
    ram: &mut Ram,
    program: &Program,
    count: u16,
    level: u8,
    source: u32,
    target: u32,
    output: u32,
) {
    if (count.wrapping_sub(1) as i16) < 0 {
        return;
    }
    for i in 0..u32::from(count) * 3 {
        let from = if source + i < 0x100000 {
            program.b(source + i)
        } else {
            ram.b(source + i)
        };
        let to = if target + i < 0x100000 {
            program.b(target + i)
        } else {
            ram.b(target + i)
        };
        let value = if level & 128 != 0 {
            to
        } else {
            let delta = i16::from(to.wrapping_sub(from) as i8);
            from.wrapping_add((delta.wrapping_mul(i16::from(level)) >> 7) as u8)
        };
        ram.set_b(output + i, value);
    }
}
