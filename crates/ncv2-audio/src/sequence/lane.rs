//! Logical lane setup, physical claim arbitration and release.

use super::{CLAIM_LANES, CLAIMS, ENABLE, Program, ScriptPc, Slot, VOICE_COUNT, VOICE_OWNERS};
use crate::chip_bus::{TimedChip, VOICE_FLAGS, VOICE_STRIDE};
use crate::driver::{EVENT_READ, EVENT_WRITE, voice_record};
use crate::shared::{self, SharedRam};

const PHYSICAL_SELECTOR: u16 = 0x11;
pub(super) const PHYSICAL_RECORD: u16 = 0x16;
pub(super) const EVENT_SOURCE: u16 = 0x18;
pub(super) const PRESET_REFERENCE: u16 = 0x10;
const RELEASE_MODE: u16 = 0x1d;
const PRESETS: u16 = 0xe000;

pub(super) fn preset(index: u8) -> u16 {
    PRESETS + 0x10 * u16::from(index)
}

/// Routine 0x1a58 and its per-field callbacks.
pub(super) fn masked_fields(
    ram: &mut SharedRam<'_>,
    program: Program<'_>,
    pc: &mut ScriptPc,
    slot: Slot,
    opcode: u8,
) {
    let address = pc.address();
    let mask = program.byte(address);
    let compact = opcode & 0x40 != 0;
    let wave = opcode & 0x3f == 0x1b;
    if wave && program.byte(address + 1) & 0x80 != 0 {
        pc.advance_linear(1);
        parameter_words(ram, program, pc, slot, mask, compact);
        return;
    }
    pc.advance(1);
    let field = program.byte(pc.address());
    let common = compact.then(|| {
        let operand = program.byte(pc.address() + 1);
        pc.advance(1);
        operand
    });
    pc.advance(1);
    let mut word_high = 0x1c; // High byte of the 0x1cc0 handler address.
    for index in 0..8 {
        if mask & (0x80 >> index) == 0 {
            continue;
        }
        let lane = slot.lane(index);
        let field_address = lane + u16::from(field & 0x7f);
        let operand = common.unwrap_or_else(|| pc.byte(program));
        let value = if field & 0x80 != 0 {
            word_high = (shared::parameter_offset(operand) >> 8) as u8;
            ram.parameter(operand) as u8
        } else {
            operand
        };
        ram.set_byte(field_address, value);
        match opcode & 0x3f {
            0x08 => ram.set_byte(field_address + 0x0b, 0x7f),
            0x0f => {
                let pointer = if value == 0 {
                    field_address
                } else {
                    preset(value)
                };
                ram.set_word(field_address + 3, pointer);
            }
            0x1a => ram.set_byte(field_address + 0x0b, 0x7d),
            0x1b => {
                let high = if compact {
                    program.byte(address + 3)
                } else {
                    pc.byte(program)
                };
                ram.set_word(field_address, u16::from_be_bytes([high | 0x80, value]));
            }
            0x1c => {
                ram.set_word(field_address, u16::from_be_bytes([word_high, value]));
                ram.set_byte(field_address, 0x80);
            }
            0x1d => allocate(ram, slot, field_address),
            0x28 => {
                let word = field_address & !0x0f;
                ram.set_word(word, ram.word(word) | 0x8000);
            }
            0x29 => ram.set_byte(field_address + 0x0b, 0x7e),
            0x2a => ram.set_byte(field_address + 0x0b, 0x7c),
            0x2b => ram.set_byte(field_address + 0x0b, 0x7b),
            _ => {}
        }
    }
    if compact && opcode & 0x3f == 0x1b {
        pc.advance(1);
    }
}

/// Routine 0x1d3a. The compact form decrements an indexed RAM byte
/// and still consumes one parameter index per selected lane.
fn parameter_words(
    ram: &mut SharedRam<'_>,
    program: Program<'_>,
    pc: &mut ScriptPc,
    slot: Slot,
    mask: u8,
    compact: bool,
) {
    if compact {
        pc.advance_linear(1);
        let scratch = slot.record() - 0x021e;
        ram.set_byte(scratch, ram.byte(scratch).wrapping_sub(1));
    }
    pc.advance_linear(1);
    for index in 0..8 {
        if mask & (0x80 >> index) != 0 {
            let parameter = pc.byte(program);
            ram.set_word(slot.lane(index), ram.parameter(parameter));
        }
    }
}

