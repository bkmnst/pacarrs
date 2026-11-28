//! Development-only harness for differential testing of native game code
//! against the original 68000 program run by `ncv2-oracle`.
//!
//! **Never a normal dependency of a shipped crate** (CI checks this).
//!
//! - [`Session`]: the original program, frame by frame, from a MAME
//!   capture, with scripted inputs and the sub-CPU behaviour the main CPU
//!   depends on ([`SUB_ACKS`], the handshake, the input words).
//! - [`Hybrid`]: native game code with the oracle running every task
//!   handler it does not implement yet, on the same machine state.
//! - [`differences`]: compare a native [`Machine`] with an oracle board.

use std::collections::BTreeMap;
use std::path::Path;

use ncv2_core::Ram;
use ncv2_core::system::frame::{self, SubCpu};
use ncv2_core::system::{Machine, PartialTasks, Residue, Tasks};
use ncv2_graphics::VdpPorts;
use ncv2_graphics::capture::Capture;
use ncv2_oracle::{Board, Fault, IoEvent, Registers};
use ncv2_rom::RomSet;

/// Deterministic xorshift generator.
#[derive(Debug, Clone)]
pub struct Rng(pub u64);

impl Rng {
    pub fn bits(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn byte(&mut self) -> u8 {
        self.bits() as u8
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.bits() % n
    }
    pub fn chance(&mut self, percent: u64) -> bool {
        self.below(100) < percent
    }
    pub fn fill(&mut self, bytes: &mut [u8]) {
        bytes.iter_mut().for_each(|b| *b = self.byte());
    }
}

/// The ROM set named by `NCV2_ROM_PATH`, or `None` (tests then skip).
pub fn roms() -> Option<RomSet> {
    match ncv2_rom::rom_path_from_env() {
        Some(path) => Some(RomSet::load(&path).expect("ROM set").0),
        None => {
            eprintln!("NCV2_ROM_PATH not set; skipping");
            None
        }
    }
}

/// Sub-CPU mailboxes the main CPU busy-waits on; the sub CPU clears them.
/// `0x400580 = 0x5a5a`: sound reset request (`0x14664`).
pub const SUB_ACKS: [(u32, u16); 1] = [(0x40_0580, 0x5a5a)];

/// The main loop's stack and the oracle's call frames.
pub const STACK: std::ops::Range<usize> = 0xfe00..0x1_0000;

/// YGV608 port state from a capture (registers other than the mode are not
/// captured).
pub fn vdp_of(capture: &Capture) -> VdpPorts {
    let v = &capture.video;
    let mut vdp = VdpPorts::with_mode(v.mode as u8, v.page_size_32x64);
    vdp.name_table = v.pattern_names;
    vdp.sprites = v.sprite_attributes;
    vdp.scroll = v.scroll;
    vdp.palette = v.palette;
    vdp
}

/// A board in the state of the capture in `dir`, with MAME's EEPROM image
/// of that run (`../.mame/nvram/ncv2/at28c16`) when present.
pub fn board_from_capture<'r>(roms: &'r RomSet, dir: &Path) -> Board<'r> {
    let capture = Capture::load(dir).expect("capture");
    let mut board = Board::new(&roms.maincpu);
    board
        .ram
        .copy_from_slice(capture.shared_ram.as_ref().expect("shared RAM"));
    board.vdp = vdp_of(&capture);
    if let Ok(image) = std::fs::read(dir.join("../.mame/nvram/ncv2/at28c16")) {
        // MAME saves the 2 KiB array followed by the 32-byte ID area.
        board.eeprom.copy_from_slice(&image[..0x800]);
    }
    board.acks = SUB_ACKS.to_vec();
    board
}

/// Held buttons of both players (bit 0 right, 1 left, 2 down, 3 up,
/// 4..6 buttons 1..3, 7 start).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Inputs {
    pub p1: u8,
    pub p2: u8,
}

/// The input words as the sub CPU writes them (`0x400004..0x400008`): per
/// player, held buttons then newly pressed ones.
pub fn input_bytes(ram: &[u8], inputs: Inputs) -> [u8; 4] {
    let (old1, old2) = (ram[4], ram[6]);
    [inputs.p1, inputs.p1 & !old1, inputs.p2, inputs.p2 & !old2]
}

fn regs() -> Registers {
    Registers {
        sr: 0x2000,
        ..Registers::default()
    }
}

