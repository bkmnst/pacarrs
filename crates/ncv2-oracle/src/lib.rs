//! Development-only test oracle for the ncv2-rs native port.
//!
//! [`Board`] runs one *original* 68000 routine from the program ROM in
//! isolation, on a model of the ND-1 main-CPU bus: program ROM, shared RAM,
//! the YGV608 port interface ([`VdpPorts`]), the EEPROM and the CUSKEY range.
//! Tests compare the outcome with the native Rust reimplementation of the
//! same routine over many generated inputs.
//!
//! **This crate must only ever be a `[dev-dependencies]` entry.** The game
//! itself never executes original machine code (see `docs/feasibility.md`).
//! The CPU core is the `m68k` crate (MIT), validated upstream against the
//! SingleStepTests 68000 suite and Musashi's test binaries.

use m68k::{AddressBus, CpuCore, CpuType, StepResult};
pub use ncv2_graphics::VdpPorts;

pub const RAM_BASE: u32 = 0x40_0000;
pub const RAM_SIZE: usize = 0x1_0000;
pub const VDP_BASE: u32 = 0x80_0000;
pub const EEPROM_BASE: u32 = 0xa0_0000;
pub const CUSKEY_BASE: u32 = 0xc3_ff00;
/// Return address pushed before a call; reaching it ends the call.  It lies
/// outside the board's address map; only the prefetch reads it.
pub const SENTINEL: u32 = 0x00f0_0000;
/// Stack pointer used for calls (the value observed in MAME captures).
pub const DEFAULT_SP: u32 = 0x0040_fff0;
/// The program keeps A6 pointing at its global block (boot code `0x204c`).
pub const GLOBALS: u32 = 0x0040_0800;

/// An access the oracle board does not map or did not expect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Read or write outside every mapped range.
    Unmapped { address: u32, write: bool },
    /// Write to program ROM.
    RomWrite { address: u32 },
    /// The CPU fetched an exception vector: the routine trapped, faulted or
    /// hit an illegal instruction.
    ExceptionVector { address: u32 },
}

/// A side effect visible outside RAM, in program order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoEvent {
    VdpWrite { port: u8, value: u8 },
    VdpRead { port: u8, value: u8 },
    CuskeyWrite { offset: u8, value: u8 },
    EepromWrite { offset: u16, value: u8 },
}

struct Bus<'a> {
    rom: &'a [u8],
    ram: &'a mut [u8],
    eeprom: &'a mut [u8],
    vdp: &'a mut VdpPorts,
    io: &'a mut Vec<IoEvent>,
    faults: &'a mut Vec<Fault>,
    armed: bool,
    pc: u32,
    watch: &'a [u32],
    watched: &'a mut Vec<WatchHit>,
    written: &'a mut [bool],
    live_in: &'a mut [bool],
    live_in_pc: &'a mut Vec<(u32, u32)>,
    acks: &'a [(u32, u16)],
    /// Vector-table addresses read by the current instruction.
    vector_reads: Vec<u32>,
}

