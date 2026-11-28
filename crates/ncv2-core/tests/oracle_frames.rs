//! Whole-frame differential tests.
//!
//! - `oracle_frame_matches_mame`: one original frame (VBlank IRQ1 + main
//!   loop pass) run by the oracle from MAME capture N reproduces every byte
//!   the 68000 writes in capture N+1.  Bytes it does not write but MAME
//!   changed belong to the sub CPU (H8), which shares the RAM.
//! - `native_frame_matches_oracle`: the native system layer
//!   (`ncv2_core::system`), with task handlers not yet reconstructed run by
//!   the oracle, produces the same RAM, VDP and EEPROM as the pure oracle.
//!
//! Requires `NCV2_ROM_PATH` and `NCV2_ARG_SEQ` (a directory of consecutive
//! Arrangement captures `frame-NNNNN`, with MAME's EEPROM image under
//! `.mame/nvram/ncv2/at28c16`); skipped otherwise.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ncv2_core::Ram;
use ncv2_core::system::frame::{self, SubCpu};
use ncv2_core::system::{Machine, Tasks};
use ncv2_graphics::VdpPorts;
use ncv2_graphics::capture::Capture;
use ncv2_oracle::{Board, IoEvent, Registers};
use ncv2_rom::RomSet;

/// The main loop's stack (and the oracle's call frames) live here.
const STACK: std::ops::Range<usize> = 0xfe00..0x1_0000;

fn setup() -> Option<(RomSet, PathBuf)> {
    let rom = ncv2_rom::rom_path_from_env()?;
    let dir = PathBuf::from(std::env::var_os("NCV2_ARG_SEQ")?);
    Some((RomSet::load(&rom).expect("ROM set").0, dir))
}

fn frames(dir: &Path) -> Vec<u64> {
    let mut frames: Vec<u64> = std::fs::read_dir(dir)
        .expect("capture directory")
        .filter_map(|e| {
            e.ok()?
                .file_name()
                .to_str()?
                .strip_prefix("frame-")?
                .parse()
                .ok()
        })
        .collect();
    frames.sort_unstable();
    frames
}

fn load(dir: &Path, frame: u64) -> Capture {
    Capture::load(&dir.join(format!("frame-{frame:05}"))).expect("capture")
}

fn vdp_of(capture: &Capture) -> VdpPorts {
    let v = &capture.video;
    let mut vdp = VdpPorts::with_mode(v.mode as u8, v.page_size_32x64);
    vdp.name_table = v.pattern_names;
    vdp.sprites = v.sprite_attributes;
    vdp.scroll = v.scroll;
    vdp.palette = v.palette;
    vdp
}

fn eeprom_of(dir: &Path) -> Vec<u8> {
    // MAME saves the 2 KiB array followed by the 32-byte ID area.
    match std::fs::read(dir.join(".mame/nvram/ncv2/at28c16")) {
        Ok(image) => image[..0x800].to_vec(),
        Err(_) => vec![0; 0x800],
    }
}

fn board_from<'r>(roms: &'r RomSet, capture: &Capture, eeprom: &[u8]) -> Board<'r> {
    let mut board = Board::new(&roms.maincpu);
    board
        .ram
        .copy_from_slice(capture.shared_ram.as_ref().expect("shared RAM"));
    board.vdp = vdp_of(capture);
    board.eeprom.copy_from_slice(eeprom);
    board
}

fn regs() -> Registers {
    Registers {
        sr: 0x2000,
        ..Registers::default()
    }
}

/// One original frame on the oracle.
fn oracle_frame(board: &mut Board) -> Vec<IoEvent> {
    let irq = board.interrupt(0x2408, 1, regs()).expect("IRQ1");
    assert!(irq.faults.is_empty(), "IRQ1 faults {:?}", irq.faults);
    let body = board.run_until(0x2502, regs(), &[0x251e]).expect("body");
    assert!(body.faults.is_empty(), "body faults {:?}", body.faults);
    // The sub CPU acknowledges the handshake word; the main loop then
    // copies the input words and returns to the VBlank wait.
    board.write_ram(0x40_0000, &[0, 0]);
    let tail = board.run_until(0x251e, regs(), &[0x24fc]).expect("tail");
    assert!(tail.faults.is_empty(), "tail faults {:?}", tail.faults);
    let mut io = irq.io;
    io.extend(body.io);
    io.extend(tail.io);
    io
}

#[test]
fn oracle_frame_matches_mame() {
    let Some((roms, dir)) = setup() else {
        eprintln!("NCV2_ROM_PATH / NCV2_ARG_SEQ not set; skipping");
        return;
    };
    let eeprom = eeprom_of(&dir);
    let frames = frames(&dir);
    let mut checked = 0;
    for pair in frames.windows(2).filter(|p| p[1] == p[0] + 1) {
        let (now, next) = (load(&dir, pair[0]), load(&dir, pair[1]));
        let mut board = board_from(&roms, &now, &eeprom);
        oracle_frame(&mut board);
        let expected = next.shared_ram.as_ref().unwrap();
        let mismatches: Vec<String> = (0..STACK.start)
            .filter(|&i| board.written[i] && board.ram[i] != expected[i])
            .map(|i| {
                format!(
                    "{:06x}: oracle {:02x} mame {:02x}",
                    0x40_0000 + i,
                    board.ram[i],
                    expected[i]
                )
            })
            .collect();
        assert!(
            mismatches.is_empty(),
            "frame {} -> {}: {mismatches:#?}",
            pair[0],
            pair[1]
        );
        checked += 1;
    }
    assert!(checked > 0, "no consecutive captures in {}", dir.display());
}

