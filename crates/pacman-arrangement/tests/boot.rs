use std::path::Path;

use ncv2_core::ram::{BASE, Ram};
use ncv2_core::sound::SoundChannels;
use ncv2_core::system::{GLOBALS, Machine, credits, frame, global, sprites, stats, tasks, video};
use ncv2_oracle::{Board, Fault, Registers};
use ncv2_rom::RomSet;
use ncv2_testkit::{
    Hybrid, Inputs, STACK, SUB_ACKS, ScriptedSub, board_from_capture, differences, oracle_frame,
    roms, wandering_script,
};
use pacman_arrangement::{Game, boot::boot, root};

fn oracle_reset<'r>(roms: &'r RomSet, eeprom: &[u8; 0x800]) -> Board<'r> {
    let mut board = Board::new(&roms.maincpu);
    board.eeprom.copy_from_slice(eeprom);
    board.acks = SUB_ACKS.to_vec();
    // 0x18e58 delays the service screens and keeps the already-clear
    // watchdog clear. No VBlank is injected during the reset.
    board.stubs.push(0x18e58);
    board.step_limit = 1_800_000;
    let reset = u32::from_be_bytes(roms.maincpu[4..8].try_into().unwrap());
    let mut pc = reset;
    let mut regs = Registers {
        sr: 0x2700,
        sp: BASE + 0x10000,
        ..Registers::default()
    };
    loop {
        let result = board
            .run_until(pc, regs, &[0x18c82, 0x17b10, 0x24fc])
            .unwrap_or_else(|err| panic!("reset from {pc:#x}: {err:?}"));
        // MOVEM restores from the reset stack at 0x410000 and makes a
        // discarded word read past its last operand (e.g. at 0x17a5c).
        assert!(
            result.faults.chunks(2).all(|faults| faults
                == [
                    Fault::Unmapped {
                        address: 0x410000,
                        write: false
                    },
                    Fault::Unmapped {
                        address: 0x410001,
                        write: false
                    },
                ]),
            "reset from {pc:#x}: {:?}",
            result.faults
        );
        regs = result.registers;
        pc = result.stopped_at.unwrap();
        match pc {
            0x24fc => return board,
            // The H8 answers its reset handshake. Resume after the polls.
            0x18c82 => {
                board.write_ram(0x400002, &[0x80]);
                pc = 0x18c88;
            }
            0x17b10 => {
                board.write_ram(frame::HANDSHAKE, &[0; 2]);
                let step = board.run_until(pc, regs, &[0x17b18]).unwrap();
                assert!(step.faults.is_empty());
                regs = step.registers;
                pc = 0x17b18;
            }
            _ => unreachable!(),
        }
    }
}

fn assert_matches_board(machine: &Machine, board: &Board<'_>, context: &str) {
    let diffs = differences(machine, board, 16);
    assert!(diffs.is_empty(), "{context}: {diffs:#?}");
    assert_eq!(
        machine.vdp.system_control, board.vdp.system_control,
        "{context}"
    );
}

#[test]
fn power_on_matches_reset_vector() {
    let Some(roms) = roms() else { return };
    let erased = [0xff; 0x800];
    let factory = oracle_reset(&roms, &erased);
    let native = ncv2_core::system::boot::power_on(&roms, None).unwrap();
    assert_matches_board(&native, &factory, "erased EEPROM");
    assert_eq!(native.gfx_bank, 0);

    let mut saved: [u8; 0x800] = factory.eeprom.as_ref().try_into().unwrap();
    // Persist operator changes, a bookkeeping counter and a valid score
    // payload. The reset code repairs the settings checksum.
    saved[0x2b] = 1; // Free play.
    saved[0x4d] = 2; // Arrangement difficulty.
    saved[0x19] = 0; // Horizontal position below minimum.
    saved[stats::EEPROM_STATS + 3] = 67;
    saved[0x200] = 1;
    saved[0x201] = 4;
    saved[0x202..0x2da].fill(0);
    saved[0x202] = 4;
    let board = oracle_reset(&roms, &saved);
    let native = ncv2_core::system::boot::power_on(&roms, Some(&saved)).unwrap();
    assert_matches_board(&native, &board, "saved EEPROM");

    // An out-of-range option is repaired first. This path leaves the old
    // checksum for a subsequent boot and ignores an invalid score payload.
    saved[0x4d] = 0xff;
    saved[0x201] = 0;
    let board = oracle_reset(&roms, &saved);
    let native = ncv2_core::system::boot::power_on(&roms, Some(&saved)).unwrap();
    assert_matches_board(&native, &board, "out-of-range option");
}