fn check(what: &str, outcome: &ncv2_oracle::Outcome) -> Result<(), String> {
    if outcome.faults.is_empty() {
        Ok(())
    } else {
        Err(format!("{what}: faults {:?}", outcome.faults))
    }
}

/// One original frame on the oracle: VBlank IRQ1, the main-loop pass, and
/// the sub CPU's answer with `inputs`.  `registers` are the main loop's
/// registers, carried from frame to frame as on the real CPU (the
/// interrupt handler preserves them).
pub fn oracle_frame(
    board: &mut Board,
    registers: &mut Registers,
    inputs: Inputs,
) -> Result<(), String> {
    registers.sr = 0x2000;
    registers.sp = ncv2_oracle::DEFAULT_SP;
    let irq = board
        .interrupt(0x2408, 1, *registers)
        .map_err(|e| format!("IRQ1: {e}"))?;
    check("IRQ1", &irq)?;
    let body = board
        .run_until(0x2502, *registers, &[0x251e, 0x24fc])
        .map_err(|e| format!("main loop: {e}"))?;
    check("main loop", &body)?;
    *registers = body.registers;
    if body.stopped_at == Some(0x251e) {
        let bytes = input_bytes(&board.ram, inputs);
        board.write_ram(frame::HANDSHAKE, &[0, 0]);
        board.write_ram(frame::SUB_INPUTS, &bytes);
        let tail = board
            .run_until(0x251e, *registers, &[0x24fc])
            .map_err(|e| format!("frame tail: {e}"))?;
        check("frame tail", &tail)?;
        *registers = tail.registers;
    }
    Ok(())
}

/// Inputs for frame `frame` of a session.
pub type Script = Box<dyn FnMut(u32) -> Inputs>;

/// Press Start at frame 300 and every 1200 frames after; hold a random
/// joystick direction, changed every 20 frames.
pub fn wandering_script(seed: u64) -> Script {
    let mut rng = Rng(seed);
    let mut held = 0;
    Box::new(move |frame| {
        if frame % 20 == 0 {
            held = 1 << rng.below(4);
        }
        let start = if frame % 1200 == 300 { 0x80 } else { 0 };
        Inputs {
            p1: held | start,
            p2: 0,
        }
    })
}

/// The original program played frame by frame on the oracle.
pub struct Session<'r> {
    pub board: Board<'r>,
    pub frame: u32,
    /// Main-loop registers (see [`oracle_frame`]).
    pub registers: Registers,
    script: Script,
    /// Inputs of the next frame, once asked for (the script is stateful).
    pending: Option<Inputs>,
}

impl std::fmt::Debug for Session<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session")
            .field("frame", &self.frame)
            .finish_non_exhaustive()
    }
}

impl<'r> Session<'r> {
    pub fn new(board: Board<'r>, script: Script) -> Session<'r> {
        Session {
            board,
            frame: 0,
            registers: regs(),
            script,
            pending: None,
        }
    }

    /// The inputs the next [`Session::step`] will use.
    pub fn peek_inputs(&mut self) -> Inputs {
        let frame = self.frame;
        *self.pending.get_or_insert_with(|| (self.script)(frame))
    }

    /// Run one frame; returns the inputs used.
    pub fn step(&mut self) -> Result<Inputs, String> {
        let inputs = self.peek_inputs();
        self.pending = None;
        oracle_frame(&mut self.board, &mut self.registers, inputs)
            .map_err(|e| format!("frame {}: {e}", self.frame))?;
        self.frame += 1;
        Ok(inputs)
    }
}

/// A native machine in the oracle board's state.
pub fn machine_from_board(board: &Board) -> Machine {
    let mut machine = Machine {
        ram: Ram::from_image(&board.ram),
        vdp: board.vdp.clone(),
        ..Machine::default()
    };
    machine.eeprom.copy_from_slice(&board.eeprom);
    machine
}

/// Differences between a native machine and an oracle board (RAM below the
/// stack, VDP memories and registers, EEPROM), at most `limit` RAM lines.
pub fn differences(machine: &Machine, board: &Board, limit: usize) -> Vec<String> {
    let ours = machine.ram.image();
    let mut out: Vec<String> = (0..STACK.start)
        .filter(|&i| ours[i] != board.ram[i])
        .take(limit)
        .map(|i| {
            format!(
                "{:06x}: native {:02x} original {:02x}",
                0x40_0000 + i,
                ours[i],
                board.ram[i]
            )
        })
        .collect();
    let (a, b) = (&machine.vdp, &board.vdp);
    let mut memory = |name: &str, x: &[u8], y: &[u8]| {
        if let Some(i) = (0..x.len()).find(|&i| x[i] != y[i]) {
            out.push(format!(
                "{name}[{i:#x}]: native {:02x} original {:02x}",
                x[i], y[i]
            ));
        }
    };
    memory("name table", &a.name_table, &b.name_table);
    memory("sprites", &a.sprites, &b.sprites);
    memory("scroll", a.scroll.as_flattened(), b.scroll.as_flattened());
    memory(
        "palette",
        a.palette.as_flattened(),
        b.palette.as_flattened(),
    );
    memory("VDP registers", &a.regs, &b.regs);
    memory("EEPROM", &machine.eeprom[..], &board.eeprom);
    out
}

/// Task handlers and hooks run on the oracle, on a native machine's state.
///
/// The original scheduler saves only D0/A0 around a handler, so every other
/// register a handler leaves behind reaches the next handler (and the next
/// frame's first one).  `registers` carries that state from call to call.
pub struct OracleTasks<'r> {
    board: Board<'r>,
    /// Registers as the last task handler left them.
    pub registers: Registers,
    /// Original entry -> invocations.
    pub calls: BTreeMap<u32, u64>,
    /// Handlers whose outcome depended on an inherited register (detected
    /// by re-running with scrambled registers), with the first frame seen.
    pub leak_readers: BTreeMap<u32, u64>,
    /// Check every call for dependence on inherited registers.
    pub detect_leaks: bool,
    calls_total: u64,
}

