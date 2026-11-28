//! H8 physical voice event application (0x29dc) and update (0x30b0).
//! The record offsets below are relative to the physical voice in shared RAM.

mod pan;
mod pitch;

use self::pan::PanUpdate;
use self::pitch::{ENVELOPE_PITCH, GLIDE_PITCH, MODULATED_PITCH};
use crate::c352::flags::{BUSY, KEYON, LINK, LOOPHIST};
use crate::chip_bus::{TimedChip, VOICE_FLAGS};
use crate::sequence::{InterpreterState, Program};
use crate::shared::SharedRam;

const WAVE_INDEX: u16 = 0x00;
const ATTENUATION: u16 = 0x02;
const PAN_SELECTOR: u16 = 0x03;
const NOTE_FRACTION: u16 = 0x04;
const NOTE: u16 = 0x05;
const LEVEL_ENVELOPE: u16 = 0x06;
const PITCH_ENVELOPE: u16 = 0x07;
const RELEASE_DELAY: u16 = 0x09;
const WAVE_START_OFFSET: u16 = 0x0a;
const TRANSPOSE: u16 = 0x0b;
const MODULATION_SELECTOR: u16 = 0x0c;
const GLIDE_RATE: u16 = 0x0d;
const PAN_MODE: u16 = 0x0e;
const PITCH_PARAMETER: u16 = 0x0f;
const WAVE_POINTER: u16 = 0x10;
const LINK_POINTER: u16 = 0x12;
const BANK: u16 = 0x14;
const LEVEL_STEP: u16 = 0x18;
const LEVEL_TARGET: u16 = 0x1a;
const LEVEL_TABLE: u16 = 0x1c;
const LEVEL: u16 = 0x1e;
const LEVEL_CURSOR: u16 = 0x20;
const FLAGS: u16 = 0x2c;
const RELEASE: u16 = 0x2e;
const LINK_STATE: u16 = 0x32;
const ACTIVE: u16 = 0x38;
const SOURCE: u16 = 0x3c;
const WAVE_PITCH: u16 = 0x46;
const LEVEL_SOURCE: u16 = 0x48;
const LEVEL_ROUTINE: u16 = 0x5c;
const NO_OP: u16 = 0x32f6;

pub(crate) struct Voice<'a, 'ram, 'rom, 'bus> {
    pub(crate) ram: &'a mut SharedRam<'ram>,
    pub(crate) program: Program<'rom>,
    pub(crate) chip: TimedChip<'bus>,
    pub(crate) record: u16,
    pub(crate) register: u16,
    pub(crate) gain_mask: u8,
    pub(crate) state: &'a mut InterpreterState,
}

impl Voice<'_, '_, '_, '_> {
    fn byte(&self, field: u16) -> u8 {
        self.ram.byte(self.record + field)
    }
    fn word(&self, field: u16) -> u16 {
        self.ram.word(self.record + field)
    }
    fn set_byte(&mut self, field: u16, value: u8) {
        self.ram.set_byte(self.record + field, value);
    }
    fn set_word(&mut self, field: u16, value: u16) {
        self.ram.set_word(self.record + field, value);
    }
    fn write(&mut self, register: u16, value: u16) {
        self.chip.write_word(self.register + register, value);
    }

