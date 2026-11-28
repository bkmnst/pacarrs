//! Test-only H8/300H execution of local ND-1 sound firmware.
//!
//! Start with a shared image at CPU reset, then use [Oracle::run_ticks] and
//! [Oracle::ram_mut] to apply main-CPU changes at sound tick boundaries.
//! Cloning an oracle saves private CPU, device and timer state for replays.

mod cpu;
mod timer;

use ncv2_audio::C352;
use timer::Timer;

pub const H8_HZ: u64 = 16_384_000;
pub const SHARED_LEN: usize = 0x10000;

const CHIP_HZ: u64 = 85_333;
const SHARED: u32 = 0x200000;
const CHIP: u32 = 0xa00000;
const INTERNAL: u32 = 0xfffd10;
const TCNT0: u32 = 0xffff68;
const IRQ5: u32 = 17;
const TIMER0: u32 = 26;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    SharedWrite,
    ChipWrite,
    ChipRead,
}

/// One 16-bit bus beat. An address is even and a byte value occupies the
/// lane selected by the mask. Long operands issue two consecutive beats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transaction {
    /// H8 clock at the end of this bus beat, relative to reset release.
    pub cycle: u64,
    /// Timer 0 interrupts entered so far. Boot writes have tick 0.
    pub tick: u64,
    pub pc: u32,
    pub access: Access,
    pub address: u32,
    pub data: u16,
    pub mask: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Core { pc: u32, code: u32, line: u32 },
    TickTimeout { pc: u32, cycle: u64 },
    PcTimeout { target: u32, pc: u32, cycle: u64 },
}

/// An isolated H8 with the local program and sample ROMs supplied by the caller.
#[derive(Debug, Clone)]
pub struct Oracle<'rom> {
    cpu: cpu::Registers,
    bus: Bus<'rom>,
    irq5: bool,
    tick_return_sp: Option<u32>,
    coverage: Option<(u32, Vec<bool>)>,
}

#[derive(Debug, Clone)]
struct Bus<'rom> {
    program: &'rom [u8],
    samples: &'rom [u8],
    shared: Box<[u8; SHARED_LEN]>,
    internal: [u8; 512],
    io: [u8; 256],
    chip: C352,
    chip_sample: u64,
    chip_cycle_override: Option<u64>,
    dip: u16,
    player: u16,
    timer: Timer,
    adc_done: Option<u64>,
    cycle: u64,
    tick: u64,
    trace: Vec<Transaction>,
}

impl<'rom> Oracle<'rom> {
    /// Reset the MCU from vector zero, with the supplied main RAM image.
    pub fn new(program: &'rom [u8], samples: &'rom [u8], shared: &[u8; SHARED_LEN]) -> Self {
        assert_eq!(program.len(), 0x80000);
        let pc = u32::from_be_bytes(program[..4].try_into().unwrap()) & 0xffffff;
        let mut io = [0; 256];
        io[0xb4] = 0x84;
        io[0xbc] = 0x84;
        Self {
            cpu: cpu::Registers {
                pc,
                ccr: 0x80,
                ..Default::default()
            },
            bus: Bus {
                program,
                samples,
                shared: Box::new(*shared),
                internal: [0; 512],
                io,
                chip: C352::new(),
                chip_sample: 0,
                chip_cycle_override: None,
                dip: 0xf3ff,
                player: 0xffff,
                timer: Timer::default(),
                adc_done: None,
                // Reset vector reads consume two word beats.
                cycle: 4,
                tick: 0,
                trace: Vec::new(),
            },
            irq5: false,
            tick_return_sp: None,
            coverage: None,
        }
    }

    /// Record instruction coverage within a half-open PC range.
    pub fn track_instructions(&mut self, range: std::ops::Range<u32>) {
        self.coverage = Some((range.start, vec![false; range.len()]));
    }

