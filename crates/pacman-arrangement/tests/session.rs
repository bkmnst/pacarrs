//! A whole game session of the original Arrangement on the oracle, checked
//! frame by frame against native frames (native system layer and native
//! handlers, the oracle for the rest).
//!
//! Requires `NCV2_ROM_PATH` and `NCV2_HANDOVER` (the MAME capture taken
//! just before the collection shell starts the Arrangement); skipped
//! otherwise.  `NCV2_SESSION_FRAMES` sets the length (default 3600: title,
//! instructions, play until game over, back to the shell).
//!
//! Debugging options: `NCV2_DETECT_LEAKS=1` (handlers reading inherited
//! registers), `NCV2_WATCH=FRAME:ADDR,...` (the original's writes),
//! `NCV2_LIST_HANDLERS=1` (handlers still on the oracle),
//! `NCV2_COVERAGE=FILE` (instructions the original executed).

use std::path::PathBuf;

use ncv2_core::system::frame;
use ncv2_testkit::{
    Hybrid, ScriptedSub, Session, board_from_capture, differences, machine_from_board, roms,
    wandering_script,
};
use pacman_arrangement::Game;

#[test]
fn native_frames_match_original_session() {
    let Some(roms) = roms() else { return };
    let Some(dir) = std::env::var_os("NCV2_HANDOVER").map(PathBuf::from) else {
        eprintln!("NCV2_HANDOVER not set; skipping");
        return;
    };
    let frames: u32 = std::env::var("NCV2_SESSION_FRAMES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3600);
    let mut session = Session::new(board_from_capture(&roms, &dir), wandering_script(0xace0f5));
    // The oracle session has no H8 execution. Keep sound-owned work nonzero
    // so an accidental native clear is observable on every handler comparison.
    for offset in 0x9500..0xe000 {
        session.board.ram[offset] = (offset as u8).wrapping_mul(37) | 1;
    }
    let mut hybrid = Hybrid::new(Game::new(&roms).expect("game data"), &roms);
    hybrid.oracle.detect_leaks = std::env::var_os("NCV2_DETECT_LEAKS").is_some();
    // Debugging aid: NCV2_WATCH=FRAME:ADDR,ADDR... reports the original's
    // writes to those RAM bytes during that frame.
    let watch: Option<(u32, Vec<u32>)> = std::env::var("NCV2_WATCH").ok().map(|v| {
        let (frame, list) = v.split_once(':').expect("FRAME:ADDR,...");
        let addresses = list.split(',').map(|a| u32::from_str_radix(a, 16).unwrap());
        (frame.parse().unwrap(), addresses.collect())
    });
    // NCV2_COVERAGE=FILE writes the address of every instruction the
    // original executed (hex, one per line), for `tools/re/m68k.py cover`.
    let coverage_file = std::env::var_os("NCV2_COVERAGE").map(PathBuf::from);
    let mut covered = std::collections::BTreeSet::new();
    session.board.trace_pcs = coverage_file.is_some();
    // RAM/VDP are refreshed from the capture each frame, but register
    // residue belongs to native execution and must survive that refresh.
    let mut residue = ncv2_core::system::Residue::NONE;
    for _ in 0..frames {
        if let Some((frame, addresses)) = &watch {
            session.board.watch = if session.frame == *frame {
                addresses.clone()
            } else {
                Vec::new()
            };
        }
        let mut machine = machine_from_board(&session.board);
        machine.residue = residue;
        let inputs = session.peek_inputs();
        let at = session.frame;
        session.step().expect("original frame");
        frame::run(&mut machine, &mut hybrid, &mut ScriptedSub { inputs })
            .unwrap_or_else(|e| panic!("frame {at}: {e:?}"));
        residue = machine.residue;
        covered.extend(session.board.visited.drain(..));
        for hit in session.board.watched.drain(..) {
            eprintln!("frame {at}: {hit:x?}");
        }
        let diffs = differences(&machine, &session.board, 16);
        assert!(diffs.is_empty(), "frame {at}: {diffs:#?}");
    }
    if let Some(path) = coverage_file {
        let lines: String = covered.iter().map(|pc| format!("{pc:x}\n")).collect();
        std::fs::write(&path, lines).expect("write coverage");
        eprintln!(
            "{} instructions covered -> {}",
            covered.len(),
            path.display()
        );
    }
    eprintln!(
        "{frames} frames; native share of handler calls {:.1}%",
        100.0 * hybrid.native_share()
    );
    eprintln!("oracle handlers: {}", hybrid.oracle.calls.len());
    if std::env::var_os("NCV2_LIST_HANDLERS").is_some() {
        for (handler, calls) in &hybrid.oracle.calls {
            eprintln!("  oracle {handler:06x} {calls}");
        }
    }
    if hybrid.oracle.detect_leaks {
        eprintln!(
            "handlers reading inherited registers: {:x?}",
            hybrid.oracle.leak_readers
        );
    }
}
