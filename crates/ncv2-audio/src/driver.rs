//! Native timer, cold initialization, reset and sound dispatch.

use ncv2_rom::RomSet;

use crate::chip_bus::{
    APERTURE, BusTime, C352Bus, CONTROL, ChipBus, KEY_STROBE, TimedChip, VOICE_FLAGS, VOICE_STRIDE,
};
use crate::sequence::{self, InterpreterState, Program, ScriptPc};
use crate::shared::{self, GAIN_MASK, MAILBOX, RESET, RESET_BUSY, RESET_REQUEST, SharedRam};
use crate::voice::Voice;

pub const H8_CLOCK_HZ: u64 = 16_384_000;
/// Isolated timer cadence in H8 cycles, including nominal ISR reload latency.
pub const TIMER_PERIOD: u64 = 136_656;
/// Nominal first timer tick after cold release, including boot initialization.
pub const FIRST_TICK: u64 = 168_488;

const RAW_CONSUMER: u16 = 0x04fc;
const RAW_PRODUCER: u16 = 0x04fe;
const RAW_ENTRIES: u16 = 0x0500;
const VOICES: u16 = 0xc000;
const VOICE_RECORD_STRIDE: u16 = 0xc0;
const DESCRIPTOR: u16 = 0x00;
pub(crate) const EVENT_WRITE: u16 = 0x34;
pub(crate) const EVENT_READ: u16 = 0x35;
const EVENT_NEXT: u16 = 0x36;
const VOICE_STATUS: u16 = 0x38;
const UNKNOWN_VOICE_3E: u16 = 0x3e;
const EVENTS: u16 = 0x80;

const PITCH_TABLE_POINTER: u16 = 0x0586;
const UNKNOWN_058E: u16 = 0x058e;
const UNKNOWN_0590: u16 = 0x0590;
const UNKNOWN_0592: u16 = 0x0592;
const PRESETS: u16 = 0xe000;
const PRESETS_END: u16 = 0xf000;

/// First operation outside the native driver. RAM and bus events before
/// this boundary are committed. The driver then holds at the boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boundary {
    Opcode { slot: u16, address: u32, opcode: u8 },
}

/// Diagnostic emitted once per unsupported script location in recovery mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoundFault {
    pub boundary: Boundary,
    pub sound_id: u16,
}

#[derive(Debug, Clone)]
pub struct SoundDriver<'rom, B = C352Bus<'rom>> {
    program: crate::RomData<'rom>,
    bus: B,
    time: BusTime,
    next_tick: u64,
    clock: u16,
    gain_mask: u8,
    interpreter: InterpreterState,
    boundary: Option<Boundary>,
    strict: bool,
    faults: Vec<SoundFault>,
    pending_faults: Vec<SoundFault>,
}

impl<'rom> SoundDriver<'rom> {
    pub fn new(rom: &'rom RomSet, ram: &mut SharedRam<'_>) -> Self {
        Self::with_bus(rom, ram, C352Bus::new(&rom.samples))
    }
}

impl SoundDriver<'static> {
    /// Independent owned state for a live board (also cloned by hybrid retries).
    pub fn owned(rom: &RomSet, ram: &mut SharedRam<'_>) -> Self {
        let mut driver = SoundDriver::new(rom, ram);
        driver.bus.enable_output();
        SoundDriver {
            program: crate::RomData::Owned(rom.mcu.clone().into()),
            bus: driver.bus.into_owned(),
            time: driver.time,
            next_tick: driver.next_tick,
            clock: driver.clock,
            gain_mask: driver.gain_mask,
            interpreter: driver.interpreter,
            boundary: driver.boundary,
            strict: driver.strict,
            faults: driver.faults,
            pending_faults: driver.pending_faults,
        }
    }
}

impl<'rom, B: ChipBus> SoundDriver<'rom, B> {
    /// Release the sound program at clock zero and perform its cold writes.
    pub fn with_bus(rom: &'rom RomSet, ram: &mut SharedRam<'_>, bus: B) -> Self {
        let mut driver = Self {
            program: crate::RomData::Borrowed(&rom.mcu),
            bus,
            time: BusTime { cycle: 0, tick: 0 },
            next_tick: FIRST_TICK,
            clock: 0,
            gain_mask: 0,
            interpreter: InterpreterState::default(),
            boundary: None,
            strict: true,
            faults: Vec::new(),
            pending_faults: Vec::new(),
        };
        driver.startup(ram);
        driver
    }

    pub fn bus(&self) -> &B {
        &self.bus
    }

