//! ND-1 sound offsets, relative to either CPU's shared RAM base.

/// The whole dual-port image is visible to the sound program.
pub const LEN: usize = 0x10000;
pub const SLOTS: u16 = 32;
/// Main CPU posts commands here. The H8 consumes them in ascending order.
pub const MAILBOX: u16 = 0x0100;
/// One low H8 address word per slot.
pub const OWNERS: u16 = 0x0140;
/// 256 big-endian words, also used as independent byte lanes.
pub const PARAMETERS: u16 = 0x0200;
/// High byte requests reset, whole word reports busy and then completion.
pub const RESET: u16 = 0x0580;
pub const RESET_REQUEST: u16 = 0x5a5a;
pub const RESET_BUSY: u16 = 0xa5a5;
/// The H8 latches the high byte each normal tick.
pub const GAIN_MASK: u16 = 0x058a;
pub const START: u16 = 0x4000;
pub const ACTIVE: u16 = 0x8000;
pub const KEEP_OWNER: u16 = 0x0800;
pub const SEQUENCE_ID: u16 = 0x07ff;

pub const fn parameter_offset(index: u8) -> u16 {
    PARAMETERS + 2 * index as u16
}

/// A shared RAM write on the H8 bus. Addresses are aligned and byte writes
/// carry their data in the selected lane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedWrite {
    pub offset: u16,
    pub data: u16,
    pub mask: u16,
}

/// Borrow the main CPU's live image for the duration of a driver call.
pub struct SharedRam<'a> {
    image: &'a mut [u8; LEN],
    observe: Option<&'a mut dyn FnMut(SharedWrite)>,
}

impl std::fmt::Debug for SharedRam<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SharedRam").finish_non_exhaustive()
    }
}

impl<'a> SharedRam<'a> {
    pub fn new(image: &'a mut [u8]) -> Self {
        Self {
            image: image.try_into().expect("ND-1 shared RAM must be 64 KiB"),
            observe: None,
        }
    }

    pub fn observing(mut self, observe: &'a mut dyn FnMut(SharedWrite)) -> Self {
        self.observe = Some(observe);
        self
    }

    pub fn parameter(&self, index: u8) -> u16 {
        self.word(parameter_offset(index))
    }

    pub fn set_parameter(&mut self, index: u8, value: u16) {
        self.set_word(parameter_offset(index), value);
    }

    pub(crate) fn byte(&self, offset: u16) -> u8 {
        self.image[usize::from(offset)]
    }

    pub(crate) fn word(&self, offset: u16) -> u16 {
        let offset = offset & !1;
        u16::from_be_bytes([self.byte(offset), self.byte(offset + 1)])
    }

    pub(crate) fn set_byte(&mut self, offset: u16, value: u8) {
        self.image[usize::from(offset)] = value;
        if let Some(observe) = &mut self.observe {
            let shift = if offset & 1 == 0 { 8 } else { 0 };
            observe(SharedWrite {
                offset: offset & !1,
                data: u16::from(value) << shift,
                mask: 0xff << shift,
            });
        }
    }

    pub(crate) fn set_word(&mut self, offset: u16, value: u16) {
        let offset = offset & !1;
        let [hi, lo] = value.to_be_bytes();
        self.image[usize::from(offset)] = hi;
        self.image[usize::from(offset + 1)] = lo;
        if let Some(observe) = &mut self.observe {
            observe(SharedWrite {
                offset,
                data: value,
                mask: 0xffff,
            });
        }
    }

    /// Routine 0x157c clears RAM in ascending word beats.
    pub(crate) fn clear_words(&mut self, start: u16, end: u16) {
        for offset in (start..end).step_by(2) {
            self.set_word(offset, 0);
        }
    }
}
