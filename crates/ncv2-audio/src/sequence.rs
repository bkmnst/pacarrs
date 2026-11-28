//! Mailbox scheduling and banked sequence execution (0x12b6–0x28d2).

mod event;
mod lane;

use crate::chip_bus::{CONTROL, TimedChip};
use crate::driver::Boundary;
use crate::shared::{self, ACTIVE, KEEP_OWNER, MAILBOX, OWNERS, SEQUENCE_ID, START, SharedRam};

pub(crate) const RECORDS: u16 = 0x9500;
pub(crate) const VOICE_OWNERS: u16 = 0x9f00;
pub(crate) const LANES: u16 = 0xa000;
pub(crate) const CLAIMS: u16 = 0xd800;
pub(crate) const CLAIM_LANES: u16 = 0xdc00;
pub(crate) const VOICE_COUNT: u16 = 0x0582;
pub(crate) const SEQUENCE_COUNT: u16 = 0x0584;

const RECORD_STRIDE: u16 = 0x50;
const SLOT_LANES_STRIDE: u16 = 0x100;
const LANE_STRIDE: u16 = 0x20;
const LANES_PER_SLOT: u16 = 8;
const ENABLE: u16 = 0x13;

const DUE: u16 = 0x00;
const STATUS: u16 = 0x0a;
const LEVEL_STEP: u16 = 0x0e;
const PC: u16 = 0x10;
const BANK: u16 = 0x12;
const CALL_DEPTH: u16 = 0x14;
const LOOP_DEPTH: u16 = 0x16;
const TEMPO_TABLE_START: u16 = 0x02;
const TEMPO_TABLE_CURSOR: u16 = 0x04;
const TEMPO_TICKS: u16 = 0x07;
const TEMPO_FRACTION: u16 = 0x08;
const TEMPO_RATE: u16 = 0x09;
const TEMPO_MULTIPLIER: u16 = 0x0c;
const TEMPO_MODE: u16 = 0x0d;
const TEMPO_PARAMETER: u16 = 0x1b;
const TEMPO_SOURCE: u16 = 0x1c;
const CALL_STACK: u16 = 0x22;
const REPEAT_STACK: u16 = 0x34;
const SKIP_STACK: u16 = 0x44;
const FADE_LEVEL: u16 = 0x18;
const WAIT: u16 = 0x1a;
const LEVEL_SOURCE: u16 = 0x1e;
const LEVEL: u16 = 0x20;
const FADE: u16 = 0x2000;
const ATTENUATE: u16 = 0x1000;

const TABLE_HEADER: u32 = 0x8000;
const STARTUP_TABLE: u16 = 0x800e;
const DIAGNOSTIC_TEXT: u16 = 0x0400;
pub(crate) const TEXT_COUNTER: u16 = 0x04fa;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Program<'rom>(pub(crate) &'rom [u8]);