    pub fn bus_mut(&mut self) -> &mut B {
        &mut self.bus
    }

    /// Strict by default: differential callers must handle any boundary as failure.
    pub fn set_strict(&mut self, strict: bool) {
        self.strict = strict;
    }

    pub fn take_faults(&mut self) -> Vec<SoundFault> {
        std::mem::take(&mut self.pending_faults)
    }

    /// Drain device diagnostics without discarding the callback's storage.
    pub fn drain_faults(&mut self) -> impl Iterator<Item = SoundFault> + '_ {
        self.pending_faults.drain(..)
    }

    pub fn clock(&self) -> u16 {
        self.clock
    }

    pub fn next_tick(&self) -> u64 {
        self.next_tick
    }

    pub fn gain_mask(&self) -> u8 {
        self.gain_mask
    }

    /// Advance to a time relative to release. Driver events currently use
    /// the tick timestamp and retain ordering within it.
    pub fn advance_to(&mut self, cycle: u64, ram: &mut SharedRam<'_>) -> Result<(), Boundary> {
        assert!(cycle >= self.time.cycle, "sound time must be monotonic");
        if let Some(boundary) = self.boundary {
            return Err(boundary);
        }
        while self.next_tick <= cycle {
            self.time.cycle = self.next_tick;
            self.time.tick += 1;
            self.next_tick += TIMER_PERIOD;
            self.bus.advance_to(self.time.cycle);
            if let Err(boundary) = self.tick(ram) {
                if self.strict {
                    self.boundary = Some(boundary);
                    return Err(boundary);
                }
                let Boundary::Opcode { slot, .. } = boundary;
                let fault = SoundFault {
                    boundary,
                    sound_id: ram.word(shared::MAILBOX + slot * 2) & shared::SEQUENCE_ID,
                };
                if !self.faults.contains(&fault) {
                    self.faults.push(fault);
                    self.pending_faults.push(fault);
                }
                sequence::silence_boundary(
                    ram,
                    slot,
                    &mut self.interpreter,
                    &mut TimedChip {
                        bus: &mut self.bus,
                        time: self.time,
                    },
                );
            }
        }
        self.time.cycle = cycle;
        self.bus.advance_to(cycle);
        Ok(())
    }

    /// Routines 0x10b6/0x117c initialize sound, then 0x43ba posts the boot
    /// state of the board services area.
    fn startup(&mut self, ram: &mut SharedRam<'_>) {
        ram.set_word(PITCH_TABLE_POINTER, 0x425c);
        ram.clear_words(PRESETS, PRESETS_END);
        self.write_chip(CONTROL, 0x0e9f);
        ram.set_word(UNKNOWN_0592, 0);
        ram.set_word(RAW_CONSUMER, 0);
        ram.set_word(RAW_PRODUCER, 0);
        ram.set_word(GAIN_MASK, 0xffff);
        ram.set_byte(sequence::TEXT_COUNTER, 0xff);
        ram.set_byte(sequence::SEQUENCE_COUNT, shared::SLOTS as u8);
        ram.set_byte(sequence::VOICE_COUNT, shared::SLOTS as u8);
        ram.set_byte(UNKNOWN_0590, 0x38);
        ram.set_byte(UNKNOWN_058E, 2);

        self.reset(ram);

        Program(&self.program).copy_text(ram, &mut ScriptPc::new(0, 0x1170));
        if Program(&self.program).posts_boot_command() {
            ram.set_word(MAILBOX, shared::START);
        }

        ram.clear_words(0, MAILBOX);
        for index in 0..6u16 {
            ram.set_byte(
                0x0420 + index,
                Program(&self.program).byte(0x4334 + u32::from(index)),
            );
        }
        ram.set_byte(0x0030, 0xc0);
        ram.set_byte(0x0040, 0xc0);
        ram.set_byte(0x0002, 0x80);
    }

    /// Routine 0x14dc. Completion is observable after the last voice
    /// writes, and requested reset consumes this tick without scanning.
    fn reset(&mut self, ram: &mut SharedRam<'_>) {
        ram.set_word(RESET, RESET_BUSY);
        for slot in 0..shared::SLOTS {
            ram.set_word(MAILBOX + slot * 2, 0);
            ram.set_word(sequence::VOICE_OWNERS + slot * 2, 0);
        }
        ram.clear_words(sequence::RECORDS, sequence::VOICE_OWNERS);
        ram.clear_words(sequence::CLAIMS, sequence::CLAIM_LANES);
        for voice in 0..shared::SLOTS {
            let record = VOICES + voice * VOICE_RECORD_STRIDE;
            self.write_chip(voice * VOICE_STRIDE + VOICE_FLAGS, 0);
            for field in [VOICE_STATUS, UNKNOWN_VOICE_3E, EVENT_WRITE] {
                ram.set_word(record + field, 0);
            }
            ram.set_word(record + DESCRIPTOR, 0xffff);
            ram.set_word(record + EVENT_NEXT, record + EVENTS);
        }
        ram.set_word(RESET, 0);
    }

    /// Routine 0x122a advances the wrapping music clock before testing reset.
    fn tick(&mut self, ram: &mut SharedRam<'_>) -> Result<(), Boundary> {
        self.clock = self.clock.wrapping_add(0x40);
        if ram.byte(RESET) == RESET_REQUEST.to_be_bytes()[0] {
            self.reset(ram);
            return Ok(());
        }
        self.gain_mask = ram.byte(GAIN_MASK);
        let scan_completed = sequence::scan(
            ram,
            Program(&self.program),
            self.clock,
            &mut self.interpreter,
            &mut TimedChip {
                bus: &mut self.bus,
                time: self.time,
            },
        )?;
        if scan_completed {
            self.voice_pass(ram);
        }
        self.raw_queue(ram);
        Ok(())
    }

    /// Routine 0x28d4 applies due events, updates each active voice and strobes the keys.
    fn voice_pass(&mut self, ram: &mut SharedRam<'_>) {
        let count = ram.byte(sequence::VOICE_COUNT);
        for voice in 0..=u8::MAX {
            let record = voice_record(voice);
            let mut voice_state = Voice {
                record,
                register: u16::from(voice) * VOICE_STRIDE,
                chip: TimedChip {
                    bus: &mut self.bus,
                    time: self.time,
                },
                program: Program(&self.program),
                ram,
                state: &mut self.interpreter,
                gain_mask: self.gain_mask,
            };
            let ram = &mut *voice_state.ram;
            if ram.byte(record + EVENT_WRITE) != ram.byte(record + EVENT_READ)
                && sequence::due(ram.word(ram.word(record + EVENT_NEXT)), self.clock)
            {
                let event = Self::pop_due_events(ram, record, self.clock);
                voice_state.apply(event);
            }
            let active = voice_state.ram.word(record + VOICE_STATUS);
            let strobe_high = if active == 0 { 0 } else { voice_state.update() };
            if voice.wrapping_add(1) == count {
                // 0x29ac replaces only r0l before the word store at 0x29d4.
                self.write_chip(KEY_STROBE, u16::from_be_bytes([strobe_high, count]));
                break;
            }
        }
    }

    /// Routine 0x2918 retires older events and retains the last due record.
    /// A successor at an equal deadline remains pending.
    fn pop_due_events(ram: &mut SharedRam<'_>, record: u16, clock: u16) -> u16 {
        let producer = ram.byte(record + EVENT_WRITE);
        let mut consumer = ram.byte(record + EVENT_READ);
        let mut selected = ram.word(record + EVENT_NEXT);
        loop {
            consumer = consumer.wrapping_add(1);
            let next = event_record(record, consumer);
            ram.set_byte(record + EVENT_READ, consumer);
            ram.set_word(record + EVENT_NEXT, next);
            if consumer == producer || ram.word(next).wrapping_sub(clock) as i16 >= 0 {
                return selected;
            }
            selected = next;
        }
    }

    /// Routine 0x15aa. After the consumer byte wraps, the entry pointer
    /// keeps increasing until this drain finishes.
    fn raw_queue(&mut self, ram: &mut SharedRam<'_>) {
        let mut consumer = ram.byte(RAW_CONSUMER);
        let mut entry = RAW_ENTRIES + 4 * u16::from(consumer);
        while consumer != ram.byte(RAW_PRODUCER) {
            let target = ram.word(entry);
            if target < APERTURE {
                self.write_chip(target & !1, ram.word(entry + 2));
            }
            consumer = consumer.wrapping_add(1);
            ram.set_byte(RAW_CONSUMER, consumer);
            entry += 4;
        }
    }

    fn write_chip(&mut self, offset: u16, data: u16) {
        self.bus.write(self.time, offset, data, 0xffff);
    }
}

pub(crate) fn voice_record(voice: u8) -> u16 {
    VOICES.wrapping_add(u16::from(voice) * VOICE_RECORD_STRIDE)
}

pub(crate) fn event_record(voice_record: u16, cursor: u8) -> u16 {
    voice_record.wrapping_add(EVENTS + 8 * u16::from(cursor & 7))
}