#[test]
fn standalone_launch_matches_original_routines() {
    let Some(roms) = roms() else { return };
    let factory = oracle_reset(&roms, &[0xff; 0x800]);
    let mut free_play: [u8; 0x800] = factory.eeprom.as_ref().try_into().unwrap();
    free_play[0x2b] = 1;
    let saved = oracle_reset(&roms, &free_play);

    for (mut board, eeprom) in [(factory, None), (saved, Some(&free_play))] {
        let mut regs = Registers {
            sr: 0x2000,
            ..Registers::default()
        };
        regs.a[5] = tasks::BLOCKS;
        regs.a[6] = GLOBALS;
        // Run the first system-root handler with the shell spawn stubbed.
        board.stubs = vec![0x25594];
        let result = board.call(0x26c0, regs).unwrap();
        assert!(result.faults.is_empty(), "{:?}", result.faults);
        assert_eq!(board.ram_u16(global(1202)), 1);
        // Native starts before the first scheduler pass.
        board.write_ram(global(1202), &[0, 0]);
        board.write_ram(credits::vars::ARRANGEMENT, &[0, 1]);
        let launch = board.call(0x3440e, regs).unwrap();
        assert!(launch.faults.is_empty(), "{:?}", launch.faults);

        let native = boot(&roms, eeprom).unwrap();
        assert_matches_board(&native, &board, "standalone root installed");
    }
}

#[test]
fn standalone_reaches_play_and_game_over() {
    let Some(roms) = roms() else { return };
    let mut machine = boot(&roms, None).unwrap();
    let mut hybrid = Hybrid::new(Game::new(&roms).unwrap(), &roms);
    let mut script = wandering_script(0xace0f5);
    let mut began_play = None;
    let mut game_over = None;
    for at in 0..3600 {
        if at == 60 {
            // Insert the required coins through the H8 total, just as a
            // cabinet with an empty pool would receive them.
            let price = machine.ram.w(credits::vars::CREDITS_PER_START);
            machine.ram.set_w(credits::COIN_TOTALS, price);
        }
        frame::run(
            &mut machine,
            &mut hybrid,
            &mut ScriptedSub { inputs: script(at) },
        )
        .unwrap_or_else(|e| panic!("frame {at}: {e:?}"));
        if hybrid.oracle.calls.contains_key(&0x97350) || hybrid.native_calls.contains_key(&0x97350)
        {
            began_play.get_or_insert(at);
        }
        if machine.ram.w(root::vars::PHASE) == 396 {
            game_over.get_or_insert(at);
        }
    }
    let play = began_play.expect("in-play handler 0x97350");
    let end = game_over.expect("game-over exit phase");
    assert!(play < end);
    assert_eq!(
        machine.ram.w(tasks::vars::LIVE),
        4,
        "only board tasks after exit"
    );
    eprintln!("3,600 frames, play at {play}, game-over exit at {end}");
}

fn active_tasks(ram: &Ram) -> Vec<u32> {
    let mut active = Vec::new();
    let mut task = ram.l(tasks::vars::ROOT);
    while task != 0 {
        assert!(
            active.len() < tasks::BLOCK_COUNT as usize,
            "active-list cycle"
        );
        assert_eq!(
            usize::from(ram.w(task + tasks::fields::INDEX)),
            task_index(task)
        );
        if let Some(previous) = active.last() {
            assert_eq!(ram.l(task + tasks::fields::PREV), *previous);
        }
        active.push(task);
        task = ram.l(task + tasks::fields::NEXT);
    }
    assert_eq!(active.len(), usize::from(ram.w(tasks::vars::LIVE)));
    let mut free = ram.l(tasks::vars::FREE_HEAD);
    let tail = ram.l(tasks::vars::FREE_TAIL);
    for remaining in (0..tasks::BLOCK_COUNT as usize - active.len()).rev() {
        assert_eq!(
            usize::from(ram.w(free + tasks::fields::INDEX)),
            task_index(free)
        );
        assert_eq!(ram.w(free + tasks::fields::KIND), tasks::kind::FREE);
        assert_eq!(free == tail, remaining == 0, "free-list length");
        // 0x344c leaves the tail's previous active NEXT value intact.
        free = ram.l(free + tasks::fields::NEXT);
    }
    active
}

