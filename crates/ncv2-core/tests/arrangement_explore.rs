//! Exploratory runs of the original Pac-Man Arrangement on the oracle
//! (ignored by default; they print reports).
//!
//! `live_in_from_handover`: from the MAME capture taken just before the
//! collection shell starts the Arrangement (`NCV2_HANDOVER`, a capture
//! directory), run the original program for many frames with scripted
//! inputs and report every RAM byte read before it was written: the state
//! the shell hands over. `NCV2_FRAMES` limits the trace (3574 stops after
//! the Arrangement exits, before the shell installs its next screen).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use ncv2_graphics::VdpPorts;
use ncv2_graphics::capture::Capture;
use ncv2_oracle::{Board, IoEvent, Registers};
use ncv2_rom::RomSet;

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn regs() -> Registers {
    Registers {
        sr: 0x2000,
        ..Registers::default()
    }
}

fn task_handlers(board: &Board) -> Vec<u32> {
    let l = |a: u32| {
        let b = board.ram_slice(a, 4);
        u32::from_be_bytes([b[0], b[1], b[2], b[3]])
    };
    let mut task = l(0x40_0b48);
    let mut handlers = Vec::new();
    while task != 0 && handlers.len() < 130 {
        handlers.push(l(task + 28));
        task = l(task + 8);
    }
    handlers
}

#[test]
#[ignore = "exploratory report"]
fn live_in_from_handover() {
    let (Some(rom), Some(dir)) = (
        ncv2_rom::rom_path_from_env(),
        std::env::var_os("NCV2_HANDOVER"),
    ) else {
        eprintln!("NCV2_ROM_PATH / NCV2_HANDOVER not set; skipping");
        return;
    };
    let roms = RomSet::load(&rom).expect("ROM set").0;
    let dir = PathBuf::from(dir);
    let capture = Capture::load(&dir).expect("capture");
    let mut board = Board::new(&roms.maincpu);
    board.trace_pcs = true;
    board.step_limit = 2_000_000;
    board.acks.push((0x40_0580, 0x5a5a));
    board
        .ram
        .copy_from_slice(capture.shared_ram.as_ref().unwrap());
    let v = &capture.video;
    let mut vdp = VdpPorts::with_mode(v.mode as u8, v.page_size_32x64);
    vdp.name_table = v.pattern_names;
    vdp.sprites = v.sprite_attributes;
    vdp.scroll = v.scroll;
    vdp.palette = v.palette;
    board.vdp = vdp;
    let nvram = dir.join("../.mame/nvram/ncv2/at28c16");
    if let Ok(image) = std::fs::read(nvram) {
        board.eeprom.copy_from_slice(&image[..0x800]);
    }
    let frames: u32 = std::env::var("NCV2_FRAMES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(6000);
    let mut rng = Rng(0x00ac_e0f5);
    let mut held: u8 = 0;
    let mut previous: Vec<u32> = Vec::new();
    let mut first_vdp_reads = BTreeMap::new();
    let mut first_vdp_writes = BTreeMap::new();
    let mut banks = BTreeSet::new();
    for frame in 0..frames {
        // Inputs: Start at frame 300 and every 1200 frames after (to get
        // through title screens and continue prompts); a new random
        // joystick direction every 20 frames.
        let start = frame % 1200 == 300;
        if frame % 20 == 0 {
            held = 1 << (rng.next() % 4);
        }
        let p1 = held | if start { 0x80 } else { 0 };
        let irq = board.interrupt(0x2408, 1, regs()).expect("IRQ1");
        assert!(irq.faults.is_empty(), "frame {frame}: {:?}", irq.faults);
        board.visited.clear();
        let body = match board.run_until(0x2502, regs(), &[0x251e, 0x24fc]) {
            Ok(body) => body,
            Err(e) => {
                let tail: Vec<String> = board.visited[board.visited.len() - 40..]
                    .iter()
                    .map(|pc| format!("{pc:x}"))
                    .collect();
                panic!("frame {frame}: {e}; last pcs {}", tail.join(" "));
            }
        };
        assert!(body.faults.is_empty(), "frame {frame}: {:?}", body.faults);
        let tail = if body.stopped_at == Some(0x251e) {
            let old = board.ram[4];
            board.write_ram(0x40_0000, &[0, 0]);
            board.write_ram(0x40_0004, &[p1, p1 & !old, 0, 0]);
            let tail = board.run_until(0x251e, regs(), &[0x24fc]).expect("tail");
            assert!(tail.faults.is_empty(), "frame {frame}: {:?}", tail.faults);
            tail.io
        } else {
            Vec::new()
        };
        for event in irq.io.into_iter().chain(body.io).chain(tail) {
            match event {
                IoEvent::VdpRead { port, .. } => {
                    first_vdp_reads.entry(port).or_insert(frame);
                }
                IoEvent::VdpWrite { port, .. } => {
                    first_vdp_writes.entry(port).or_insert(frame);
                }
                // Word writes put their bank bits on the low data lane.
                IoEvent::CuskeyWrite { offset: 13, value } => {
                    banks.insert(value & 3);
                }
                _ => {}
            }
        }
        let handlers: Vec<u32> = task_handlers(&board);
        let set: BTreeSet<u32> = handlers.iter().copied().collect();
        let old: BTreeSet<u32> = previous.iter().copied().collect();
        if set.difference(&old).count() + old.difference(&set).count() > 2 {
            let text: Vec<String> = handlers.iter().map(|h| format!("{h:x}")).collect();
            eprintln!("frame {frame}: {}", text.join(" "));
        }
        previous = handlers;
    }
    for (port, frame) in first_vdp_reads {
        eprintln!(
            "VDP port {port} first read on frame {frame}, first write on frame {:?}",
            first_vdp_writes.get(&port)
        );
    }
    eprintln!("Graphics banks written: {banks:?}");
    let image = capture.shared_ram.as_ref().unwrap();
    board.live_in_pc.sort_unstable();
    let mut runs: Vec<(u32, u32, u32)> = Vec::new();
    for &(address, pc) in &board.live_in_pc {
        match runs.last_mut().filter(|r| r.1 + 1 == address && r.2 == pc) {
            Some(run) => run.1 = address,
            None => runs.push((address, address, pc)),
        }
    }
    eprintln!("live-in RAM ({} bytes):", board.live_in_pc.len());
    for (start, end, pc) in runs {
        let values = &image[(start - 0x400000) as usize..=(end - 0x400000) as usize];
        eprintln!("  {start:06x}..={end:06x} first read at {pc:06x}, bytes {values:02x?}");
    }
}
