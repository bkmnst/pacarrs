//! Pan setup and the one- and two-axis pan stream handlers.

use super::{PAN_MODE, PAN_SELECTOR, SOURCE, Voice};
use crate::shared;

const PAN_CURVE: u32 = 0x411c;
const PAN_TIMER: u16 = 0x31;
const PAN_LOOP: u16 = 0x3e;
const PAN_PARAM: u16 = 0x5e;
const PAN_ROUTINE: u16 = 0x60;
const FIRST_STEP: u16 = 0x62;
const SECOND_STEP: u16 = 0x64;
const FIRST_POSITION: u16 = 0x66;
const SECOND_POSITION: u16 = 0x68;
const PAN_CURSOR: u16 = 0x6a;
const FIRST_TARGET: u16 = 0x6c;
const SECOND_TARGET: u16 = 0x6d;
const LAST_MODE: u16 = 0x6e;
const LAST_SELECTOR: u16 = 0x6f;
const FRONT_OFFSETS: u16 = 0x70;
const REAR_OFFSETS: u16 = 0x72;
const PAN_AXIS: u16 = 0x76;
const STATIC: u16 = 0x3242;

pub(super) enum PanUpdate {
    Gains([u8; 4]),
    /// The pan routine returned before the gain writes, leaving r0h for
    /// the strobe if this is the last voice.
    KeepGains(u8),
}

impl Voice<'_, '_, '_, '_> {
    /// Routine 0x2be4 selects static, parameter-driven or timed pan.
    pub(super) fn init_pan(&mut self) {
        let mut mode = self.byte(PAN_MODE);
        let selector = self.byte(PAN_SELECTOR);
        if matches!(mode, 0x79 | 0x7a | 0x7c | 0x7e) {
            let pointer = self.pointer(0x8008, u16::from(selector.wrapping_sub(1)));
            let mut count = self.rom_byte(pointer, 0);
            if count == 0 || count == 0xff {
                if count == 0xff {
                    if matches!(mode, 0x79 | 0x7a) && self.byte(LAST_SELECTOR) == selector {
                        return;
                    }
                    mode = if matches!(mode, 0x7a | 0x7e) {
                        0x7a
                    } else {
                        0x79
                    };
                    self.set_byte(LAST_MODE, mode);
                    self.set_byte(PAN_MODE, mode);
                    self.ram.set_byte(self.word(SOURCE) + PAN_MODE, mode);
                    self.set_byte(LAST_SELECTOR, selector);
                }
                count = 1;
            }
            self.set_byte(PAN_TIMER, count);
            let first = self.rom_byte(pointer, 1);
            self.set_byte(FIRST_POSITION + 1, first);
            self.set_byte(FIRST_TARGET, first);
            let (routine, cursor) = if matches!(mode, 0x7a | 0x7e) {
                (0x3868, pointer.wrapping_add(2))
            } else {
                self.set_byte(SECOND_POSITION + 1, self.rom_byte(pointer, 2));
                (0x399e, pointer.wrapping_add(3))
            };
            self.set_word(PAN_ROUTINE, routine);
            self.set_word(PAN_LOOP, cursor);
            self.set_word(PAN_CURSOR, cursor);
            return;
        }
        if mode < 0x80 {
            self.set_byte(LAST_MODE, mode);
            self.set_byte(LAST_SELECTOR, selector);
            if (0x40..=0x7d).contains(&mode) {
                self.set_word(PAN_PARAM, shared::parameter_offset(selector));
                self.set_word(PAN_ROUTINE, if mode == 0x7d { 0x382e } else { 0x37ee });
                return;
            }
        }
        let offsets = if mode == 0x7f {
            self.axis_offsets(selector)
        } else {
            Self::linear_offsets(selector, mode)
        };
        self.set_word(FRONT_OFFSETS, u16::from_be_bytes([offsets[0], offsets[1]]));
        self.set_word(REAR_OFFSETS, u16::from_be_bytes([offsets[2], offsets[3]]));
        self.set_word(PAN_ROUTINE, STATIC);
    }

    /// Routine 0x2f44 converts two signed pan controls into four offsets.
    fn linear_offsets(first: u8, second: u8) -> [u8; 4] {
        let scale = |value: u8| {
            if value & 0x80 == 0 {
                value << 2
            } else {
                !value << 2
            }
        };
        let mut offsets = [0u8; 4];
        let channel = usize::from(first & 0x80 != 0);
        offsets[channel] = scale(first);
        offsets[channel + 2] = scale(first);
        let pair = if second & 0x80 == 0 { 2 } else { 0 };
        for offset in &mut offsets[pair..pair + 2] {
            *offset = offset.saturating_add(scale(second));
        }
        offsets
    }