    pub fn covered_instructions(&self) -> impl Iterator<Item = u32> + '_ {
        self.coverage.iter().flat_map(|(start, hits)| {
            hits.iter()
                .enumerate()
                .filter_map(move |(index, hit)| hit.then_some(start + index as u32))
        })
    }

    pub fn ram(&self) -> &[u8; SHARED_LEN] {
        &self.bus.shared
    }

    /// Apply a main-CPU mutation without recording it as an H8 write.
    pub fn ram_mut(&mut self) -> &mut [u8; SHARED_LEN] {
        &mut self.bus.shared
    }

    pub fn cycle(&self) -> u64 {
        self.bus.cycle
    }

    pub fn tick(&self) -> u64 {
        self.bus.tick
    }

    pub fn set_inputs(&mut self, dip: u16, player: u16) {
        self.bus.dip = dip;
        self.bus.player = player;
    }

    /// Latch the external vblank edge. Delivery waits for CCR and IRQ5 enable.
    pub fn pulse_irq5(&mut self) {
        self.irq5 = true;
    }

    pub fn take_trace(&mut self) -> Vec<Transaction> {
        std::mem::take(&mut self.bus.trace)
    }

    /// Run through the interrupt return of each requested timer 0 tick.
    /// Tick 1 includes firmware startup if starting from reset.
    pub fn run_ticks(&mut self, count: u64) -> Result<(), Fault> {
        for _ in 0..count {
            let deadline = self.cycle() + H8_HZ;
            let previous = self.tick();
            while self.tick() == previous || self.tick_return_sp.is_some() {
                if self.cycle() >= deadline {
                    return Err(Fault::TickTimeout {
                        pc: self.cpu.pc,
                        cycle: self.cycle(),
                    });
                }
                self.step()?;
            }
        }
        Ok(())
    }

    /// Clock every C352 beat of the next isolated tick at one timestamp.
    /// Transaction timestamps still record the H8 bus cycle.
    pub fn run_tick_with_chip_cycle(&mut self, cycle: u64) -> Result<(), Fault> {
        self.bus.chip_cycle_override = Some(cycle);
        let result = self.run_idle_tick();
        self.bus.chip_cycle_override = None;
        result
    }

    /// Run one isolated timer tick, eliding identical World firmware serial
    /// polls. A full poll verifies the fixed point again after each interrupt.
    pub fn run_idle_tick(&mut self) -> Result<(), Fault> {
        let deadline = self.cycle() + H8_HZ;
        let previous = self.tick();
        let mut poll = None;
        while self.tick() == previous || self.tick_return_sp.is_some() {
            if self.cycle() >= deadline {
                return Err(Fault::TickTimeout {
                    pc: self.cpu.pc,
                    cycle: self.cycle(),
                });
            }
            if self.cpu.pc == 0x10b0
                && self.tick() == previous
                && !self.irq5
                && self.cpu.ccr & 0x80 == 0
                && self.bus.timer.tcr == 0x83
                && self.bus.timer.tstr & 1 != 0
                && self.bus.timer.tier & 4 != 0
                && self.bus.shared[0x30] & 0x3f == 0
                && self.bus.shared[0x40] & 0x3f == 0
            {
                self.bus.timer.advance(self.bus.cycle);
                if let Some((cycle, cpu, internal, io, trace_len)) = poll.take() {
                    if cpu == self.cpu
                        && internal == self.bus.internal
                        && io == self.bus.io
                        && trace_len == self.bus.trace.len()
                        && !self.bus.timer.pending
                    {
                        let period = self.cycle() - cycle;
                        let overflow = ((self.cycle() & !7)
                            + 8 * (0x10000 - u64::from(self.bus.timer.count)))
                            - 1;
                        self.bus.cycle += (overflow - self.cycle()) / period * period;
                    }
                } else {
                    poll = Some((
                        self.cycle(),
                        self.cpu.clone(),
                        self.bus.internal,
                        self.bus.io,
                        self.bus.trace.len(),
                    ));
                }
            }
            self.step()?;
        }
        Ok(())
    }

    /// Run to the first instruction boundary at or after the given H8 cycle.
    /// Useful for placing external IRQ5 edges and main writes in a replay.
    pub fn run_until(&mut self, cycle: u64) -> Result<(), Fault> {
        while self.cycle() < cycle {
            self.step()?;
        }
        Ok(())
    }

    /// Stop before executing a known firmware instruction, for comparisons
    /// that end inside a timer tick. The deadline is absolute H8 time.
    pub fn run_to_pc(&mut self, target: u32, deadline: u64) -> Result<(), Fault> {
        while self.cpu.pc != target {
            if self.cycle() >= deadline {
                return Err(Fault::PcTimeout {
                    target,
                    pc: self.cpu.pc,
                    cycle: self.cycle(),
                });
            }
            self.step()?;
        }
        Ok(())
    }

    fn step(&mut self) -> Result<(), Fault> {
        self.bus.timer.advance(self.bus.cycle);
        let mut vector = 0;
        if self.cpu.ccr & 0x80 == 0 {
            if self.irq5 && self.bus.io[0xf5] & 0x20 != 0 {
                self.irq5 = false;
                vector = IRQ5;
            } else if self.bus.timer.pending {
                self.bus.timer.pending = false;
                self.bus.tick += 1;
                self.tick_return_sp = Some(self.cpu.er[7]);
                vector = TIMER0;
            }
        }
        let pc = self.cpu.pc;
        if vector == 0 {
            if let Some((start, hits)) = &mut self.coverage {
                if let Some(hit) = hits.get_mut(pc.wrapping_sub(*start) as usize) {
                    *hit = true;
                }
            }
        }
        let result = cpu::step(&mut self.cpu, vector, &mut self.bus);
        self.bus.cycle += u64::from(result.cycles);
        if self.tick_return_sp == Some(self.cpu.er[7]) {
            self.tick_return_sp = None;
        }
        if result.error != 0 {
            return Err(Fault::Core {
                pc,
                code: result.error,
                line: result.error_line,
            });
        }
        Ok(())
    }
}