impl Bus<'_> {
    fn read8(&mut self, address: u32) -> u8 {
        let address = address & 0xff_ffff;
        match address {
            0..=0x0f_ffff => {
                if self.armed && address < 0x400 {
                    self.vector_reads.push(address);
                }
                self.rom.get(address as usize).copied().unwrap_or(0)
            }
            RAM_BASE..=0x40_ffff => {
                let index = (address - RAM_BASE) as usize;
                if !self.written[index] && !self.live_in[index] {
                    self.live_in[index] = true;
                    self.live_in_pc.push((address, self.pc));
                }
                self.ram[index]
            }
            VDP_BASE..=0x80_000f if address & 1 == 0 => {
                let port = ((address - VDP_BASE) / 2) as u8;
                let value = self.vdp.read(port);
                self.io.push(IoEvent::VdpRead { port, value });
                value
            }
            EEPROM_BASE..=0xa0_0fff if address & 1 == 0 => {
                self.eeprom[((address - EEPROM_BASE) / 2) as usize]
            }
            // `rts` refills the 68000 prefetch queue at the return address, so
            // the sentinel words are read (never executed).
            SENTINEL..=0xf0_0003 => 0,
            // Unconnected odd bytes of the 8-bit devices read as 0.
            VDP_BASE..=0x80_000f | EEPROM_BASE..=0xa0_0fff => 0,
            // MAME's cuskey_r returns 0 for every offset.
            CUSKEY_BASE..=0xc3_ffff => 0,
            _ => {
                self.faults.push(Fault::Unmapped {
                    address,
                    write: false,
                });
                0
            }
        }
    }

    fn write8(&mut self, address: u32, value: u8) {
        let address = address & 0xff_ffff;
        match address {
            0..=0x0f_ffff => self.faults.push(Fault::RomWrite { address }),
            RAM_BASE..=0x40_ffff => {
                if self.watch.contains(&address) {
                    self.watched.push(WatchHit {
                        pc: self.pc,
                        address,
                        old: self.ram[(address - RAM_BASE) as usize],
                        new: value,
                    });
                }
                let index = (address - RAM_BASE) as usize;
                self.written[index] = true;
                self.ram[index] = value;
                // Sub-CPU acknowledgements: the word is cleared once
                // complete (its low byte written last).
                if address & 1 == 1 {
                    let word = u16::from_be_bytes([self.ram[index - 1], value]);
                    if self.acks.contains(&(address - 1, word)) {
                        self.ram[index - 1] = 0;
                        self.ram[index] = 0;
                    }
                }
            }
            VDP_BASE..=0x80_000f if address & 1 == 0 => {
                let port = ((address - VDP_BASE) / 2) as u8;
                self.io.push(IoEvent::VdpWrite { port, value });
                self.vdp.write(port, value);
            }
            // The odd bytes of the 8-bit devices are not connected.
            VDP_BASE..=0x80_000f => {}
            EEPROM_BASE..=0xa0_0fff if address & 1 == 0 => {
                let offset = ((address - EEPROM_BASE) / 2) as u16;
                self.eeprom[usize::from(offset)] = value;
                self.io.push(IoEvent::EepromWrite { offset, value });
            }
            EEPROM_BASE..=0xa0_0fff => {}
            CUSKEY_BASE..=0xc3_ffff => {
                self.io.push(IoEvent::CuskeyWrite {
                    offset: (address - CUSKEY_BASE) as u8,
                    value,
                });
            }
            _ => self.faults.push(Fault::Unmapped {
                address,
                write: true,
            }),
        }
    }
}

impl AddressBus for Bus<'_> {
    fn read_byte(&mut self, address: u32) -> u8 {
        self.read8(address)
    }
    fn read_word(&mut self, address: u32) -> u16 {
        u16::from_be_bytes([self.read8(address), self.read8(address.wrapping_add(1))])
    }
    fn read_long(&mut self, address: u32) -> u32 {
        (u32::from(self.read_word(address)) << 16)
            | u32::from(self.read_word(address.wrapping_add(2)))
    }
    fn write_byte(&mut self, address: u32, value: u8) {
        self.write8(address, value);
    }
    fn write_word(&mut self, address: u32, value: u16) {
        let [high, low] = value.to_be_bytes();
        self.write8(address, high);
        self.write8(address.wrapping_add(1), low);
    }
    fn write_long(&mut self, address: u32, value: u32) {
        self.write_word(address, (value >> 16) as u16);
        self.write_word(address.wrapping_add(2), value as u16);
    }
}

/// A write to a watched RAM byte (see [`Board::watch`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchHit {
    /// Address of the instruction that wrote.
    pub pc: u32,
    pub address: u32,
    pub old: u8,
    pub new: u8,
}

/// CPU registers at the start of a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Registers {
    pub d: [u32; 8],
    /// A0-A6; A7 is the stack pointer.
    pub a: [u32; 7],
    pub sp: u32,
    pub sr: u16,
}