/// Compare the capture against the standalone task list in scheduler order.
/// Pool addresses are allocation history. Retain the correspondence for old
/// pointers in the scheduler's and sprite builder's work buffers.
fn compare_active_tasks(
    native: &Ram,
    capture: &Ram,
    pointers: &mut [u32; tasks::BLOCK_COUNT as usize],
    at: u32,
) {
    use tasks::fields::*;
    const SEQUENCER: u32 = tasks::BLOCKS + 4 * tasks::BLOCK_SIZE;
    let ours = active_tasks(native);
    let mut theirs = active_tasks(capture);
    assert_eq!(theirs.remove(1), SEQUENCER);
    assert_eq!(ours.len(), theirs.len(), "frame {at}, task count");
    for (&a, &b) in ours.iter().zip(&theirs) {
        pointers[task_index(a)] = b;
    }
    for (&a, &b) in ours.iter().zip(&theirs) {
        assert_eq!(
            native.l(a + HANDLER),
            capture.l(b + HANDLER),
            "frame {at}, handler"
        );
        assert_eq!(native.w(a + KIND), capture.w(b + KIND), "frame {at}, kind");
        assert_eq!(native.w(a + CHILDREN), capture.w(b + CHILDREN));
        let parent = capture.l(b + PARENT);
        let translated = match parent {
            SEQUENCER => tasks::BLOCKS,
            0 => 0,
            _ => ours[theirs.iter().position(|&p| p == parent).unwrap()],
        };
        assert_eq!(native.l(a + PARENT), translated, "frame {at}, parent");

        let handler = native.l(a + HANDLER);
        // At 0x90508 the player records the address of its new child.
        let locals_end = if handler == 0x906a0 {
            let child = native.l(a + 72);
            assert_eq!(pointers[task_index(child)], capture.l(b + 72));
            72
        } else {
            tasks::BLOCK_SIZE
        };
        for field in (NAME..locals_end).chain((locals_end + 4)..tasks::BLOCK_SIZE) {
            assert_eq!(
                native.b(a + field),
                capture.b(b + field),
                "frame {at}, handler {:x}, field {field:#x}",
                native.l(a + HANDLER)
            );
        }
    }
}

fn task_index(address: u32) -> usize {
    assert_eq!((address - tasks::BLOCKS) % tasks::BLOCK_SIZE, 0);
    ((address - tasks::BLOCKS) / tasks::BLOCK_SIZE) as usize
}

#[test]
fn standalone_frames_match_capture_handover() {
    let Some(roms) = roms() else { return };
    let Some(dir) = std::env::var_os("NCV2_HANDOVER") else {
        eprintln!("NCV2_HANDOVER not set; skipping");
        return;
    };
    let mut capture = board_from_capture(&roms, Path::new(&dir));
    // The capture loader has no raw CRTC registers. Recover the timing
    // from the original reset with the recorded cabinet's settings.
    let reset = oracle_reset(&roms, capture.eeprom.as_ref().try_into().unwrap());
    capture.vdp.regs[39..47].copy_from_slice(&reset.vdp.regs[39..47]);
    let mut regs = Registers {
        sr: 0x2000,
        ..Registers::default()
    };
    // Two sequencer passes precede the launch in this recording. Align
    // frame zero with the pass in which 0x85628 first executes.
    for _ in 0..2 {
        oracle_frame(&mut capture, &mut regs, Inputs::default()).unwrap();
    }
    let initial_capture = Ram::from_image(&capture.ram);
    let mut native = boot(&roms, None).unwrap();
    // Match the pre-handover coin pulse with the same slot and run the
    // board's credit handler once, without advancing gameplay time.
    native.ram.set_w(credits::COIN_TOTALS + 2, 1);
    let channels = SoundChannels::extract(&roms).unwrap();
    credits::coin_task(&mut native, &channels, tasks::BLOCKS + tasks::BLOCK_SIZE);
    // Align the title's RNG-driven animation and the game clock to the
    // recorded launch. The independent cold session uses the reset seed.
    native
        .ram
        .set_w(global(1202), initial_capture.w(global(1202)));
    native
        .ram
        .set_w(frame::VBLANK_TOTAL, initial_capture.w(frame::VBLANK_TOTAL));
    let initial_native = native.ram.clone();
    let mut hybrid = Hybrid::new(Game::new(&roms).unwrap(), &roms);
    // Coin accounting ran natively while preparing this fixture. Start the
    // oracle at the same register inputs once; all replay outputs stay independent.
    hybrid.oracle.registers.d = native.residue.d;
    hybrid.oracle.registers.a[..7].copy_from_slice(&native.residue.a);
    let mut script = wandering_script(0xace0f5);
    let mut pointers = [0; tasks::BLOCK_COUNT as usize];
    // Through the title, instructions and the first round's setup.
    for at in 0..736 {
        let inputs = script(at);
        // The original 0x2a26 writes the bank in IRQ1, before the tasks
        // write the shadow for the next pass.
        let expected_bank = capture.ram_u16(video::GFX_BANK) as u8 & 3;
        oracle_frame(&mut capture, &mut regs, inputs).unwrap();
        frame::run(&mut native, &mut hybrid, &mut ScriptedSub { inputs }).unwrap();
        let ram = Ram::from_image(&capture.ram);
        compare_active_tasks(&native.ram, &ram, &mut pointers, at);
        compare_launch_ram(
            &native.ram,
            &ram,
            &initial_native,
            &initial_capture,
            &pointers,
            at,
        );
        assert_eq!(&native.eeprom[..], &capture.eeprom[..], "frame {at} EEPROM");
        if at >= 6 {
            assert_eq!(native.gfx_bank, expected_bank, "frame {at} gfx bank");
            assert!(
                native.vdp.name_table == capture.vdp.name_table,
                "frame {at} name table"
            );
            assert!(
                native.vdp.sprites == capture.vdp.sprites,
                "frame {at} sprites"
            );
            assert!(native.vdp.scroll == capture.vdp.scroll, "frame {at} scroll");
            assert!(
                native.vdp.palette == capture.vdp.palette,
                "frame {at} palette"
            );
            assert_eq!(native.vdp.regs, capture.vdp.regs, "frame {at} VDP");
        } else {
            // IRQ1 is still uploading reset or shell data before the
            // Arrangement enables the display.
            assert_eq!(native.vdp.regs[7] & 1, 0, "frame {at} native display");
            assert_eq!(capture.vdp.regs[7] & 1, 0, "frame {at} capture display");
        }
    }
    assert!(
        hybrid.oracle.calls.contains_key(&0x9e1e4) || hybrid.native_calls.contains_key(&0x9e1e4),
        "round setup reached"
    );
    eprintln!("736 capture-aligned frames through round setup");
}