    /// Routine 0x29dc applies the event retained by the ring consumer.
    pub(crate) fn apply(&mut self, event: u16) {
        let source = self.ram.word(event + 4);
        self.set_word(SOURCE, source);
        self.set_word(LEVEL_SOURCE, self.ram.word(event + 6));
        let [value, kind] = self.ram.word(event + 2).to_be_bytes();
        if value == 0x7f && kind & 0x7f == 0 {
            self.key_release();
            return;
        }
        for field in [ATTENUATION, NOTE_FRACTION] {
            self.set_word(field, self.ram.word(source + field));
        }
        match kind & 0x7f {
            1 => self.set_byte(ATTENUATION, value),
            2 => (),
            3 => {
                self.ram.set_byte(source + PAN_MODE, 0x7f);
                self.set_byte(PAN_SELECTOR, value);
            }
            _ if value & 0x80 != 0 => self.load_wave(u16::from(value & 0x7f)),
            _ => self.set_byte(NOTE, value),
        }
        if matches!(kind & 0x7f, 1..=3) || value & 0x80 == 0 {
            self.set_word(WAVE_START_OFFSET, self.ram.word(source + WAVE_START_OFFSET));
            let index = self.ram.word(source);
            if index & 0x8000 != 0 {
                self.ram.set_word(source, index & 0x7fff);
                self.load_wave(index & 0x7fff);
            } else if index != self.word(WAVE_INDEX) {
                self.load_wave(index);
            } else if self.byte(LINK_STATE) != 0 {
                self.write_wave(self.word(WAVE_POINTER), self.word(FLAGS));
            }
        }
        for field in [LEVEL_ENVELOPE, 8, MODULATION_SELECTOR, PAN_MODE] {
            self.set_word(field, self.ram.word(source + field));
        }
        self.set_byte(NOTE, self.byte(NOTE).wrapping_add(self.byte(TRANSPOSE)));
        self.set_byte(ACTIVE, 0xff);
        if kind & 0x80 == 0 {
            self.write(VOICE_FLAGS, 0);
            self.init_pitch_envelope();
            self.init_level_envelope();
            self.set_word(ENVELOPE_PITCH, 0);
            self.set_word(MODULATED_PITCH, 0);
            self.init_pan();
            self.init_modulation();
            self.write(8, self.word(BANK));
            self.write(VOICE_FLAGS, self.word(FLAGS) | KEYON);
        }
    }

    /// Routine 0x30b0 updates the active voice after the event, including
    /// the first tick when the key-on bit is set and busy is still clear.
    pub(crate) fn update(&mut self) -> u8 {
        let flags = self.chip.read_word(self.register + VOICE_FLAGS);
        if flags < KEYON {
            self.set_byte(ACTIVE, 0);
            return (flags >> 8) as u8;
        }
        if flags & (BUSY | LINK) == (BUSY | LINK) {
            self.link_wave();
        }
        let parameter = self.byte(PITCH_PARAMETER);
        if parameter != 0 {
            let [note, fraction] = self.ram.parameter(parameter).to_be_bytes();
            self.set_byte(NOTE, note);
            self.set_byte(NOTE_FRACTION, fraction);
        }
        self.update_level();
        // The H8 continues the pass even when the envelope turns off the key.
        self.update_pitch_envelope();
        let dividend_high = self.glide();
        self.update_modulation(dividend_high);
        let pitch = [GLIDE_PITCH, ENVELOPE_PITCH, MODULATED_PITCH, WAVE_PITCH]
            .iter()
            .fold(self.state.sound_control, |pitch, &field| {
                pitch.wrapping_add(self.word(field))
            });
        let address = 0x425c + u32::from(((pitch >> 8) as u8) << 1);
        let base = self.rom_word_be(address);
        let delta = self.rom_word_be(address + 2).wrapping_sub(base);
        let increment = ((u32::from(delta) * u32::from(pitch & 0xff)) >> 8) as u16;
        let frequency = base.wrapping_add(increment);
        self.write(4, frequency);
        let attenuation = self
            .byte(LEVEL)
            .saturating_add(self.byte(ATTENUATION))
            .saturating_add(self.ram.byte(self.word(LEVEL_SOURCE)));
        let pan = match self.update_pan((frequency >> 8) as u8) {
            PanUpdate::Gains(pan) => pan,
            PanUpdate::KeepGains(high) => return high,
        };
        let gains = pan.map(|offset| {
            offset
                .checked_add(attenuation)
                .map_or(0, |index| self.program.byte(0x415c + u32::from(index)))
        });
        self.state.arithmetic_flags = gains[0];
        self.write(0, u16::from_be_bytes([gains[0], gains[1]]));
        self.write(2, u16::from_be_bytes([gains[2], gains[3]]));
        gains[2]
    }

