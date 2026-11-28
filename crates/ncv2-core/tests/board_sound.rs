//! Board attachment must preserve the real firmware's reset completion state.
use ncv2_audio::driver::FIRST_TICK;
use ncv2_core::system::{Machine, credits};
use ncv2_h8_oracle::Oracle;

#[test]
fn attached_reset_matches_h8_completion() {
    let Some(path) = ncv2_rom::rom_path_from_env() else {
        return;
    };
    let (rom, _) = ncv2_rom::RomSet::load(&path).unwrap();
    let mut machine = Machine::default();
    let mut oracle = Oracle::new(
        &rom.mcu,
        &rom.samples,
        machine.ram.image().try_into().unwrap(),
    );
    machine.enable_sound(&rom);
    oracle.run_to_pc(0x10b0, 100_000).unwrap();
    assert_eq!(machine.ram.image(), oracle.ram());
    // Dirty a voice and its event cursor, a sequence and a claim. All must
    // be cleaned before the main CPU can post its initialization command.
    for offset in [0x950a, 0x9f00, 0xc034, 0xc038, 0xd800] {
        machine.ram.set_w(0x400000 + offset, 0x6969);
        oracle.ram_mut()[offset as usize..offset as usize + 2].fill(0x69);
    }
    for range in [0x100..0x140, 0x200..0x240, 0xb60..0xba0] {
        oracle.ram_mut()[range].fill(0);
    }
    oracle.ram_mut()[0x58a..0x58c].fill(0xff);
    oracle.ram_mut()[0x580..0x582].fill(0x5a);
    credits::reset_machine_sound(&mut machine);
    oracle.run_tick_with_chip_cycle(FIRST_TICK).unwrap();
    oracle.ram_mut()[0x100..0x102].copy_from_slice(&0x4000u16.to_be_bytes());
    assert_eq!(machine.ram.image(), oracle.ram());
    assert_eq!(machine.ram.w(credits::SOUND_RESET), 0);
}

#[test]
fn frame_clock_matches_h8_without_audio_callback() {
    use ncv2_audio::driver::{H8_CLOCK_HZ, TIMER_PERIOD};
    let Some(path) = ncv2_rom::rom_path_from_env() else {
        return;
    };
    let (rom, _) = ncv2_rom::RomSet::load(&path).unwrap();
    let mut machine = Machine::default();
    let mut oracle = Oracle::new(
        &rom.mcu,
        &rom.samples,
        machine.ram.image().try_into().unwrap(),
    );
    machine.enable_sound(&rom);
    oracle.run_to_pc(0x10b0, 100_000).unwrap();
    let mut next_tick = FIRST_TICK;
    let mut samples = 0;
    let mut nonzero = false;
    for frame in 1..=180u64 {
        if frame == 4 {
            machine.ram.set_w(0x400100, 0x410a);
            oracle.ram_mut()[0x100..0x102].copy_from_slice(&0x410au16.to_be_bytes());
        }
        // No host callback drives either machine. Include fractional H8 clocks.
        let cycle = frame * H8_CLOCK_HZ * 402 * 261 / 6_144_000;
        machine.advance_sound_frame(402 * 261);
        while next_tick <= cycle {
            oracle.run_tick_with_chip_cycle(next_tick).unwrap();
            next_tick += TIMER_PERIOD;
        }
        assert_eq!(machine.ram.image(), oracle.ram(), "video frame {frame}");
        let output = machine.drain_audio();
        samples += output.len() as u64;
        nonzero |= output.iter().any(|frame| *frame != [0; 2]);
        assert_eq!(samples, cycle * 85_333 / H8_CLOCK_HZ);
    }
    assert!(nonzero, "command 10a should reach the front DAC");
}