impl std::fmt::Debug for OracleTasks<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OracleTasks")
            .field("calls", &self.calls)
            .field("leak_readers", &self.leak_readers)
            .finish_non_exhaustive()
    }
}

/// Result of one handler on the oracle.
#[derive(Debug, Clone)]
pub struct OracleCall {
    pub ram: Box<[u8]>,
    pub vdp: VdpPorts,
    pub eeprom: Box<[u8]>,
    pub gfx_bank: Option<u8>,
    pub registers: Registers,
}

impl<'r> OracleTasks<'r> {
    pub fn new(roms: &'r RomSet) -> Self {
        let mut board = Board::new(&roms.maincpu);
        board.acks = SUB_ACKS.to_vec();
        OracleTasks {
            board,
            registers: regs(),
            calls: BTreeMap::new(),
            leak_readers: BTreeMap::new(),
            detect_leaks: false,
            calls_total: 0,
        }
    }

    /// Run `entry` on a copy of `machine`'s state.
    pub fn simulate(&mut self, machine: &Machine, entry: u32, registers: Registers) -> OracleCall {
        let board = &mut self.board;
        board.ram.copy_from_slice(machine.ram.image());
        board.vdp = machine.vdp.clone();
        board.eeprom.copy_from_slice(&machine.eeprom[..]);
        let outcome = board
            .call(entry, registers)
            .unwrap_or_else(|e| panic!("{entry:#x}: {e}"));
        let faults: Vec<&Fault> = outcome.faults.iter().collect();
        assert!(faults.is_empty(), "{entry:#x}: faults {faults:?}");
        let gfx_bank = outcome.io.iter().rev().find_map(|event| match event {
            IoEvent::CuskeyWrite {
                offset: 0x0d,
                value,
            } => Some(value & 3),
            _ => None,
        });
        OracleCall {
            ram: board.ram.clone(),
            vdp: board.vdp.clone(),
            eeprom: board.eeprom.clone(),
            gfx_bank,
            registers: outcome.registers,
        }
    }

    fn apply(machine: &mut Machine, result: &OracleCall) {
        machine.ram.image_mut().copy_from_slice(&result.ram);
        machine.vdp = result.vdp.clone();
        machine.eeprom.copy_from_slice(&result.eeprom);
        if let Some(bank) = result.gfx_bank {
            machine.gfx_bank = bank;
        }
    }

    /// Registers for a task handler, as the scheduler (`0x265e`) sets them
    /// on top of the inherited ones.
    pub fn handler_registers(&self, machine: &Machine, handler: u32, task: u32) -> Registers {
        let count = u32::from(machine.ram.w(ncv2_core::system::tasks::vars::OBJECT_COUNT));
        let mut registers = self.registers;
        registers.d[0] = task;
        registers.a[0] = ncv2_core::system::tasks::vars::OBJECT_LIST + 4 * count;
        registers.a[1] = handler;
        registers.a[5] = task;
        registers.a[6] = ncv2_oracle::GLOBALS;
        registers.sp = ncv2_oracle::DEFAULT_SP;
        registers.sr = 0x2000;
        registers
    }