    /// Routine 0x3d76 decodes the six little-endian words from the local ROM.
    fn load_wave(&mut self, index: u16) {
        self.set_word(WAVE_INDEX, index);
        let pointer = self.pointer(0x8002, index);
        self.set_word(WAVE_POINTER, pointer);
        self.set_word(WAVE_PITCH, self.rom_word_le(pointer, 0));
        self.set_word(BANK, self.rom_word_le(pointer, 2));
        let flags = self.rom_word_le(pointer, 4);
        self.set_word(FLAGS, flags);
        self.write_wave(pointer, flags);
    }

    /// Routines 0x3dc2 and 0x3e16 program the sample addresses even when
    /// retriggering the current linked wave.
    fn write_wave(&mut self, pointer: u16, flags: u16) {
        self.write(
            0x0a,
            self.rom_word_le(pointer, 6)
                .wrapping_add(u16::from(self.byte(WAVE_START_OFFSET))),
        );
        self.write(0x0c, self.rom_word_le(pointer, 8));
        self.write(0x0e, self.rom_word_le(pointer, 10));
        self.set_word(LINK_POINTER, pointer.wrapping_add(2));
        self.set_byte(LINK_STATE, if flags & LINK != 0 { 0xff } else { 0 });
    }

    /// Routine 0x353c handles a C352 loop-history notification.
    fn link_wave(&mut self) {
        let mut pointer = self.word(LINK_POINTER);
        if self.byte(LINK_STATE) & 0x80 != 0 {
            self.set_byte(LINK_STATE, 0x7f);
            self.write(0x0e, self.rom_word_le(pointer, 12));
            self.write(0x0a, self.rom_word_le(pointer, 8));
            if self.rom_word_le(pointer, 10) & 1 != 0 {
                self.set_word(LEVEL_ENVELOPE, self.word(LEVEL_ENVELOPE).wrapping_add(1));
            }
            self.set_word(LINK_POINTER, pointer.wrapping_add(8));
            return;
        }
        if self.chip.read_word(self.register + VOICE_FLAGS) & LOOPHIST == 0 {
            return;
        }
        let end = self.rom_word_le(pointer, 6);
        self.write(0x0c, end);
        let flags = self.rom_word_le(pointer, 2);
        // At 0x35c4 r5l still holds the low byte of dispatch target
        // 0x353c, so bit 5 is set regardless of the descriptor flags.
        pointer = if self.rom_byte(pointer, 9) & 0x80 != 0 {
            self.rom_word_le(pointer, 10)
        } else {
            pointer.wrapping_add(8)
        };
        self.write(
            VOICE_FLAGS,
            (flags & !1) | (self.rom_word_le(pointer, 2) >> 15),
        );
        self.write(0x0e, self.rom_word_le(pointer, 4));
        self.write(0x0a, self.rom_word_le(pointer, 0));
        self.set_word(LINK_POINTER, pointer);
    }

    /// Routines 0x2a70 and 0x3cc8 perform a release or immediate key clear.
    fn key_release(&mut self) {
        if self.byte(LEVEL_ENVELOPE) == 0 {
            self.key_clear();
        } else {
            self.set_byte(RELEASE, 1);
        }
    }

    /// Routine 0x3cc8 clears flags before the active byte.
    fn key_clear(&mut self) {
        self.write(VOICE_FLAGS, 0);
        self.set_byte(ACTIVE, 0);
    }

    /// Routine 0x2b80 initializes the envelope selector and its first pair.
    fn init_level_envelope(&mut self) {
        let selector = self.byte(LEVEL_ENVELOPE);
        if selector == 0 {
            self.set_byte(LEVEL, 0);
            self.set_word(LEVEL_ROUTINE, NO_OP);
            return;
        }
        let table_entry = self.table(0x8006, u16::from(selector - 1) * 2);
        let pointer = self.rom_word_le(table_entry, 0);
        self.set_word(LEVEL_TABLE, table_entry);
        self.set_byte(RELEASE, self.byte(RELEASE_DELAY));
        if self.rom_byte(pointer, 0) < 0x80 {
            self.set_word(LEVEL, 0xffff);
        }
        self.level_segment(pointer);
    }

