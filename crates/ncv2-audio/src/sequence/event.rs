//! Scheduled events produced by opcodes 20–27.

use super::lane::{EVENT_SOURCE, PHYSICAL_RECORD, PRESET_REFERENCE, preset};
use super::{DUE, ENABLE, LEVEL, Program, ScriptPc, Slot};
use crate::driver::{EVENT_WRITE, event_record};
use crate::shared::{self, SharedRam};

const EVENT_DELAY: u16 = 0x08;
const SKIP_NOTE: u16 = 0x12;
const LINKED_LANE: u16 = 0x14;
const LANE_OPERAND: u16 = 0x1a;
const LANE_MASK: u16 = 0x1b;
const EVENT_LEVEL_PARAMETER: u16 = 0x1c;
const EVENT_MODE: u16 = 0x17;
const EVENTS_BEFORE_WAIT: u16 = 0x13;
const PRESET_TABLE: u32 = 0x800c;

/// Routine 0x2114 updates selected lanes first, then copies their operands
/// to unselected lanes that link to them. Returns true when the slot yields.
pub(super) fn dispatch(
    ram: &mut SharedRam<'_>,
    program: Program<'_>,
    pc: &mut ScriptPc,
    slot: Slot,
    opcode: u8,
) -> bool {
    let mask = pc.byte(program);
    let common = (opcode & 0x40 != 0).then(|| pc.byte(program));
    let record = slot.record();
    let mode = ram.byte(record + EVENT_MODE);
    if mode & 0x80 != 0 {
        if common.is_none() {
            pc.advance(mask.count_ones() as u16);
        }
    } else {
        let mut remaining = mask;
        for index in 0..8 {
            let lane = slot.lane(index);
            ram.set_byte(lane + LANE_MASK, remaining);
            if remaining & 0x80 != 0 {
                let operand = common.unwrap_or_else(|| pc.byte(program));
                ram.set_byte(lane + LANE_OPERAND, operand);
                schedule(ram, program, record, lane, opcode, operand);
            }
            remaining <<= 1;
            if remaining == 0 {
                break;
            }
        }
        for index in 0..8 {
            if mask & (0x80 >> index) != 0 {
                continue;
            }
            let lane = slot.lane(index);
            let link = ram.byte(lane + LINKED_LANE);
            if link != 0 {
                let source = slot.lane(u16::from(link - 1));
                if ram.byte(source + LANE_MASK) & 0x80 != 0 {
                    schedule(
                        ram,
                        program,
                        record,
                        lane,
                        opcode,
                        ram.byte(source + LANE_OPERAND),
                    );
                }
            }
        }
    }
    if mode != 0 {
        return false;
    }
    let events = ram.byte(record + EVENTS_BEFORE_WAIT);
    if events != 0 {
        ram.set_byte(record + EVENTS_BEFORE_WAIT, events - 1);
        return false;
    }
    true
}

/// Routine 0x21fe appends the event and its captured pointers in bus order.
fn schedule(
    ram: &mut SharedRam<'_>,
    program: Program<'_>,
    record: u16,
    lane: u16,
    opcode: u8,
    operand: u8,
) {
    if ram.byte(lane + ENABLE) == 0 {
        return;
    }
    let value = if opcode & 1 == 0 {
        operand
    } else {
        ram.parameter(operand) as u8
    };
    let selection = ram.byte(lane + PRESET_REFERENCE);
    let source = if selection == 0 {
        lane
    } else {
        let index = event_preset(program, selection - 1, value);
        if index == 0 { lane } else { preset(index) }
    };
    ram.set_word(lane + EVENT_SOURCE, source);
    let kind = (opcode & 0x07) >> 1;
    if kind == 2 {
        ram.set_byte(lane + EVENT_DELAY, value);
    }
    let physical = ram.word(lane + PHYSICAL_RECORD);
    let cursor = ram.byte(physical + EVENT_WRITE);
    ram.set_byte(physical + EVENT_WRITE, cursor.wrapping_add(1));
    let event = event_record(physical, cursor);
    let skip = ram.byte(lane + SKIP_NOTE);
    let kind = if skip == 0 {
        kind
    } else {
        ram.set_byte(lane + SKIP_NOTE, skip - 1);
        kind | 0x80
    };
    ram.set_word(event + 2, u16::from_be_bytes([value, kind]));
    ram.set_word(event + 4, source);
    let parameter = ram.byte(lane + EVENT_LEVEL_PARAMETER);
    let level = if parameter == 0 {
        record + LEVEL
    } else {
        shared::parameter_offset(parameter)
    };
    ram.set_word(event + 6, level);
    let deadline = ram.word(record + DUE);
    let delay = u16::from(ram.byte(lane + EVENT_DELAY)) * 0x40;
    ram.set_word(event, deadline.wrapping_add(delay));
}

/// Routine 0x22f0 uses an eight-pair threshold table from header word 0x800c.
fn event_preset(program: Program<'_>, index: u8, value: u8) -> u8 {
    let table = program
        .le_word(PRESET_TABLE)
        .wrapping_add(u16::from(index) * 16);
    let first = table.wrapping_add(1);
    for index in 0..8 {
        let entry = first.wrapping_add(index * 2);
        let threshold = program.byte(u32::from(entry) + 1);
        if table as u8 == 0xff || index == 7 || value < threshold {
            return program.byte(u32::from(entry));
        }
    }
    unreachable!()
}