fn compare_launch_ram(
    native: &Ram,
    capture: &Ram,
    initial_native: &Ram,
    initial_capture: &Ram,
    pointers: &[u32; tasks::BLOCK_COUNT as usize],
    at: u32,
) {
    let mut ours = native.clone();
    for address in [
        root::vars::LAST_TASK,
        root::vars::MAIN_TASK,
        0x406e78, // Player object pointers installed by 0x905a8 / 0x905ce.
        0x406e7c,
        0x406eac, // Task pointer installed by 0x9df14.
        root::vars::PLAYER_TASKS[0],
        root::vars::PLAYER_TASKS[1],
    ]
    .into_iter()
    .chain((tasks::vars::OBJECT_LIST..tasks::vars::OBJECT_LIST + 512).step_by(4))
    .chain((sprites::SORTED..sprites::SORTED + 512).step_by(4))
    {
        let ptr = ours.l(address);
        if ptr != 0 {
            ours.set_l(address, pointers[task_index(ptr)]);
        }
    }
    for (offset, (&a, &b)) in ours.image()[..STACK.start]
        .iter()
        .zip(capture.image())
        .enumerate()
    {
        if a == b {
            continue;
        }
        let addr = BASE + offset as u32;
        let shell_history = match addr {
            // Scheduler allocator counters and free links depend on the
            // sequencer and the menu tasks allocated before launch.
            0x400b4c..=0x400b53 | 0x400b58..=0x400b59 | 0x400d00..=0x404cff => true,
            // Coin meters are consumed asynchronously by the H8. The
            // credit counts themselves and input state are compared.
            0x400020..=0x400023 => true,
            0x400798..=0x40079b | 0x400808..=0x40080b => true,
            // Shell selection and coin sound commands still in flight.
            0x400100..=0x40013f | 0x400b60..=0x400b9f => true,
            // Pending video globals/shadow before the game's first
            // upload replaces the shell buffers.
            0x40082c..=0x4008ad | 0x405304..=0x405451 if at < 6 => true,
            _ => false,
        };
        // Scratch bytes carried unchanged on both paths retain their
        // initial H8 or shell contents. This does not mask new writes.
        let carried = a == initial_native.b(addr) && b == initial_capture.b(addr);
        assert!(
            shell_history || carried,
            "frame {at}, RAM {addr:#06x}: {a:02x} != {b:02x}"
        );
    }
}
