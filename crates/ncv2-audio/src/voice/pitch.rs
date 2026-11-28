//! Pitch envelope, glide and periodic modulation.

use super::{GLIDE_RATE, MODULATION_SELECTOR, NO_OP, NOTE, NOTE_FRACTION, PITCH_ENVELOPE, Voice};

const PITCH_CURSOR: u16 = 0x24;
const PITCH_PHASE: u16 = 0x26;
const PITCH_CURRENT: u16 = 0x27;
const PITCH_LOOP: u16 = 0x28;
const PITCH_VALUE: u16 = 0x2a;
const PITCH_SPEED: u16 = 0x2f;
const PITCH_DEPTH: u16 = 0x30;
pub(super) const ENVELOPE_PITCH: u16 = 0x40;
pub(super) const GLIDE_PITCH: u16 = 0x42;
pub(super) const MODULATED_PITCH: u16 = 0x44;
const MODULATION_ROUTINE: u16 = 0x5a;

impl Voice<'_, '_, '_, '_> {
    /// Routine 0x2b2c initializes the pitch envelope.
    pub(super) fn init_pitch_envelope(&mut self) {
        let selector = self.byte(PITCH_ENVELOPE);
        if selector == 0 {
            return;
        }
        self.set_byte(PITCH_PHASE, 0);
        let pointer = self.pointer(0x8004, u16::from(selector - 1));
        self.set_byte(PITCH_SPEED, self.rom_byte(pointer, 0));
        self.set_byte(PITCH_DEPTH, self.rom_byte(pointer, 1));
        self.set_word(PITCH_LOOP, pointer.wrapping_add(2));
        self.set_byte(PITCH_CURRENT, self.rom_byte(pointer, 2));
        self.set_word(PITCH_CURSOR, pointer.wrapping_add(3));
    }

    /// Routine 0x36be advances the pitch envelope with byte carry.
    pub(super) fn update_pitch_envelope(&mut self) {
        if self.byte(PITCH_ENVELOPE) == 0 {
            return;
        }
        let mut pointer = self.word(PITCH_CURSOR);
        let (phase, wrap) = self
            .byte(PITCH_PHASE)
            .overflowing_add(self.byte(PITCH_SPEED));
        self.set_byte(PITCH_PHASE, phase);
        if wrap {
            self.set_byte(PITCH_CURRENT, self.rom_byte(pointer, 0));
            pointer = pointer.wrapping_add(1);
            self.set_word(PITCH_CURSOR, pointer);
        }
        let current = self.byte(PITCH_CURRENT);
        match self.rom_byte(pointer, 0) {
            0xfd => {
                self.set_byte(PITCH_SPEED, self.rom_byte(pointer, 1));
                self.set_byte(PITCH_DEPTH, self.rom_byte(pointer, 2));
                self.set_word(PITCH_CURSOR, pointer.wrapping_add(3));
                self.set_word(PITCH_LOOP, pointer.wrapping_add(3));
            }
            0xfe => {
                self.set_byte(PITCH_PHASE, 0);
                self.set_word(PITCH_CURSOR, self.word(PITCH_LOOP));
            }
            next if next >= 0xf0 => {
                self.set_byte(PITCH_VALUE, current);
                self.set_byte(PITCH_VALUE + 1, 0);
                self.scale_pitch_envelope();
                self.set_byte(PITCH_ENVELOPE, 0);
            }
            next => {
                let value = i16::from(next) - i16::from(current);
                self.set_word(
                    PITCH_VALUE,
                    (u16::from(current) << 8)
                        .wrapping_add(value.wrapping_mul(i16::from(phase)) as u16),
                );
                self.scale_pitch_envelope();
            }
        }
    }

    /// Routine 0x3788 scales around 0x6400 with one's complement below center.
    fn scale_pitch_envelope(&mut self) {
        let depth = self.byte(PITCH_DEPTH);
        if depth != 0 {
            let value = self.word(PITCH_VALUE);
            let (magnitude, negative) = if value < 0x6400 {
                (0x6400 - value, true)
            } else {
                (value - 0x6400, false)
            };
            let scaled =
                ((u32::from(((magnitude as i16) >> 1) as u16) * u32::from(depth)) >> 8) as u16;
            self.set_word(ENVELOPE_PITCH, if negative { !scaled } else { scaled });
        }
    }

    /// Routine 0x3642 approaches the target note with a signed, quantized step.
    pub(super) fn glide(&mut self) -> u8 {
        let target = u16::from_be_bytes([self.byte(NOTE), self.byte(NOTE_FRACTION)]);
        let speed = self.byte(GLIDE_RATE);
        if speed == 0 {
            self.set_word(GLIDE_PITCH, target);
            return 0;
        }
        let current = self.word(GLIDE_PITCH);
        let delta = target.wrapping_sub(current) as i16;
        if delta == 0 {
            return 0;
        }
        let coarse = delta >> 8;
        let coarse = if delta < 0 { coarse - 1 } else { coarse + 1 };
        let step = coarse.wrapping_mul(i16::from(speed)) >> 1;
        let next = current.wrapping_add(step as u16);
        self.set_word(GLIDE_PITCH, next);
        if ((next.wrapping_sub(target) as i16) ^ delta) >= 0 {
            self.set_word(GLIDE_PITCH, target);
        }
        speed
    }