    /// Routines 0x2fd0/0x301e apply the selected curve and output pair.
    fn axis_offsets(&self, axis: u8) -> [u8; 4] {
        let control = (axis & self.gain_mask).wrapping_add(0x20);
        let index = control & 0x3f;
        let curve = |index| {
            if self.state.gain_routine == 0x2fd0 {
                self.ram.byte(0x180 + u16::from(index))
            } else {
                self.program.byte(PAN_CURVE + u32::from(index))
            }
        };
        let mut offsets = [0xff; 4];
        let (a, b) = match control >> 6 {
            0 => (0, 1),
            1 => (1, 3),
            2 => (3, 2),
            _ => (2, 0),
        };
        offsets[a] = curve(index);
        offsets[b] = curve(index ^ 0x3f);
        offsets
    }

    /// Routine 0x37e0 dispatches the current pan update.
    pub(super) fn update_pan(&mut self, high: u8) -> PanUpdate {
        match self.word(PAN_ROUTINE) {
            STATIC => {
                let [fl, fr] = self.word(FRONT_OFFSETS).to_be_bytes();
                let [rl, rr] = self.word(REAR_OFFSETS).to_be_bytes();
                PanUpdate::Gains([fl, fr, rl, rr])
            }
            0x37ee => {
                let [first, second] = self.ram.word(self.word(PAN_PARAM)).to_be_bytes();
                PanUpdate::Gains(Self::linear_offsets(first, second))
            }
            0x382e => PanUpdate::Gains(self.axis_offsets(self.ram.byte(self.word(PAN_PARAM) + 1))),
            0x3868 => {
                if self.pan_timer_expired() {
                    self.set_byte(FIRST_POSITION, self.rom_byte(self.word(PAN_CURSOR), 0));
                    self.set_byte(FIRST_POSITION, 0x80);
                    self.next_pan_segment(false, high)
                } else {
                    PanUpdate::Gains(self.axis_offsets(self.byte(FIRST_POSITION)))
                }
            }
            0x3968 | 0x397e => {
                let position = self.word(FIRST_POSITION);
                let step = self.word(FIRST_STEP);
                let (next, done) = if self.word(PAN_ROUTINE) == 0x3968 {
                    position.overflowing_sub(step)
                } else {
                    position.overflowing_add(step)
                };
                if done {
                    self.next_pan_segment(false, (next >> 8) as u8)
                } else {
                    self.set_word(FIRST_POSITION, next);
                    PanUpdate::Gains(
                        self.axis_offsets(
                            self.byte(FIRST_TARGET)
                                .wrapping_sub(self.byte(FIRST_POSITION)),
                        ),
                    )
                }
            }
            0x399e => {
                if self.pan_timer_expired() {
                    self.set_word(PAN_ROUTINE, 0x3b60);
                    self.next_pan_segment(true, high)
                } else {
                    PanUpdate::KeepGains(high)
                }
            }
            0x3b60 => {
                let axis = if self.byte(PAN_AXIS) == 0 {
                    FIRST_POSITION
                } else {
                    SECOND_POSITION
                };
                let target = if axis == FIRST_POSITION {
                    FIRST_TARGET
                } else {
                    SECOND_TARGET
                };
                let before = self.byte(axis).wrapping_sub(self.byte(target));
                for (position, step) in
                    [(FIRST_POSITION, FIRST_STEP), (SECOND_POSITION, SECOND_STEP)]
                {
                    self.set_word(position, self.word(position).wrapping_add(self.word(step)));
                }
                if (before ^ self.byte(axis).wrapping_sub(self.byte(target))) & 0x80 != 0 {
                    self.set_byte(FIRST_POSITION, 0x80);
                    self.set_byte(SECOND_POSITION, 0x80);
                    self.next_pan_segment(true, self.byte(SECOND_TARGET))
                } else {
                    PanUpdate::Gains(Self::linear_offsets(
                        self.byte(FIRST_POSITION),
                        self.byte(SECOND_POSITION),
                    ))
                }
            }
            routine => unreachable!("pan routine {routine:04x}"),
        }
    }