impl Program<'_> {
    pub(crate) fn byte(self, address: u32) -> u8 {
        self.0
            .get((address & 0xffffff) as usize)
            .copied()
            .unwrap_or(0xff)
    }

    pub(crate) fn le_word(self, address: u32) -> u16 {
        u16::from_le_bytes([self.byte(address), self.byte(address + 1)])
    }

    pub(crate) fn posts_boot_command(self) -> bool {
        self.le_word(TABLE_HEADER) == STARTUP_TABLE
    }

    /// Routine 0x1452 indexes triplets at the pointer from the ROM header.
    fn sequence(self, command: u16) -> (u8, u16) {
        let offset = self
            .le_word(TABLE_HEADER)
            .wrapping_add(3 * (command & SEQUENCE_ID));
        (
            self.byte(u32::from(offset) + 2),
            self.le_word(u32::from(offset)),
        )
    }

    /// Routine 0x237c copies bytes through the first byte with low seven bits zero.
    pub(crate) fn copy_text(self, ram: &mut SharedRam<'_>, pc: &mut ScriptPc) {
        let mut offset = DIAGNOSTIC_TEXT;
        loop {
            let value = pc.byte(self);
            ram.set_byte(offset, value);
            offset = offset.wrapping_add(1);
            if value & 0x7f == 0 {
                break;
            }
        }
        ram.set_byte(TEXT_COUNTER, ram.byte(TEXT_COUNTER).wrapping_add(1));
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ScriptPc {
    bank: u8,
    offset: u16,
}

impl ScriptPc {
    pub(crate) fn new(bank: u8, offset: u16) -> Self {
        Self { bank, offset }
    }

    fn address(self) -> u32 {
        u32::from(self.bank) << 16 | u32::from(self.offset)
    }

    fn byte(&mut self, program: Program<'_>) -> u8 {
        let value = program.byte(self.address());
        self.advance(1);
        value
    }

    fn target(self, program: Program<'_>, displacement: u32) -> Self {
        let address = self.address() + displacement;
        Self::new(program.byte(address + 2), program.le_word(address))
    }

    fn advance(&mut self, bytes: u16) {
        self.offset = self.offset.wrapping_add(bytes);
    }

    fn advance_linear(&mut self, bytes: u32) {
        let address = self.address() + bytes;
        self.bank = (address >> 16) as u8;
        self.offset = address as u16;
    }
}

#[derive(Debug, Clone, Copy)]
struct Slot(u16);

impl Slot {
    fn mailbox(self) -> u16 {
        MAILBOX + 2 * self.0
    }

    fn owner(self) -> u16 {
        OWNERS + 2 * self.0
    }

    fn record(self) -> u16 {
        RECORDS + RECORD_STRIDE * self.0
    }

    fn lane(self, lane: u16) -> u16 {
        LANES
            .wrapping_add(SLOT_LANES_STRIDE * self.0)
            .wrapping_add(lane * LANE_STRIDE)
    }
}

/// Routine 0x1834 treats equal or a negative wrapping difference as due.
pub(crate) fn due(deadline: u16, clock: u16) -> bool {
    deadline.wrapping_sub(clock) as i16 <= 0
}

/// Routine 0x12b6 starts or visits each slot, with the count reread after
/// each visit. A newly started slot enters the interpreter on a later tick.
pub(crate) fn scan(
    ram: &mut SharedRam<'_>,
    program: Program<'_>,
    clock: u16,
    state: &mut InterpreterState,
    chip: &mut TimedChip<'_>,
) -> Result<bool, Boundary> {
    for index in 0..=u8::MAX {
        let slot = Slot(u16::from(index));
        let record = slot.record();
        if ram.word(slot.mailbox()) & START != 0 {
            start(ram, program, slot, clock, state, chip);
        } else if ram.word(record + STATUS) & ACTIVE != 0 {
            let owner_command = ram.word(ram.word(slot.owner()));
            ram.set_word(record + STATUS, owner_command);
            if owner_command & ACTIVE == 0 {
                finish(ram, slot, record, state, chip);
                // The tail entry from 0x1828 discards the scanner return
                // address at 0x2570, skipping the remaining slots and voices.
                return Ok(false);
            }
            if due(ram.word(record + DUE), clock) {
                dispatch(ram, program, slot, state, chip)?;
            }
            update_level(ram, slot);
        }
        if index.wrapping_add(1) == ram.byte(SEQUENCE_COUNT) {
            break;
        }
    }
    Ok(true)
}

/// Routine 0x140a. The cascade at 0x1750 can rewrite the incoming word, so
/// reload it before installing the new record.
fn start(
    ram: &mut SharedRam<'_>,
    program: Program<'_>,
    slot: Slot,
    clock: u16,
    state: &mut InterpreterState,
    chip: &mut TimedChip<'_>,
) {
    let record = slot.record();
    if ram.word(record + STATUS) & ACTIVE != 0 {
        for index in 0..shared::SLOTS {
            let dependent = Slot(index);
            if ram.word(dependent.owner()) == slot.mailbox() {
                // 0x256c uses the outer scanner's record during this cascade,
                // while mailbox, claim and lane operations use the inner slot.
                finish(ram, dependent, record, state, chip);
            }
        }
    }
    let command = ram.word(slot.mailbox());
    if command & KEEP_OWNER == 0 {
        ram.set_word(slot.owner(), slot.mailbox());
    }
    let running = (command & !(START | ACTIVE)) | ACTIVE;
    ram.set_word(slot.mailbox(), running);
    let (bank, pc) = program.sequence(running);
    ram.set_word(record + PC, pc);
    ram.set_word(record + DUE, clock);
    ram.set_byte(record + BANK, bank);
    for field in [FADE_LEVEL, LEVEL_STEP, WAIT, CALL_DEPTH, LOOP_DEPTH] {
        ram.set_word(record + field, 0);
    }
    ram.set_word(record + STATUS, running);
    for lane in 0..LANES_PER_SLOT {
        ram.set_byte(slot.lane(lane) + ENABLE, 0);
    }
}

/// Routine 0x23f6 clears claims and releases enabled lanes before retiring the slot.
fn finish(
    ram: &mut SharedRam<'_>,
    slot: Slot,
    record: u16,
    state: &mut InterpreterState,
    chip: &mut TimedChip<'_>,
) {
    for voice in 0..shared::SLOTS {
        ram.set_byte(CLAIMS + voice * shared::SLOTS + slot.0, 0);
    }
    for lane in 0..LANES_PER_SLOT {
        let lane = slot.lane(lane);
        if ram.byte(lane + ENABLE) != 0 {
            lane::release(ram, lane, chip);
        }
    }
    state.arithmetic_flags = 0; // 0xfdd4 is also the lane countdown.
    ram.set_word(slot.mailbox(), ram.word(slot.mailbox()) & !ACTIVE);
    ram.set_word(slot.owner(), MAILBOX);
    ram.set_word(record + STATUS, 0);
}

/// Routines 0x1bb0/0x1bd2 post the child before assigning its owner. A
/// higher slot can consume the request during the same scan.
fn post_child(ram: &mut SharedRam<'_>, parent: Slot, child: Slot, sequence: u16) {
    ram.set_word(
        child.mailbox(),
        START | KEEP_OWNER | (sequence & SEQUENCE_ID),
    );
    ram.set_word(child.owner(), parent.mailbox());
}

/// Routine 0x138c updates the level after a live visit, even when it was
/// too early to run a script. Fade takes precedence over attenuation.
fn update_level(ram: &mut SharedRam<'_>, slot: Slot) {
    let record = slot.record();
    let status = ram.word(record + STATUS);
    let extra = if status & FADE != 0 {
        let value = ram.word(record + FADE_LEVEL).wrapping_add(0x40);
        ram.set_word(record + FADE_LEVEL, value);
        if value >= 0xd000 {
            ram.set_word(slot.mailbox(), ram.word(slot.mailbox()) & !ACTIVE);
            return;
        }
        (value >> 8) as u8
    } else if status & ATTENUATE != 0 {
        0x1c
    } else {
        0
    };
    let level = ram.byte(ram.word(record + LEVEL_SOURCE));
    ram.set_byte(record + LEVEL, level.saturating_add(extra));
}

/// Routine 0x1824 loads the banked PC and dispatches the supported control
/// operations. An explicit end discards the opcode return and resumes the
/// scanner at 0x1332.
fn dispatch(
    ram: &mut SharedRam<'_>,
    program: Program<'_>,
    slot: Slot,
    state: &mut InterpreterState,
    chip: &mut TimedChip<'_>,
) -> Result<(), Boundary> {
    let record = slot.record();
    let mut pc = ScriptPc::new(ram.byte(record + BANK), ram.word(record + PC));
    let wait = ram.byte(record + WAIT);
    if wait != 0 {
        ram.set_byte(record + WAIT, wait - 1);
        yield_sequence(ram, record, program, pc);
        return Ok(());
    }
    loop {
        let address = pc.address();
        let opcode = pc.byte(program);
        let boundary = Boundary::Opcode {
            slot: slot.0,
            address,
            opcode,
        };
        if opcode & 0x80 != 0 {
            ram.set_byte(record + WAIT, opcode & 0x7f);
            yield_sequence(ram, record, program, pc);
            return Ok(());
        }
        let operands = pc.address();
        match opcode & 0x3f {
            0x00 | 0x05 | 0x16 => {}
            0x01 => {
                let selector = program.le_word(operands);
                let target = match selector {
                    0x5482 | 0x4482 => VOICE_COUNT,
                    0x5484 | 0x4484 => SEQUENCE_COUNT,
                    _ => selector,
                };
                ram.set_byte(target, program.byte(operands + 2));
                pc.advance(3);
            }
            0x02 => {
                let selector = program.le_word(operands);
                let value = program.le_word(operands + 2);
                match selector {
                    0x2400 => chip.write_word(CONTROL, (value & 0x01ff) | 0x0e00),
                    0x00dc => state.sound_control = value,
                    _ => ram.set_word(selector, value),
                }
                // 0x1a06 increments ER3 rather than only the low PC word.
                pc.advance_linear(4);
            }
            0x03 | 0x06 | 0x07 | 0x2d => {
                match opcode & 0x3f {
                    0x06 => ram.set_byte(record + TEMPO_PARAMETER, 0),
                    0x07 => ram.set_word(record + LEVEL_SOURCE, record + 6),
                    0x2d => ram.set_word(record + TEMPO_MULTIPLIER, 0),
                    _ => {}
                }
                let field = program.byte(operands);
                let operand = program.byte(operands + 1);
                let value = if field & 0x80 != 0 {
                    ram.parameter(operand).to_be_bytes()[0]
                } else {
                    operand
                };
                ram.set_byte(record + u16::from(field & 0x7f), value);
                pc.advance(2);
            }
            0x04 | 0x08 | 0x0f | 0x1a..=0x1d | 0x28..=0x2b => {
                lane::masked_fields(ram, program, &mut pc, slot, opcode);
            }
            0x09 | 0x0a => {
                let parameter = shared::parameter_offset(pc.byte(program)) + 1;
                if opcode & 0x3f == 0x09 {
                    ram.set_byte(record + TEMPO_PARAMETER, 0xff);
                    ram.set_word(record + TEMPO_SOURCE, parameter);
                } else {
                    ram.set_word(record + LEVEL_SOURCE, parameter);
                }
            }
            0x0b => {
                ram.set_byte(record + TEMPO_RATE, pc.byte(program));
                ram.set_byte(record + TEMPO_FRACTION, 0);
                let multiplier = u16::from(pc.byte(program)).wrapping_mul(0x148) >> 8;
                ram.set_byte(record + TEMPO_MULTIPLIER, multiplier as u8);
                ram.set_byte(record + TEMPO_MODE, 0xff);
            }
            0x0c => {
                let len = pc.byte(program);
                ram.set_byte(record + TEMPO_MODE, len);
                ram.set_word(record + TEMPO_TABLE_START, pc.offset);
                ram.set_word(record + TEMPO_TABLE_CURSOR, pc.offset);
                pc.advance(u16::from(len));
            }
            0x0d => {
                let child = Slot(u16::from(pc.byte(program)));
                let sequence = program.le_word(pc.address());
                post_child(ram, slot, child, sequence);
                pc.advance(2);
            }
            0x0e => {
                let child = Slot(u16::from(program.byte(operands)));
                let sequence = ram.parameter(program.byte(operands + 1));
                post_child(ram, slot, child, sequence);
                pc.advance(2);
            }
            0x10 => {
                pc = pc.target(program, 0);
                ram.set_byte(record + BANK, pc.bank);
            }
            0x11 => {
                let depth = ram.byte(record + CALL_DEPTH);
                let frame = record + CALL_STACK + u16::from(depth.wrapping_mul(3));
                ram.set_byte(frame + 2, pc.bank);
                ram.set_word(frame, pc.offset.wrapping_add(3));
                pc = pc.target(program, 0);
                ram.set_byte(record + BANK, pc.bank);
                ram.set_byte(record + CALL_DEPTH, depth.wrapping_add(1));
            }
            0x12 | 0x13 => repeat(ram, record, program, &mut pc, opcode & 1 != 0),
            0x14 if ram.byte(record + CALL_DEPTH) != 0 => {
                let depth = ram.byte(record + CALL_DEPTH);
                ram.set_byte(record + CALL_DEPTH, depth - 1);
                let frame = record + CALL_STACK + u16::from((depth - 1).wrapping_mul(3));
                pc = ScriptPc::new(ram.byte(frame + 2), ram.word(frame));
                ram.set_byte(record + BANK, pc.bank);
            }
            0x14 | 0x15 => {
                finish(ram, slot, record, state, chip);
                return Ok(());
            }
            0x17 => program.copy_text(ram, &mut pc),
            0x18 | 0x19 => lane::record_fields(ram, program, &mut pc, slot, opcode),
            0x1e if program.byte(operands) & 0x0f <= 9 => {
                parameter_arithmetic(ram, program, &mut pc, state);
            }
            0x1f if program.byte(operands) & 0x0f <= 9 => {
                conditional(ram, record, program, &mut pc, state.arithmetic_flags);
            }
            0x20..=0x27 => {
                if event::dispatch(ram, program, &mut pc, slot, opcode) {
                    yield_sequence(ram, record, program, pc);
                    return Ok(());
                }
            }
            0x2c => pc.advance(1),
            0x2e => install_gain_curve(ram, program, &mut pc, state),
            0x2f => copy_parameter(ram, program, &mut pc, state, chip).ok_or(boundary)?,
            _ => return Err(boundary),
        }
    }
}

/// Routines 0x25ca and 0x266a. The former jumps while counting down.
/// The latter falls through while counting down, then takes its target.
fn repeat(
    ram: &mut SharedRam<'_>,
    record: u16,
    program: Program<'_>,
    pc: &mut ScriptPc,
    skip: bool,
) {
    let (depth_field, stack) = if skip {
        (LOOP_DEPTH, SKIP_STACK)
    } else {
        (CALL_DEPTH + 1, REPEAT_STACK)
    };
    let depth = ram.byte(record + depth_field);
    let next = record + stack + 4 * u16::from(depth);
    let expired = if depth != 0 && ram.word(next - 2) == pc.offset && ram.byte(next - 3) == pc.bank
    {
        let remaining = ram.byte(next - 4).wrapping_sub(1);
        ram.set_byte(next - 4, remaining);
        if remaining == 0 {
            ram.set_byte(record + depth_field, depth - 1);
        }
        remaining == 0
    } else {
        let count = program.byte(pc.address());
        if skip {
            ram.set_byte(next, count.wrapping_sub(1));
            ram.set_byte(next + 1, pc.bank);
            ram.set_word(next + 2, pc.offset);
        } else {
            ram.set_word(next + 2, pc.offset);
            ram.set_byte(next, count);
            ram.set_byte(next + 1, pc.bank);
        }
        ram.set_byte(record + depth_field, depth.wrapping_add(1));
        false
    };
    if expired == skip {
        *pc = pc.target(program, 1);
        ram.set_byte(record + BANK, pc.bank);
    } else {
        pc.advance(4);
    }
}

/// Routine 0x18c0. A wait advances the previous deadline once per due visit.
fn yield_sequence(ram: &mut SharedRam<'_>, record: u16, program: Program<'_>, pc: ScriptPc) {
    let increment = if ram.byte(record + TEMPO_PARAMETER) != 0 {
        ram.word(ram.word(record + TEMPO_SOURCE))
    } else {
        let rate = ram.byte(record + TEMPO_RATE);
        let rate_for_tick = match ram.byte(record + TEMPO_MODE) {
            0 => rate,
            0xff => {
                let fixed = u16::from_be_bytes([rate, ram.byte(record + TEMPO_FRACTION)]);
                let product = u32::from(fixed) * u32::from(ram.byte(record + TEMPO_MULTIPLIER));
                let next = product >> 7;
                if next < 0x100 || product >= 0x800000 {
                    let limit = if product >= 0x800000 { 0xff } else { 1 };
                    ram.set_byte(record + TEMPO_RATE, limit);
                    ram.set_byte(record + TEMPO_MODE, 0);
                    limit
                } else {
                    ram.set_byte(record + TEMPO_FRACTION, next as u8);
                    ram.set_byte(record + TEMPO_RATE, (next >> 8) as u8);
                    rate
                }
            }
            steps => {
                ram.set_byte(record + TEMPO_MODE, steps - 1);
                loop {
                    let cursor = ram.word(record + TEMPO_TABLE_CURSOR);
                    let value = program.byte(ScriptPc::new(pc.bank, cursor).address());
                    if value == 0xff {
                        ram.set_byte(record + TEMPO_MODE, 0xfe);
                        ram.set_word(
                            record + TEMPO_TABLE_CURSOR,
                            ram.word(record + TEMPO_TABLE_START),
                        );
                    } else {
                        ram.set_byte(record + TEMPO_RATE, value);
                        ram.set_word(record + TEMPO_TABLE_CURSOR, cursor.wrapping_add(1));
                        break value;
                    }
                }
            }
        };
        u16::from(rate_for_tick) * u16::from(ram.byte(record + TEMPO_TICKS))
    };
    ram.set_word(record + DUE, ram.word(record + DUE).wrapping_add(increment));
    ram.set_word(record + PC, pc.offset);
}

#[derive(Debug, Clone)]
pub(crate) struct InterpreterState {
    /// 0xfffdec, written by opcode 02.
    pub(crate) sound_control: u16,
    /// 0xfffe3c, the ROM dispatch slot for the selected gain helper.
    pub(crate) gain_routine: u16,
    /// 0xfffdd4, shared by arithmetic flags and the release countdown.
    pub(crate) arithmetic_flags: u8,
    /// 0xfffdf8, advanced by the random parameter operation.
    random: u16,
    /// 0xfffe02, the aligned modulation feedback word.
    pub(crate) modulation_random: u16,
}

impl Default for InterpreterState {
    fn default() -> Self {
        Self {
            sound_control: 0,
            gain_routine: 0x301e,
            arithmetic_flags: 0,
            random: 0x5500,
            modulation_random: 0x5500,
        }
    }
}

impl InterpreterState {
    fn mapped_word(&mut self, address: u32) -> Option<&mut u16> {
        match address & !1 {
            0xfffdec => Some(&mut self.sound_control),
            0xfffdf8 => Some(&mut self.random),
            0xfffe3c => Some(&mut self.gain_routine),
            _ => None,
        }
    }
}

/// Routine 0x1db8 decodes the destination and RHS independently.
fn parameter_arithmetic(
    ram: &mut SharedRam<'_>,
    program: Program<'_>,
    pc: &mut ScriptPc,
    state: &mut InterpreterState,
) {
    let mode = program.byte(pc.address());
    let mut destination = program.byte(pc.address() + 1);
    pc.advance(2);
    if mode & 0x40 != 0 {
        destination = ram.parameter(destination) as u8;
    }
    let (rhs, width) = parameter_operand(ram, program, pc.address(), mode << 2);
    pc.advance(width);
    let lhs = ram.parameter(destination);
    let (value, carry) = match mode & 0x0f {
        0 => (rhs, false),
        1 => lhs.overflowing_add(rhs),
        2 => lhs.overflowing_sub(rhs),
        3 => {
            let product = u32::from(lhs) * u32::from(rhs);
            if product <= u32::from(u16::MAX) {
                (product as u16, false)
            } else {
                ((product >> 16) as u16, true)
            }
        }
        4 => (lhs.checked_div(rhs).unwrap_or(u16::MAX), false),
        5 => (lhs.checked_rem(rhs).unwrap_or(0), false),
        6 => {
            let [hi, lo] = state.random.to_be_bytes();
            state.random = ((state.random << 1) | u16::from((hi ^ lo) >> 6 & 1)).max(1);
            (state.random.checked_rem(rhs).unwrap_or(0), false)
        }
        7 => (lhs & rhs, false),
        8 => (lhs | rhs, false),
        9 => (lhs ^ rhs, false),
        _ => unreachable!(),
    };
    ram.set_parameter(destination, value);
    state.arithmetic_flags = u8::from(carry) | (u8::from(value & 0x8000 != 0) << 3);
}

/// Routines 0x1de2 and 0x2034 share these four operand forms.
fn parameter_operand(
    ram: &SharedRam<'_>,
    program: Program<'_>,
    address: u32,
    mode: u8,
) -> (u16, u16) {
    let byte = program.byte(address);
    match mode >> 6 {
        0 => (ram.parameter(byte), 1),
        1 => (ram.parameter(ram.parameter(byte) as u8), 1),
        2 => (u16::from(byte), 1),
        _ => (program.le_word(address), 2),
    }
}

/// Routine 0x1f26 compares the second encoded operand to the first.
fn conditional(
    ram: &mut SharedRam<'_>,
    record: u16,
    program: Program<'_>,
    pc: &mut ScriptPc,
    flags: u8,
) {
    let mode = program.byte(pc.address());
    let (first, width) = parameter_operand(ram, program, pc.address() + 1, mode);
    pc.advance(width);
    let (second, width) = parameter_operand(ram, program, pc.address() + 1, mode << 2);
    // 0x2026 advances past the first operand. For the second only the
    // extra byte of a word advances the PC before the indexed target read.
    pc.advance(width - 1);
    let take_first = match mode & 0x0f {
        0 => second == first,
        1 => second != first,
        2 => second <= first,
        3 => second >= first,
        4 => second < first,
        5 => second > first,
        6 => flags & 1 == 0,
        7 => flags & 1 != 0,
        8 => flags & 8 == 0,
        9 => flags & 8 != 0,
        _ => unreachable!(),
    };
    *pc = pc.target(program, if take_first { 2 } else { 5 });
    ram.set_word(record + PC, pc.offset);
    ram.set_byte(record + BANK, pc.bank);
}

/// Routine 0x2848 installs a gain curve in shared RAM. Its use during
/// voice processing starts at the instrument and active-voice boundaries.
fn install_gain_curve(
    ram: &mut SharedRam<'_>,
    program: Program<'_>,
    pc: &mut ScriptPc,
    state: &mut InterpreterState,
) {
    for offset in 0x0180..0x01c0 {
        ram.set_byte(offset, program.byte(pc.address()));
        pc.advance_linear(1);
    }
    state.gain_routine = 0x2fd0;
}

/// Routine 0x286e moves bytes through the high parameter lane, or aligned
/// words through both lanes. Operand reads here increment the full PC.
fn copy_parameter(
    ram: &mut SharedRam<'_>,
    program: Program<'_>,
    pc: &mut ScriptPc,
    state: &mut InterpreterState,
    chip: &mut TimedChip<'_>,
) -> Option<()> {
    let operands = pc.address();
    let mode = program.byte(operands);
    if mode.wrapping_sub(4) as i8 >= 0 {
        return Some(());
    }
    let parameter = shared::parameter_offset(program.byte(operands + 1));
    let mut address = pc.target(program, 2).address();
    if mode & 1 != 0 || mode > 3 {
        address &= !1;
    }
    let shared = address >> 16 == 0x20;
    let chip_address = (0xa00000..0xa08000).contains(&address);
    if address >= 0xfffd10 || (0xc00000..0xc00004).contains(&address) {
        // Copy to or from the private state this driver models. Other
        // internal devices and input ports require the full board bus.
        let word = state.mapped_word(address)?;
        let lane = (address & 1) as usize;
        match mode {
            0 => ram.set_byte(parameter, word.to_be_bytes()[lane]),
            1 => ram.set_word(parameter, *word),
            2 => {
                let mut bytes = word.to_be_bytes();
                bytes[lane] = ram.byte(parameter);
                *word = u16::from_be_bytes(bytes);
            }
            _ => *word = ram.word(parameter),
        }
        pc.advance_linear(5);
        return Some(());
    }

    let offset = address as u16;
    match mode {
        0 => {
            let value = if shared {
                ram.byte(offset)
            } else if chip_address {
                chip.read_byte(offset)
            } else {
                program.byte(address)
            };
            ram.set_byte(parameter, value);
        }
        1 => {
            let value = if shared {
                ram.word(offset)
            } else if chip_address {
                chip.read_word(offset)
            } else {
                u16::from_be_bytes([program.byte(address), program.byte(address + 1)])
            };
            ram.set_word(parameter, value);
        }
        2 => {
            let value = ram.byte(parameter);
            if shared {
                ram.set_byte(offset, value);
            } else if chip_address {
                chip.write_byte(offset, value);
            }
        }
        _ => {
            let value = ram.word(parameter);
            if shared {
                ram.set_word(offset, value);
            } else if chip_address {
                chip.write_word(offset, value);
            }
        }
    }
    pc.advance_linear(5);
    Some(())
}

/// Host recovery policy: hard-silence this sequence's owned voices and
/// discard pending events, then retire its mailbox through the normal path.
pub(crate) fn silence_boundary(
    ram: &mut SharedRam<'_>,
    index: u16,
    state: &mut InterpreterState,
    chip: &mut TimedChip<'_>,
) {
    for voice in 0..shared::SLOTS {
        let owner = ram.word(VOICE_OWNERS + voice * 2);
        let lanes = Slot(index).lane(0)..Slot(index).lane(LANES_PER_SLOT);
        // A displaced sequence can retain a weaker claim. Its replacement
        // owns the hardware voice and must keep playing.
        if lanes.contains(&owner) {
            let record = crate::driver::voice_record(voice as u8);
            ram.set_word(record + 0x38, 0);
            ram.set_byte(
                record + crate::driver::EVENT_READ,
                ram.byte(record + crate::driver::EVENT_WRITE),
            );
            chip.write_word(
                voice * crate::chip_bus::VOICE_STRIDE + crate::chip_bus::VOICE_FLAGS,
                0,
            );
        }
    }
    let slot = Slot(index);
    finish(ram, slot, slot.record(), state, chip);
}