impl Bus<'_> {
    fn record(&mut self, access: Access, address: u32, width: u32, data: u16, pc: u32, cycle: u64) {
        let shift = if width == 1 && address & 1 == 0 { 8 } else { 0 };
        let mask = if width == 2 { 0xffff } else { 0xff << shift };
        self.trace.push(Transaction {
            cycle,
            tick: self.tick,
            pc,
            access,
            address: address & !1,
            data: (data << shift) & mask,
            mask,
        });
    }

    fn advance_chip(&mut self, cycle: u64) {
        let sample = self.chip_cycle_override.unwrap_or(cycle) * CHIP_HZ / H8_HZ;
        if self.chip_sample < sample {
            self.chip
                .advance_samples(self.samples, sample - self.chip_sample);
            self.chip_sample = sample;
        }
    }

    fn read(&mut self, address: u32, width: u32, pc: u32, elapsed: u32) -> u16 {
        let cycle = self.cycle + u64::from(elapsed);
        if (CHIP..CHIP + 0x8000).contains(&address) {
            self.advance_chip(cycle);
            let word = self.chip.read((address - CHIP) / 2);
            let data = if width == 2 {
                word
            } else {
                u16::from(word.to_be_bytes()[(address & 1) as usize])
            };
            self.record(Access::ChipRead, address, width, data, pc, cycle);
            return data;
        }
        let first = self.read_byte(address, cycle);
        if width == 2 {
            u16::from_be_bytes([first, self.read_byte(address + 1, cycle)])
        } else {
            u16::from(first)
        }
    }

    fn write(&mut self, address: u32, width: u32, data: u16, pc: u32, elapsed: u32) {
        let cycle = self.cycle + u64::from(elapsed);
        match address {
            SHARED..=0x20ffff => self.record(Access::SharedWrite, address, width, data, pc, cycle),
            CHIP..=0xa07fff => {
                self.advance_chip(cycle);
                self.record(Access::ChipWrite, address, width, data, pc, cycle);
                let offset = (address - CHIP) / 2;
                if width == 2 {
                    self.chip.write(offset, data);
                } else if offset != 0x202 {
                    let mut bytes = self.chip.read(offset).to_be_bytes();
                    bytes[(address & 1) as usize] = data as u8;
                    self.chip.write(offset, u16::from_be_bytes(bytes));
                }
                return;
            }
            _ => {}
        }
        let [hi, lo] = data.to_be_bytes();
        if width == 2 {
            self.write_byte(address, hi, cycle);
            self.write_byte(address + 1, lo, cycle);
        } else {
            self.write_byte(address, lo, cycle);
        }
    }

    fn read_byte(&mut self, address: u32, cycle: u64) -> u8 {
        match address {
            0..=0x07ffff => self.program[address as usize],
            SHARED..=0x20ffff => self.shared[(address - SHARED) as usize],
            0xc00000..=0xc00001 => self.dip.to_be_bytes()[(address & 1) as usize],
            0xc00002..=0xc00003 => self.player.to_be_bytes()[(address & 1) as usize],
            INTERNAL..=0xffff0f => self.internal[(address - INTERNAL) as usize],
            0xffff60 => self.timer.tstr | 0xe0,
            0xffff64 => self.timer.tcr,
            0xffff66 => self.timer.tier | 0xf8,
            0xffff67 => {
                self.timer.advance(cycle);
                self.timer.status | 0xf8
            }
            TCNT0..=0xffff69 => {
                self.timer.advance(cycle);
                self.timer.count.to_be_bytes()[(address & 1) as usize]
            }
            0xffffce => 0xff, // Port 7 inputs are pulled high on ND-1.
            0xffffe0..=0xffffe7 => 0,
            0xffffe8 => {
                self.io[0xe8]
                    | if self.adc_done.is_some_and(|done| cycle >= done) {
                        0x80
                    } else {
                        0
                    }
            }
            0xffffb0..=0xffffbd | 0xffffc5..=0xffffda | 0xffffe9 | 0xfffff2..=0xfffff9 => {
                self.io[(address & 0xff) as usize]
            }
            _ => 0xff,
        }
    }

    fn write_byte(&mut self, address: u32, data: u8, cycle: u64) {
        match address {
            SHARED..=0x20ffff => self.shared[(address - SHARED) as usize] = data,
            INTERNAL..=0xffff0f => self.internal[(address - INTERNAL) as usize] = data,
            0xffff60 => {
                self.timer.advance(cycle);
                self.timer.tstr = data;
            }
            0xffff64 => {
                self.timer.advance(cycle);
                self.timer.tcr = data;
            }
            0xffff66 => {
                self.timer.advance(cycle);
                self.timer.tier = data;
            }
            0xffff67 => {
                self.timer.advance(cycle);
                self.timer.status &= data;
            }
            TCNT0..=0xffff69 => {
                self.timer.advance(cycle);
                let mut bytes = self.timer.count.to_be_bytes();
                bytes[(address & 1) as usize] = data;
                self.timer.count = u16::from_be_bytes(bytes);
            }
            0xffffe8 => {
                if data & 0x80 == 0 {
                    self.adc_done = None;
                }
                if data & 0x20 != 0 && self.io[0xe8] & 0x20 == 0 {
                    // On ND-1 the ADC scans four unconnected inputs at the fast rate.
                    self.adc_done = Some(cycle + 134 + 3 * 128);
                }
                self.io[0xe8] = data & 0x7f;
            }
            0xffffb0..=0xffffbd | 0xffffc5..=0xffffda | 0xffffe9 | 0xfffff2..=0xfffff9 => {
                self.io[(address & 0xff) as usize] = data;
            }
            _ => {}
        }
    }
}