    /// Run a handler for real: apply its result and keep its registers.
    pub fn run_handler(&mut self, machine: &mut Machine, handler: u32, task: u32) -> OracleCall {
        let registers = self.handler_registers(machine, handler, task);
        let result = self.simulate(machine, handler, registers);
        if self.detect_leaks && !self.leak_readers.contains_key(&handler) {
            // Two complementary scrambles flip every bit of D1-D7/A2-A4.
            for mask in [0x5a5a_5a5a_u32, 0xa5a5_a5a5] {
                let mut scrambled = registers;
                for d in scrambled.d.iter_mut().skip(1) {
                    *d ^= mask;
                }
                for i in [2, 3, 4] {
                    // Keep addresses even and inside RAM-like ranges.
                    scrambled.a[i] ^= mask & 0x0000_fffe;
                }
                let other = self.simulate(machine, handler, scrambled);
                // Saved registers on the stack do not count.
                let below = ..STACK.start;
                if other.ram[below] != result.ram[below]
                    || other.vdp.name_table != result.vdp.name_table
                    || other.vdp.sprites != result.vdp.sprites
                    || other.vdp.palette != result.vdp.palette
                {
                    self.leak_readers.insert(handler, self.calls_total);
                    break;
                }
            }
        }
        Self::apply(machine, &result);
        self.registers = result.registers;
        self.calls_total += 1;
        *self.calls.entry(handler).or_default() += 1;
        result
    }
}

impl Tasks for OracleTasks<'_> {
    fn run(&mut self, machine: &mut Machine, handler: u32, task: u32) {
        self.run_handler(machine, handler, task);
    }

    fn hook(&mut self, machine: &mut Machine, hook: u32) {
        // Hooks run inside the VBlank interrupt, which restores D0-A4.
        let mut registers = self.registers;
        registers.a[0] = hook;
        registers.sp = ncv2_oracle::DEFAULT_SP;
        registers.sr = 0x2100;
        let result = self.simulate(machine, hook, registers);
        Self::apply(machine, &result);
        *self.calls.entry(hook).or_default() += 1;
    }
}

/// Native game code, with the oracle standing in for what it does not
/// implement yet.  Every native handler call is also run on the oracle from
/// the same state and must produce the same machine state; the oracle's
/// final registers carry on to the next handler.
pub struct Hybrid<'r, G> {
    pub native: G,
    pub oracle: OracleTasks<'r>,
    /// Handler address -> native invocations.
    pub native_calls: BTreeMap<u32, u64>,
    /// The last handler run (native or not), for diagnostics.
    pub previous: Option<(u32, bool)>,
}

impl<G> std::fmt::Debug for Hybrid<'_, G> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hybrid")
            .field("native_calls", &self.native_calls)
            .field("oracle", &self.oracle)
            .finish_non_exhaustive()
    }
}

impl<'r, G: PartialTasks> Hybrid<'r, G> {
    pub fn new(native: G, roms: &'r RomSet) -> Self {
        Hybrid {
            native,
            oracle: OracleTasks::new(roms),
            native_calls: BTreeMap::new(),
            previous: None,
        }
    }

    /// Share of handler invocations run natively so far.
    pub fn native_share(&self) -> f64 {
        let native: u64 = self.native_calls.values().sum();
        let oracle: u64 = self.oracle.calls.values().sum();
        native as f64 / (native + oracle).max(1) as f64
    }
}