    /// Routines 0x3868/0x399e consume the pan wait byte.
    fn pan_timer_expired(&mut self) -> bool {
        let timer = self.byte(PAN_TIMER).wrapping_sub(1);
        self.set_byte(PAN_TIMER, timer);
        timer == 0
    }

    /// Routines 0x3894 and 0x39b4 load the next pan stream segment.
    fn next_pan_segment(&mut self, dual: bool, mut high: u8) -> PanUpdate {
        let mut pointer = self.word(PAN_CURSOR);
        loop {
            let command = self.rom_byte(pointer, 0);
            pointer = pointer.wrapping_add(1);
            match command {
                0x80 => {
                    self.set_word(PAN_ROUTINE, STATIC);
                    return PanUpdate::KeepGains(high);
                }
                0x81 => {
                    let source = self.word(SOURCE);
                    high = (source >> 8) as u8;
                    self.ram
                        .set_byte(source + 3, self.ram.byte(source + 3).wrapping_add(1));
                    self.set_byte(PAN_SELECTOR, self.byte(LAST_SELECTOR).wrapping_add(1));
                    // The two-axis handler tests r0l after loading the
                    // source word, so it uses that pointer's low byte.
                    let timer = if dual {
                        source as u8
                    } else {
                        self.rom_byte(pointer, 0)
                    };
                    pointer = pointer.wrapping_add(1);
                    if timer != 0xff {
                        self.set_byte(PAN_MODE, if dual { 0x7c } else { 0x7e });
                        self.set_byte(PAN_TIMER, timer);
                    }
                    let first = self.rom_byte(pointer, 0);
                    self.set_byte(FIRST_POSITION + 1, first);
                    self.set_byte(FIRST_TARGET, first);
                    pointer = pointer.wrapping_add(1);
                    if dual {
                        self.set_byte(SECOND_POSITION + 1, self.rom_byte(pointer, 0));
                        pointer = pointer.wrapping_add(1);
                    }
                    self.set_word(PAN_LOOP, pointer);
                    self.set_word(PAN_CURSOR, pointer);
                }
                0x82 => pointer = self.word(PAN_LOOP),
                0x83 => {
                    pointer = pointer.wrapping_add(if dual { 3 } else { 2 });
                    self.set_word(PAN_LOOP, pointer);
                }
                _ if dual => return PanUpdate::Gains(self.load_dual_pan(pointer, command)),
                _ => {
                    let rate = (command as i8).unsigned_abs();
                    self.set_word(PAN_ROUTINE, if command < 0x80 { 0x3968 } else { 0x397e });
                    self.set_word(FIRST_STEP, self.rate(rate));
                    let next = self.rom_byte(pointer, 0);
                    self.set_word(PAN_CURSOR, pointer.wrapping_add(1));
                    self.set_byte(FIRST_POSITION, next.wrapping_sub(self.byte(FIRST_TARGET)));
                    self.set_byte(FIRST_POSITION + 1, 0);
                    self.set_byte(FIRST_TARGET, next);
                    return PanUpdate::Gains(
                        self.axis_offsets(next.wrapping_sub(self.byte(FIRST_POSITION))),
                    );
                }
            }
        }
    }

    /// Routine 0x3a48 loads the pair of pan targets. The original zeros
    /// both scratch magnitude bytes before comparing and dividing them.
    fn load_dual_pan(&mut self, pointer: u16, command: u8) -> [u8; 4] {
        let step = self.rate(command);
        let first = self.rom_byte(pointer, 0);
        let second = self.rom_byte(pointer, 1);
        self.set_byte(FIRST_TARGET, first);
        self.set_byte(SECOND_TARGET, second);
        self.set_word(PAN_CURSOR, pointer.wrapping_add(2));
        let first_direction = self.byte(FIRST_POSITION).wrapping_sub(first) & 0x80 != 0;
        let second_direction = self.byte(SECOND_POSITION).wrapping_sub(second) & 0x80 != 0;
        let signed = |value: u16, ascending| {
            if ascending {
                value
            } else {
                value.wrapping_neg()
            }
        };
        self.set_word(SECOND_STEP, signed(step, second_direction));
        self.set_word(FIRST_STEP, signed(0, first_direction));
        self.set_byte(PAN_AXIS, 1);
        Self::linear_offsets(self.byte(FIRST_POSITION), self.byte(SECOND_POSITION))
    }
}