/// Routine 0x1c44/0x1c5c applies a leading word bit and 15 byte bits.
pub(super) fn record_fields(
    ram: &mut SharedRam<'_>,
    program: Program<'_>,
    pc: &mut ScriptPc,
    slot: Slot,
    opcode: u8,
) {
    let index = pc.byte(program);
    let target = if opcode & 1 == 0 {
        slot.lane(u16::from(index.wrapping_sub(1)))
    } else {
        preset(index)
    };
    let mask = program.le_word(pc.address());
    pc.advance(2);
    if mask & 0x8000 != 0 {
        let value = program.le_word(pc.address());
        pc.advance(2);
        ram.set_word(target, value);
    }
    for field in 0..15 {
        if mask & (0x4000 >> field) != 0 {
            ram.set_byte(target + 2 + field, pc.byte(program));
        }
    }
}

/// Routine 0x2710 resets the selected lane fields before placing its claim.
/// A new claimant with the maximum priority wins ties.
fn allocate(ram: &mut SharedRam<'_>, slot: Slot, lane: u16) {
    let priority = ram.byte(lane);
    ram.set_byte(lane + PRESET_REFERENCE, 0);
    for field in [0, 4, 8, 0x0c, 0x12, 0x16, 0x1c] {
        ram.set_word(lane + field, 0);
        ram.set_word(lane + field + 2, 0);
    }
    ram.set_word(lane + EVENT_SOURCE, lane);
    let voice = ram.byte(lane + PHYSICAL_SELECTOR);
    ram.set_word(lane + PHYSICAL_RECORD, voice_record(voice));

    let claim = claim_base(voice) + slot.0;
    let index = (lane as u8).rotate_left(3) & 7;
    ram.set_byte(claim, priority);
    ram.set_byte(claim.wrapping_add(CLAIM_LANES - CLAIMS), index);
    if strongest_claim(ram, voice).0 == priority {
        ram.set_byte(lane + 0x6e, 0);
        ram.set_byte(lane + ENABLE, 0xff);
        let owner = owner_address(voice);
        let previous = ram.word(owner);
        if previous != lane {
            if previous != 0 {
                ram.set_byte(previous + ENABLE, 0);
            }
            ram.set_word(owner, lane);
        }
    }
}

fn claim_base(voice: u8) -> u16 {
    CLAIMS.wrapping_add(u16::from(voice) * shared::SLOTS)
}

fn owner_address(voice: u8) -> u16 {
    VOICE_OWNERS + 2 * u16::from(voice)
}

/// Routine 0x16a4 scans as many claim columns as the voice count
/// and keeps the first slot on equal positive priorities.
fn strongest_claim(ram: &SharedRam<'_>, voice: u8) -> (u8, u16) {
    let count = ram.byte(VOICE_COUNT);
    let base = claim_base(voice);
    let mut best = (0, base);
    for index in 0..=u8::MAX {
        let claim = base + u16::from(index);
        let priority = ram.byte(claim);
        if priority > best.0 {
            best = (priority, claim);
        }
        if index.wrapping_add(1) == count {
            break;
        }
    }
    best
}

/// Routine 0x2450 flushes the departing lane's events, then reinstates
/// the highest-priority remaining claimant, if any.
pub(super) fn release(ram: &mut SharedRam<'_>, lane: u16, chip: &mut TimedChip<'_>) {
    ram.set_byte(lane + ENABLE, 0);
    let voice = ram.byte(lane + PHYSICAL_SELECTOR);
    let physical = ram.word(lane + PHYSICAL_RECORD);
    ram.set_byte(physical + EVENT_WRITE, ram.byte(physical + EVENT_READ));
    let key_off = u16::from(voice) * VOICE_STRIDE + VOICE_FLAGS;
    if ram.byte(lane + RELEASE_MODE) << 1 != 0 {
        chip.write_word(key_off, 0);
    } else if ram.byte(physical + 6) != 0 {
        ram.set_byte(physical + 0x2e, 1);
    } else {
        // 0x2496 reads and clears bit 1 in the C352 flags word.
        let flags = chip.read_word(key_off);
        chip.write_word(key_off, flags & !2);
    }
    let owner = owner_address(voice);
    ram.set_word(owner, 0);
    let (priority, claim) = strongest_claim(ram, voice);
    if priority != 0 {
        let slot = Slot(claim & 31);
        let index = ram.byte(claim.wrapping_add(CLAIM_LANES - CLAIMS));
        let winner = slot.lane(u16::from(index));
        ram.set_word(owner, winner);
        ram.set_byte(winner + ENABLE, 0xff);
    }
}