impl<G: PartialTasks> Tasks for Hybrid<'_, G> {
    fn run(&mut self, machine: &mut Machine, handler: u32, task: u32) {
        let before = machine.clone();
        let inherited = self.native.inherited(handler);
        if inherited != Residue::default() {
            let original = residue_of(&self.oracle.registers);
            let wrong = machine.residue.differing(&original, &inherited);
            let previous = match self.previous {
                Some((h, true)) => format!("native {h:#x}"),
                Some((h, false)) => format!("oracle {h:#x}"),
                None => "none".into(),
            };
            assert!(
                wrong.is_empty(),
                "native handler {handler:#x} (task {task:#x}) reads inherited registers \
                 the native code does not model (previous handler: {previous}; \
                 differing bits: {wrong:x?}). The previous handler must leave them in \
                 `Machine::residue`."
            );
        }
        if self.native.try_run(machine, handler, task) {
            self.previous = Some((handler, true));
            *self.native_calls.entry(handler).or_default() += 1;
            let registers = self.oracle.handler_registers(&before, handler, task);
            let expected = self.oracle.simulate(&before, handler, registers);
            let mut reference = before;
            OracleTasks::apply(&mut reference, &expected);
            let diffs = machine_differences(machine, &reference, 16);
            assert!(
                diffs.is_empty(),
                "native handler {handler:#x} (task {task:#x}) differs from the original: {diffs:#?}"
            );
            let wrong = machine.residue.differing(
                &residue_of(&expected.registers),
                &self.native.read_anywhere(),
            );
            assert!(
                wrong.is_empty(),
                "native handler {handler:#x} (task {task:#x}) outgoing residue differs: differing bits: {wrong:x?}"
            );
            self.oracle.registers = expected.registers;
        } else {
            self.previous = Some((handler, false));
            self.oracle.run(machine, handler, task);
            // Stand-in for the residue a native port of this handler will
            // have to model.
            machine.residue = residue_of(&self.oracle.registers);
        }
    }

    fn hook(&mut self, machine: &mut Machine, hook: u32) {
        let before = machine.clone();
        if self.native.try_hook(machine, hook) {
            *self.native_calls.entry(hook).or_default() += 1;
            let mut reference = before;
            self.oracle.hook(&mut reference, hook);
            let diffs = machine_differences(machine, &reference, 16);
            assert!(
                diffs.is_empty(),
                "native hook {hook:#x} differs from the original: {diffs:#?}"
            );
        } else {
            self.oracle.hook(machine, hook);
        }
    }
}

/// The registers of an oracle run as a [`Residue`].
pub fn residue_of(registers: &Registers) -> Residue {
    Residue {
        d: registers.d,
        a: registers.a,
    }
}

/// Differences between two native machines (RAM below the stack, VDP,
/// EEPROM, gfx bank).
pub fn machine_differences(a: &Machine, b: &Machine, limit: usize) -> Vec<String> {
    let mut board_like = Board::new(&[]);
    board_like.ram.copy_from_slice(b.ram.image());
    board_like.vdp = b.vdp.clone();
    board_like.eeprom.copy_from_slice(&b.eeprom[..]);
    let mut out = differences(a, &board_like, limit);
    if a.gfx_bank != b.gfx_bank {
        out.push(format!("gfx bank: {} vs {}", a.gfx_bank, b.gfx_bank));
    }
    out
}

/// The sub CPU's answer for native frames: acknowledge and deliver
/// `inputs`.
#[derive(Debug, Clone, Copy, Default)]
pub struct ScriptedSub {
    pub inputs: Inputs,
}

impl SubCpu for ScriptedSub {
    fn exchange(&mut self, machine: &mut Machine) {
        let bytes = input_bytes(machine.ram.image(), self.inputs);
        machine.ram.set_w(frame::HANDSHAKE, 0);
        for (i, byte) in bytes.into_iter().enumerate() {
            machine.ram.set_b(frame::SUB_INPUTS + i as u32, byte);
        }
    }
}

/// Run the original routine at `entry` (with A5 = `task`, A6 at the
/// globals) and `native` on copies of `machine`; return the differences.
pub fn compare_routine(
    roms: &RomSet,
    machine: &Machine,
    entry: u32,
    task: u32,
    native: impl FnOnce(&mut Machine),
) -> Vec<String> {
    let mut oracle = OracleTasks::new(roms);
    let mut registers = regs();
    registers.a[5] = task;
    registers.d[0] = task;
    let expected = oracle.simulate(machine, entry, registers);
    let mut reference = machine.clone();
    OracleTasks::apply(&mut reference, &expected);
    let mut ours = machine.clone();
    native(&mut ours);
    machine_differences(&ours, &reference, 16)
}

/// A machine with random RAM and a VDP in `mode`, for routine tests.
pub fn random_machine(rng: &mut Rng, mode: u8) -> Machine {
    let mut image = vec![0u8; ncv2_core::ram::SIZE];
    rng.fill(&mut image);
    let mut machine = Machine {
        ram: Ram::from_image(&image),
        vdp: VdpPorts::with_mode(mode, false),
        ..Machine::default()
    };
    rng.fill(&mut machine.vdp.name_table);
    machine
}
