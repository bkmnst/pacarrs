//! Bus operations carry byte offsets and lane masks. The C352 API uses
//! word offsets internally.

use crate::C352;
use crate::driver::H8_CLOCK_HZ;

pub(crate) const APERTURE: u16 = 0x8000;
pub(crate) const CONTROL: u16 = 0x0400;
pub(crate) const KEY_STROBE: u16 = 0x0404;
pub(crate) const VOICE_FLAGS: u16 = 0x06;
pub(crate) const VOICE_STRIDE: u16 = 0x10;

/// Position on the native sound timeline, in H8 clocks since release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BusTime {
    pub cycle: u64,
    /// Zero denotes cold initialization.
    pub tick: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Read,
    Write,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChipTransaction {
    pub time: BusTime,
    pub direction: Direction,
    pub offset: u16,
    pub data: u16,
    pub mask: u16,
}

pub trait ChipBus {
    fn advance_to(&mut self, cycle: u64);
    fn read(&mut self, time: BusTime, offset: u16, mask: u16) -> u16;
    fn write(&mut self, time: BusTime, offset: u16, data: u16, mask: u16);
}

/// C352 and its sample clock, owned by the driver in normal use.
#[derive(Debug, Clone)]
pub struct C352Bus<'rom> {
    chip: C352,
    samples: crate::RomData<'rom>,
    output: Option<std::collections::VecDeque<[i16; 2]>>,
    sample: u64,
    realtime_origin: Option<(u64, u64)>,
}

impl<'rom> C352Bus<'rom> {
    pub fn new(samples: &'rom [u8]) -> Self {
        Self {
            chip: C352::new(),
            samples: crate::RomData::Borrowed(samples),
            output: None,
            sample: 0,
            realtime_origin: None,
        }
    }

    pub fn into_owned(self) -> C352Bus<'static> {
        C352Bus {
            chip: self.chip,
            samples: self.samples.into_owned(),
            sample: self.sample,
            realtime_origin: self.realtime_origin,
            output: self.output,
        }
    }

    /// Enable bounded front-DAC capture. Bus-only differential replays can
    /// retain the faster active-voice-only advance when PCM is not needed.
    pub fn enable_output(&mut self) {
        self.output
            .get_or_insert_with(std::collections::VecDeque::new);
    }

    /// Drain stereo front DAC frames. Overflow drops oldest audio only.
    pub fn drain_output(&mut self) -> impl Iterator<Item = [i16; 2]> + '_ {
        self.output.iter_mut().flat_map(|output| output.drain(..))
    }

    /// Start a device-driven timeline without changing the synchronous bus
    /// rate used by the board and oracle. ND-1 emits one sample per 192 H8 clocks.
    pub(crate) fn enable_realtime_output(&mut self, cycle: u64) {
        self.realtime_origin = Some((cycle, self.sample));
        self.output = Some(std::collections::VecDeque::with_capacity(8));
    }

    pub(crate) fn pop_output(&mut self) -> Option<[i16; 2]> {
        self.output.as_mut().and_then(|output| output.pop_front())
    }

    pub fn set_pitch(&mut self, pitch: crate::AudioPitch) {
        self.chip.set_pitch(pitch);
    }

    pub fn chip(&self) -> &C352 {
        &self.chip
    }
}

impl ChipBus for C352Bus<'_> {
    fn advance_to(&mut self, cycle: u64) {
        // MAME uses the integer quotient of the C352 clock and divider.
        let sample = if let Some((origin, sample)) = self.realtime_origin {
            sample + (cycle - origin) / 192
        } else {
            (u128::from(cycle) * 85_333 / u128::from(H8_CLOCK_HZ)) as u64
        };
        if self.sample < sample {
            if let Some(output) = &mut self.output {
                for _ in self.sample..sample {
                    let [left, right] = self.chip.tick_front(&self.samples);
                    if output.len() == 16_384 {
                        output.pop_front();
                    }
                    output.push_back([left, right]);
                }
            } else {
                self.chip
                    .advance_samples(&self.samples, sample - self.sample);
            }
            self.sample = sample;
        }
    }

    fn read(&mut self, time: BusTime, offset: u16, mask: u16) -> u16 {
        self.advance_to(time.cycle);
        self.chip.read(u32::from(offset / 2)) & mask
    }

    fn write(&mut self, time: BusTime, offset: u16, data: u16, mask: u16) {
        self.advance_to(time.cycle);
        let register = u32::from(offset / 2);
        if mask == 0xffff {
            self.chip.write(register, data);
        } else if offset & !1 != KEY_STROBE {
            let old = self.chip.read(register);
            self.chip.write(register, (old & !mask) | (data & mask));
        }
    }
}

/// Ordered register trace with the underlying chip behavior intact.
#[derive(Debug, Clone)]
pub struct RecordingBus<B> {
    bus: B,
    trace: Vec<ChipTransaction>,
}

impl<B> RecordingBus<B> {
    pub fn new(bus: B) -> Self {
        Self {
            bus,
            trace: Vec::new(),
        }
    }

    pub fn take_trace(&mut self) -> Vec<ChipTransaction> {
        std::mem::take(&mut self.trace)
    }
}

impl<B: ChipBus> ChipBus for RecordingBus<B> {
    fn advance_to(&mut self, cycle: u64) {
        self.bus.advance_to(cycle);
    }

    fn read(&mut self, time: BusTime, offset: u16, mask: u16) -> u16 {
        let data = self.bus.read(time, offset, mask) & mask;
        self.trace.push(ChipTransaction {
            time,
            direction: Direction::Read,
            offset: offset & !1,
            data,
            mask,
        });
        data
    }

    fn write(&mut self, time: BusTime, offset: u16, data: u16, mask: u16) {
        self.trace.push(ChipTransaction {
            time,
            direction: Direction::Write,
            offset: offset & !1,
            data: data & mask,
            mask,
        });
        self.bus.write(time, offset, data, mask);
    }
}

/// Accesses issued during one native dispatch.
pub(crate) struct TimedChip<'a> {
    pub(crate) bus: &'a mut dyn ChipBus,
    pub(crate) time: BusTime,
}

impl TimedChip<'_> {
    pub(crate) fn read_word(&mut self, offset: u16) -> u16 {
        self.bus.read(self.time, offset, 0xffff)
    }

    pub(crate) fn read_byte(&mut self, offset: u16) -> u8 {
        let shift = byte_shift(offset);
        (self.bus.read(self.time, offset, 0xff << shift) >> shift) as u8
    }

    pub(crate) fn write_byte(&mut self, offset: u16, value: u8) {
        let shift = byte_shift(offset);
        self.bus
            .write(self.time, offset, u16::from(value) << shift, 0xff << shift);
    }

    pub(crate) fn write_word(&mut self, offset: u16, value: u16) {
        self.bus.write(self.time, offset, value, 0xffff);
    }
}

fn byte_shift(offset: u16) -> u16 {
    8 * (1 - (offset & 1))
}