    /// Routine 0x3cb0 decodes transitions, holds and termination.
    fn level_segment(&mut self, mut pointer: u16) {
        loop {
            let mut rate = self.rom_byte(pointer, 0);
            if rate == 0 {
                let offset = u16::from(self.rom_byte(pointer, 1)) * 2;
                pointer = self.rom_word_le(self.word(LEVEL_TABLE).wrapping_add(offset), 0);
                rate = self.rom_byte(pointer, 0);
            } else if rate >= 0xfe {
                if rate == 0xfe {
                    self.set_word(LEVEL_ROUTINE, 0x3c62);
                } else {
                    self.key_clear();
                }
                return;
            }
            let target = self.rom_byte(pointer, 1);
            pointer = pointer.wrapping_add(2);
            self.set_word(LEVEL_CURSOR, pointer);
            self.set_byte(LEVEL_TARGET, target);
            let current = self.byte(LEVEL);
            if target != current {
                self.set_word(
                    LEVEL_ROUTINE,
                    if target < current { 0x3c46 } else { 0x3c22 },
                );
                self.set_word(LEVEL_STEP, self.rate(rate));
                return;
            }
        }
    }

    /// Routines 0x3c14–0x3cac step the level and look ahead on release.
    fn update_level(&mut self) {
        let routine = self.word(LEVEL_ROUTINE);
        let mut pointer = self.word(LEVEL_CURSOR);
        let arrived = match routine {
            NO_OP => return,
            0x3c22 | 0x3c46 => {
                let current = self.word(LEVEL);
                let step = self.word(LEVEL_STEP);
                let (next, wrapped) = if routine == 0x3c22 {
                    current.overflowing_add(step)
                } else {
                    current.overflowing_sub(step)
                };
                self.set_word(LEVEL, next);
                let next_byte = self.byte(LEVEL);
                let target = self.byte(LEVEL_TARGET);
                wrapped
                    || if routine == 0x3c22 {
                        next_byte >= target
                    } else {
                        next_byte <= target
                    }
            }
            0x3c62 => false,
            _ => unreachable!("level routine {routine:04x}"),
        };
        if !arrived {
            let release = self.byte(RELEASE);
            if release == 0 {
                return;
            }
            self.set_byte(RELEASE, release - 1);
            if release != 1 {
                return;
            }
            loop {
                match self.rom_byte(pointer, 0) {
                    0xff => return self.key_clear(),
                    0xfe => {
                        pointer = pointer.wrapping_add(1);
                        break;
                    }
                    _ => pointer = pointer.wrapping_add(2),
                }
            }
        }
        self.set_byte(LEVEL, self.byte(LEVEL_TARGET));
        self.set_byte(LEVEL + 1, 0x80);
        self.level_segment(pointer);
    }

    /// Routine 0x3d46 reads a big-endian envelope-rate word.
    fn rate(&self, index: u8) -> u16 {
        self.rom_word_be(0x401c + u32::from(index) * 2)
    }

    fn rom_byte(&self, pointer: u16, offset: u16) -> u8 {
        self.program.byte(u32::from(pointer) + u32::from(offset))
    }

    fn rom_word_le(&self, pointer: u16, offset: u16) -> u16 {
        self.program.le_word(u32::from(pointer) + u32::from(offset))
    }

    fn rom_word_be(&self, address: u32) -> u16 {
        u16::from_be_bytes([self.program.byte(address), self.program.byte(address + 1)])
    }

    fn table(&self, header: u32, offset: u16) -> u16 {
        self.program.le_word(header).wrapping_add(offset)
    }

    fn pointer(&self, header: u32, index: u16) -> u16 {
        self.rom_word_le(self.table(header, index.wrapping_mul(2)), 0)
    }
}