    /// Routine 0x2dbe loads the modulation record and its two ramp rates.
    pub(super) fn init_modulation(&mut self) {
        let selector = self.byte(MODULATION_SELECTOR);
        if selector == 0 {
            self.set_word(MODULATION_ROUTINE, NO_OP);
            return;
        }
        let pointer = self.table(0x800a, u16::from(selector - 1) * 8);
        self.set_word(MODULATION_ROUTINE, 0x3306);
        self.set_byte(0x54, self.rom_byte(pointer, 2));
        self.set_byte(0x55, 0);
        self.set_word(0x56, u16::from(self.rom_byte(pointer, 3)) << 8);
        self.set_word(0x50, self.rate(self.rom_byte(pointer, 6)));
        self.set_word(0x52, self.rate(self.rom_byte(pointer, 7)));
        self.set_word(0x58, 0);
        for (field, offset) in [(0x4c, 0), (0x4e, 1), (0x4d, 4), (0x4f, 5)] {
            self.set_byte(field, self.rom_byte(pointer, offset));
        }
    }

    /// Routines 0x32f8–0x348c advance the configured waveform.
    pub(super) fn update_modulation(&mut self, mut dividend_high: u8) {
        if self.word(MODULATION_ROUTINE) == NO_OP {
            return;
        }
        let delay = self.byte(0x4e);
        if delay != 0 {
            self.set_byte(0x4e, delay - 1);
            return;
        }
        for offset in [0, 2] {
            if let Some(value) = self.modulation_ramp(offset) {
                dividend_high = value;
            }
        }
        let speed = self.byte(0x54);
        let phase = self.byte(0x58);
        match self.byte(0x4c) {
            shape @ 0..=11 => {
                // The high nibble encodes the waveform, the low one its phase.
                let index = ((self.word(0x58) >> 5) as u8 & 0x0f) | (shape << 4);
                let cell = 0x3ebd + 2 * u32::from(index);
                let slope = self.program.byte(cell);
                let product =
                    ((u16::from(slope << 1) * u16::from(self.byte(0x59) << 3)) >> 8) as u8;
                let increment = if slope < 0x80 {
                    product
                } else {
                    product.wrapping_neg()
                };
                self.apply_modulation(self.program.byte(cell - 1).wrapping_add(increment));
                self.set_word(0x58, self.word(0x58).wrapping_add(u16::from(speed)));
            }
            12 => {
                let next = phase.wrapping_add(speed);
                self.set_byte(0x58, next);
                self.apply_modulation(next);
            }
            13 => {
                let position = self.byte(0x59);
                if phase == position {
                    let next = self.modulation_random();
                    self.set_byte(0x58, next);
                    return;
                }
                let from = position as i8;
                let to = phase as i8;
                let next = if from < to {
                    i16::from(from) + i16::from(speed)
                } else {
                    i16::from(from) - i16::from(speed)
                };
                if (from < to && next >= i16::from(to)) || (from > to && next < i16::from(to)) {
                    let target = self.modulation_random();
                    self.set_byte(0x58, target);
                } else {
                    self.set_byte(0x59, next as u8);
                    self.apply_modulation(next as u8);
                }
            }
            14 => {
                let next = phase.wrapping_add(1);
                self.set_byte(0x58, next);
                if next == speed {
                    self.set_byte(0x58, 0);
                    let value = self.modulation_random();
                    self.apply_modulation(value);
                }
            }
            _ => {
                let next = phase.wrapping_sub(1);
                self.set_byte(0x58, next);
                if next >= 0x80 {
                    let random = self.modulation_random();
                    let dividend = u16::from_be_bytes([dividend_high, random]);
                    let remainder = dividend
                        .checked_rem(u16::from(speed))
                        .map_or(dividend_high, |value| value as u8);
                    self.set_byte(0x58, remainder);
                    let value = self.modulation_random();
                    self.apply_modulation(value);
                }
            }
        }
    }

    /// Routine 0x34b6 slews the modulation rate or depth.
    fn modulation_ramp(&mut self, offset: u16) -> Option<u8> {
        let field = 0x54 + offset;
        let target = self.byte(0x4d + offset);
        let initial = self.byte(field);
        if initial == target {
            return None;
        }
        let step = self.word(0x50 + offset);
        let increasing = initial < target;
        let increment = if increasing {
            step
        } else {
            step.wrapping_neg()
        };
        let (next, carry) = self.word(field).overflowing_add(increment);
        self.set_word(field, next);
        let next = (next >> 8) as u8;
        let overflow = !(increasing ^ carry);
        let crossed = increasing ^ (next < target);
        if overflow || next == target || crossed {
            self.set_byte(field, target);
            self.set_byte(field + 1, 0);
        }
        // r1l survives into the high dividend byte at 0x3352.
        let direction = u8::from(increasing);
        Some(if overflow || next == target {
            direction
        } else {
            (direction + u8::from(next < target)) >> 1
        })
    }

    /// Routine 0x348e advances the feedback word. The word access
    /// encoded at odd address 0xfffe03 uses the aligned 0xfffe02 beat.
    fn modulation_random(&mut self) -> u8 {
        let word = self.state.modulation_random;
        let [high, low] = word.to_be_bytes();
        let feedback = (high ^ low) >> 6 & 1;
        let shifted = (word << 1) | u16::from(feedback);
        self.state.modulation_random = if shifted == 0 { 0x0100 } else { shifted };
        (self.state.modulation_random >> 8) as u8
    }

    /// Routine 0x350c scales the signed modulation value by its current depth.
    fn apply_modulation(&mut self, value: u8) {
        let product = u16::from((value as i8).unsigned_abs()) * u16::from(self.byte(0x56));
        let result = if value < 0x80 { product } else { !product };
        self.set_word(MODULATED_PITCH, ((result as i16) >> 2) as u16);
    }
}