/// Task handlers and hooks run on the oracle, on the machine's state.
struct OracleTasks<'r> {
    board: Board<'r>,
    /// Handler address -> invocations.
    calls: BTreeMap<u32, u32>,
}

impl<'r> OracleTasks<'r> {
    fn new(roms: &'r RomSet) -> Self {
        OracleTasks {
            board: Board::new(&roms.maincpu),
            calls: BTreeMap::new(),
        }
    }

    fn call(&mut self, machine: &mut Machine, entry: u32, registers: Registers) {
        let board = &mut self.board;
        board.ram.copy_from_slice(machine.ram.image());
        board.vdp = machine.vdp.clone();
        board.eeprom.copy_from_slice(&machine.eeprom[..]);
        let outcome = board
            .call(entry, registers)
            .unwrap_or_else(|e| panic!("{entry:#x}: {e}"));
        assert!(
            outcome.faults.is_empty(),
            "{entry:#x}: faults {:?}",
            outcome.faults
        );
        for event in &outcome.io {
            if let IoEvent::CuskeyWrite {
                offset: 0x0d,
                value,
            } = event
            {
                machine.gfx_bank = value & 3;
            }
        }
        machine.ram.image_mut().copy_from_slice(&board.ram);
        machine.vdp = board.vdp.clone();
        machine.eeprom.copy_from_slice(&board.eeprom);
        *self.calls.entry(entry).or_default() += 1;
    }
}

impl Tasks for OracleTasks<'_> {
    fn run(&mut self, machine: &mut Machine, handler: u32, task: u32) {
        // Registers as the scheduler (0x265e) leaves them.
        let count = u32::from(machine.ram.w(0x40_0b5c));
        let mut registers = regs();
        registers.d[0] = task;
        registers.a[0] = 0x40_4d00 + 4 * count;
        registers.a[1] = handler;
        registers.a[5] = task;
        self.call(machine, handler, registers);
    }

    fn hook(&mut self, machine: &mut Machine, hook: u32) {
        let mut registers = regs();
        registers.a[0] = hook;
        self.call(machine, hook, registers);
    }
}

/// The sub CPU answers the handshake without changing the inputs.
struct IdleSub;

impl SubCpu for IdleSub {
    fn exchange(&mut self, machine: &mut Machine) {
        machine.ram.set_w(frame::HANDSHAKE, 0);
    }
}

fn compare_machine(what: &str, machine: &Machine, board: &Board) {
    let ours = machine.ram.image();
    let diffs: Vec<String> = (0..STACK.start)
        .filter(|&i| ours[i] != board.ram[i])
        .take(20)
        .map(|i| {
            format!(
                "{:06x}: native {:02x} oracle {:02x}",
                0x40_0000 + i,
                ours[i],
                board.ram[i]
            )
        })
        .collect();
    assert!(diffs.is_empty(), "{what}: RAM differs {diffs:#?}");
    let (a, b) = (&machine.vdp, &board.vdp);
    assert!(a.name_table == b.name_table, "{what}: name table differs");
    assert!(a.sprites == b.sprites, "{what}: sprites differ");
    assert!(a.scroll == b.scroll, "{what}: scroll table differs");
    assert!(a.palette == b.palette, "{what}: palette differs");
    assert_eq!(a.regs, b.regs, "{what}: VDP registers differ");
    assert!(
        machine.eeprom[..] == board.eeprom[..],
        "{what}: EEPROM differs"
    );
}

#[test]
fn native_frame_matches_oracle() {
    let Some((roms, dir)) = setup() else {
        eprintln!("NCV2_ROM_PATH / NCV2_ARG_SEQ not set; skipping");
        return;
    };
    let eeprom = eeprom_of(&dir);
    let mut tasks = OracleTasks::new(&roms);
    for frame in frames(&dir) {
        let capture = load(&dir, frame);
        let mut reference = board_from(&roms, &capture, &eeprom);
        oracle_frame(&mut reference);

        let mut machine = Machine {
            ram: Ram::from_image(capture.shared_ram.as_ref().unwrap()),
            vdp: vdp_of(&capture),
            ..Machine::default()
        };
        machine.eeprom.copy_from_slice(&eeprom);
        frame::run(&mut machine, &mut tasks, &mut IdleSub).expect("native frame");
        compare_machine(&format!("frame {frame}"), &machine, &reference);
    }
    eprintln!("handlers run by the oracle: {:x?}", tasks.calls);
}