impl Default for Registers {
    fn default() -> Self {
        let mut a = [0; 7];
        a[6] = GLOBALS;
        Registers {
            d: [0; 8],
            a,
            sp: DEFAULT_SP,
            sr: 0x2700,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum OracleError {
    #[error("routine did not return within {0} instructions")]
    StepLimit(u64),
    #[error("CPU stopped: {0}")]
    Stopped(String),
}

/// A call to a stubbed routine (see [`Board::stubs`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StubCall {
    pub address: u32,
    pub registers: Registers,
}

/// Result of a completed call.
#[derive(Debug, Clone)]
pub struct Outcome {
    /// Calls that reached stubbed routines, in order.
    pub stub_calls: Vec<StubCall>,
    /// Registers after the final `rts` (A7 is in `sp`).
    pub registers: Registers,
    pub instructions: u64,
    pub io: Vec<IoEvent>,
    pub faults: Vec<Fault>,
    /// For [`Board::run_until`]: the stop address that ended the run.
    pub stopped_at: Option<u32>,
}

fn snapshot(cpu: &CpuCore) -> Registers {
    let mut d = [0; 8];
    let mut a = [0; 7];
    for (i, slot) in d.iter_mut().enumerate() {
        *slot = cpu.d(i);
    }
    for (i, slot) in a.iter_mut().enumerate() {
        *slot = cpu.a(i);
    }
    Registers {
        d,
        a,
        sp: cpu.sp(),
        sr: cpu.get_sr(),
    }
}

/// The main-CPU side of an ND-1 board, holding the original program.
#[derive(Debug, Clone)]
pub struct Board<'r> {
    rom: &'r [u8],
    pub ram: Box<[u8]>,
    pub eeprom: Box<[u8]>,
    pub vdp: VdpPorts,
    pub step_limit: u64,
    /// Routines that are not executed: reaching one records a [`StubCall`]
    /// and returns immediately (`rts`).  Used to isolate the routine under
    /// test from callees that are reconstructed (and tested) separately.
    pub stubs: Vec<u32>,
    /// Record the address of every executed instruction into `visited`
    /// (coverage of original code by a test).
    pub trace_pcs: bool,
    pub visited: Vec<u32>,
    /// RAM bytes whose writes are recorded into `watched`.
    pub watch: Vec<u32>,
    pub watched: Vec<WatchHit>,
    /// RAM bytes written by the CPU since the board was made (or since the
    /// caller last cleared it), indexed by `address - RAM_BASE`.
    pub written: Box<[bool]>,
    /// RAM bytes read before the CPU wrote them (since the board was made),
    /// with the first reading instruction in `live_in_pc`.
    pub live_in: Box<[bool]>,
    pub live_in_pc: Vec<(u32, u32)>,
    /// `(address, value)`: when the CPU completes writing `value` to the
    /// RAM word at `address`, the word reads back as 0 — a sub-CPU mailbox
    /// that the sub CPU acknowledges by clearing it (e.g. the sound reset
    /// request `0x5a5a` at `0x400580`).
    pub acks: Vec<(u32, u16)>,
}

impl<'r> Board<'r> {
    /// `rom` is the 1 MiB 68000 program region.
    pub fn new(rom: &'r [u8]) -> Board<'r> {
        Board {
            rom,
            ram: vec![0; RAM_SIZE].into_boxed_slice(),
            eeprom: vec![0; 0x800].into_boxed_slice(),
            vdp: VdpPorts::default(),
            step_limit: 50_000_000,
            stubs: Vec::new(),
            trace_pcs: false,
            visited: Vec::new(),
            watch: Vec::new(),
            watched: Vec::new(),
            written: vec![false; RAM_SIZE].into_boxed_slice(),
            live_in: vec![false; RAM_SIZE].into_boxed_slice(),
            live_in_pc: Vec::new(),
            acks: Vec::new(),
        }
    }

    fn ram_index(address: u32, len: usize) -> std::ops::Range<usize> {
        let start = (address - RAM_BASE) as usize;
        assert!(start + len <= RAM_SIZE, "RAM access out of range");
        start..start + len
    }

    pub fn ram_slice(&self, address: u32, len: usize) -> &[u8] {
        &self.ram[Self::ram_index(address, len)]
    }

    pub fn write_ram(&mut self, address: u32, bytes: &[u8]) {
        self.ram[Self::ram_index(address, bytes.len())].copy_from_slice(bytes);
    }

    pub fn ram_u16(&self, address: u32) -> u16 {
        let b = self.ram_slice(address, 2);
        u16::from_be_bytes([b[0], b[1]])
    }

    /// Call the original routine at `entry` with `registers` and run it
    /// until it returns.
    pub fn call(&mut self, entry: u32, registers: Registers) -> Result<Outcome, OracleError> {
        self.run(entry, registers, Entry::Call, &[])
    }

    /// Take an interrupt: push an exception frame (return address
    /// [`SENTINEL`], status register `registers.sr`), raise the mask to
    /// `level` and run the handler at `entry` until its `rte`.
    pub fn interrupt(
        &mut self,
        entry: u32,
        level: u8,
        registers: Registers,
    ) -> Result<Outcome, OracleError> {
        self.run(entry, registers, Entry::Interrupt(level), &[])
    }

    /// Run from `entry` (no return address pushed) until the program counter
    /// reaches one of `stops`.  The final `pc` is in [`Outcome::stopped_at`].
    pub fn run_until(
        &mut self,
        entry: u32,
        registers: Registers,
        stops: &[u32],
    ) -> Result<Outcome, OracleError> {
        self.run(entry, registers, Entry::Jump, stops)
    }

    fn run(
        &mut self,
        entry: u32,
        registers: Registers,
        how: Entry,
        stops: &[u32],
    ) -> Result<Outcome, OracleError> {
        let mut io = Vec::new();
        let mut faults = Vec::new();
        let mut cpu = CpuCore::new();
        cpu.set_cpu_type(CpuType::M68000);
        let mut bus = Bus {
            rom: self.rom,
            ram: &mut self.ram,
            eeprom: &mut self.eeprom,
            vdp: &mut self.vdp,
            io: &mut io,
            faults: &mut faults,
            armed: false,
            pc: 0,
            watch: &self.watch,
            watched: &mut self.watched,
            written: &mut self.written,
            live_in: &mut self.live_in,
            live_in_pc: &mut self.live_in_pc,
            acks: &self.acks,
            vector_reads: Vec::new(),
        };
        cpu.reset(&mut bus);
        bus.armed = true;
        cpu.set_sr(registers.sr);
        for (i, &value) in registers.d.iter().enumerate() {
            cpu.set_d(i, value);
        }
        for (i, &value) in registers.a.iter().enumerate() {
            cpu.set_a(i, value);
        }
        match how {
            Entry::Call => {
                let sp = registers.sp.wrapping_sub(4);
                bus.write_long(sp, SENTINEL);
                cpu.set_sp(sp);
            }
            Entry::Interrupt(level) => {
                let sp = registers.sp.wrapping_sub(6);
                bus.write_word(sp, registers.sr);
                bus.write_long(sp.wrapping_add(2), SENTINEL);
                cpu.set_sp(sp);
                cpu.set_sr((registers.sr & !0x0700) | 0x2000 | (u16::from(level & 7) << 8));
            }
            Entry::Jump => cpu.set_sp(registers.sp),
        }
        cpu.jump(entry);

        let mut instructions = 0u64;
        let mut stub_calls = Vec::new();
        let mut stopped_at = None;
        while cpu.pc != SENTINEL {
            if stops.contains(&cpu.pc) {
                stopped_at = Some(cpu.pc);
                break;
            }
            if self.stubs.contains(&cpu.pc) {
                stub_calls.push(StubCall {
                    address: cpu.pc,
                    registers: snapshot(&cpu),
                });
                let sp = cpu.sp();
                let ret = bus.read_long(sp);
                cpu.set_sp(sp.wrapping_add(4));
                cpu.jump(ret);
                cpu.full_prefetch(&mut bus);
                continue;
            }
            if instructions >= self.step_limit {
                return Err(OracleError::StepLimit(self.step_limit));
            }
            if self.trace_pcs {
                self.visited.push(cpu.pc);
            }
            bus.pc = cpu.pc;
            bus.vector_reads.clear();
            match cpu.step(&mut bus) {
                StepResult::Ok { .. } => {}
                other => {
                    return Err(OracleError::Stopped(format!(
                        "{other:?} at {:#08x}",
                        cpu.pc
                    )));
                }
            }
            instructions += 1;
            // Exception processing fetches a vector and continues there; a
            // plain data read of the vector table (e.g. through a null
            // pointer) does not change the flow.
            let rom = self.rom;
            let rom_long = |a: u32| {
                let a = (a & !3) as usize;
                rom.get(a..a + 4)
                    .map_or(0, |b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
            };
            if let Some(&address) = bus
                .vector_reads
                .iter()
                .find(|&&a| a >= 8 && rom_long(a) == cpu.pc)
            {
                bus.faults.push(Fault::ExceptionVector { address });
                break;
            }
        }
        Ok(Outcome {
            stub_calls,
            registers: snapshot(&cpu),
            instructions,
            io,
            faults,
            stopped_at,
        })
    }
}

#[derive(Debug, Clone, Copy)]
enum Entry {
    Call,
    Interrupt(u8),
    Jump,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Assemble a tiny program at 0x1000 in a synthetic ROM.
    fn rom_with(code: &[u16]) -> Vec<u8> {
        let mut rom = vec![0u8; 0x10_0000];
        rom[0..4].copy_from_slice(&0x0041_0000u32.to_be_bytes());
        rom[4..8].copy_from_slice(&0x0000_1000u32.to_be_bytes());
        for (i, word) in code.iter().enumerate() {
            rom[0x1000 + i * 2..][..2].copy_from_slice(&word.to_be_bytes());
        }
        rom
    }

    #[test]
    fn runs_until_return_and_reports_io() {
        // move.b #$c0,$80000a ; move.b d0,$800008 ; move.l d1,$400100 ; rts
        let rom = rom_with(&[
            0x13fc, 0x00c0, 0x0080, 0x000a, 0x13c0, 0x0080, 0x0008, 0x23c1, 0x0040, 0x0100, 0x4e75,
        ]);
        let mut board = Board::new(&rom);
        let mut regs = Registers::default();
        regs.d[0] = 5;
        regs.d[1] = 0xdead_beef;
        let outcome = board.call(0x1000, regs).unwrap();
        assert_eq!(outcome.instructions, 4);
        assert!(outcome.faults.is_empty(), "{:?}", outcome.faults);
        assert_eq!(
            outcome.io,
            vec![
                IoEvent::VdpWrite {
                    port: 5,
                    value: 0xc0
                },
                IoEvent::VdpWrite { port: 4, value: 5 }
            ]
        );
        assert_eq!(board.ram_slice(0x40_0100, 4), &[0xde, 0xad, 0xbe, 0xef]);
        assert_eq!(outcome.registers.sp, DEFAULT_SP);
    }

    #[test]
    fn reports_faults() {
        // move.b d0,$123456 ; move.b d0,$100 ; rts
        let rom = rom_with(&[0x13c0, 0x0012, 0x3456, 0x13c0, 0x0000, 0x0100, 0x4e75]);
        let mut board = Board::new(&rom);
        let outcome = board.call(0x1000, Registers::default()).unwrap();
        assert_eq!(
            outcome.faults,
            vec![
                Fault::Unmapped {
                    address: 0x12_3456,
                    write: true
                },
                Fault::RomWrite { address: 0x100 }
            ]
        );
    }

    #[test]
    fn exceptions_are_detected() {
        // illegal instruction ($4afc): the CPU fetches vector 4 at $10.
        let rom = rom_with(&[0x4afc]);
        let mut board = Board::new(&rom);
        let result = board.call(0x1000, Registers::default());
        match result {
            Ok(outcome) => {
                assert!(
                    outcome
                        .faults
                        .iter()
                        .any(|f| matches!(f, Fault::ExceptionVector { .. }))
                )
            }
            Err(OracleError::Stopped(_)) => {}
            Err(e) => panic!("unexpected {e}"),
        }
    }

    #[test]
    fn stubs_are_recorded_and_skipped() {
        // moveq #7,d0 ; jsr $2000 ; moveq #1,d1 ; rts   (and $2000: illegal)
        let mut rom = rom_with(&[0x7007, 0x4eb9, 0x0000, 0x2000, 0x7201, 0x4e75]);
        rom[0x2000..0x2002].copy_from_slice(&0x4afcu16.to_be_bytes());
        let mut board = Board::new(&rom);
        board.stubs.push(0x2000);
        let outcome = board.call(0x1000, Registers::default()).unwrap();
        assert!(outcome.faults.is_empty(), "{:?}", outcome.faults);
        assert_eq!(outcome.stub_calls.len(), 1);
        assert_eq!(outcome.stub_calls[0].registers.d[0], 7);
        assert_eq!(outcome.registers.d[1], 1);
        assert_eq!(outcome.registers.sp, DEFAULT_SP);
    }

    #[test]
    fn runaway_code_hits_step_limit() {
        let rom = rom_with(&[0x60fe]); // bra.s *
        let mut board = Board::new(&rom);
        board.step_limit = 1000;
        assert!(matches!(
            board.call(0x1000, Registers::default()),
            Err(OracleError::StepLimit(1000))
        ));
    }
}