#[test]
fn handler_snapshot_shares_sound_until_mutation() {
    let Some(path) = ncv2_rom::rom_path_from_env() else {
        return;
    };
    let (rom, _) = ncv2_rom::RomSet::load(&path).unwrap();
    let mut machine = Machine::default();
    machine.enable_sound(&rom);
    let snapshot = machine.clone();
    assert!(std::sync::Arc::ptr_eq(
        machine.sound.as_ref().unwrap(),
        snapshot.sound.as_ref().unwrap()
    ));
    machine.advance_sound_frame(402 * 261);
    assert!(!std::sync::Arc::ptr_eq(
        machine.sound.as_ref().unwrap(),
        snapshot.sound.as_ref().unwrap()
    ));
}

use ncv2_core::{ram::BASE, system::frame};
use ncv2_oracle::{Board, Fault, Registers};

fn oracle_reset_with_h8<'r>(roms: &'r ncv2_rom::RomSet) -> (Board<'r>, Oracle<'r>) {
    let mut board = Board::new(&roms.maincpu);
    board.eeprom.fill(0xff);
    let mut h8: Option<Oracle<'r>> = None;
    let mut tick = FIRST_TICK;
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
            .run_until(pc, regs, &[0x18c82, 0x17b10, 0x196ba, 0x1469e, 0x24fc])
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
            0x24fc => {
                let mut h8 = h8.unwrap();
                h8.ram_mut().copy_from_slice(&board.ram);
                return (board, h8);
            }
            // The H8 answers its reset handshake. Resume after the polls.
            0x18c82 => {
                let mut cpu = Oracle::new(
                    &roms.mcu,
                    &roms.samples,
                    board.ram.as_ref().try_into().unwrap(),
                );
                cpu.run_to_pc(0x10b0, 100_000).unwrap();
                board.ram.copy_from_slice(cpu.ram());
                h8 = Some(cpu);
                pc = 0x18c88;
            }
            0x196ba | 0x1469e => {
                let cpu = h8.as_mut().unwrap();
                cpu.ram_mut().copy_from_slice(&board.ram);
                cpu.run_tick_with_chip_cycle(tick).unwrap();
                tick += ncv2_audio::driver::TIMER_PERIOD;
                board.ram.copy_from_slice(cpu.ram());
                pc = if pc == 0x196ba { 0x196c2 } else { 0x146a6 };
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

#[test]
fn live_boot_and_first_frames_match_both_cpus() {
    let Some(path) = ncv2_rom::rom_path_from_env() else {
        return;
    };
    let (rom, _) = ncv2_rom::RomSet::load(&path).unwrap();
    let (board, mut h8) = oracle_reset_with_h8(&rom);
    let mut native = ncv2_core::system::boot::power_on_with_sound(&rom, None).unwrap();
    // The unchanged 68000 comparisons exclude its stack; all shared sound
    // workspace lies below this boundary and is compared byte for byte.
    for (offset, (&a, &b)) in native.ram.image()[..0xff00]
        .iter()
        .zip(&board.ram[..0xff00])
        .enumerate()
    {
        assert_eq!(a, b, "boot RAM {offset:04x}");
    }
    assert_eq!(native.vdp.regs, board.vdp.regs);
    assert_eq!(&native.eeprom[..], &board.eeprom[..]);
    // Align only the 68000's discarded stack, not any sound state.
    h8.ram_mut()[0xff00..].copy_from_slice(&native.ram.image()[0xff00..]);
    let origin = FIRST_TICK + ncv2_audio::driver::TIMER_PERIOD;
    let mut tick = origin + ncv2_audio::driver::TIMER_PERIOD;
    for frame in 1..=12 {
        native.advance_sound_frame(402 * 261);
        let cycle = origin + frame * ncv2_audio::driver::H8_CLOCK_HZ * 402 * 261 / 6_144_000;
        while tick <= cycle {
            h8.run_tick_with_chip_cycle(tick).unwrap();
            tick += ncv2_audio::driver::TIMER_PERIOD;
        }
        for (offset, (&a, &b)) in native.ram.image().iter().zip(h8.ram()).enumerate() {
            assert_eq!(a, b, "frame {frame} RAM {offset:04x}");
        }
        native.drain_audio();
    }
}
