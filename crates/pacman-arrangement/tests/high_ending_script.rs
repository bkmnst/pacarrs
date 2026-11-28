//! Generated ending-script, delayed-video and completion-statistics cases.
use ncv2_core::system::{global, tasks};
use ncv2_oracle::Registers;
use ncv2_testkit::{Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{high_ending_script::HANDLERS, program::Program};
#[test]
fn ending_script_and_timed_states_match_original() {
    let Some(roms) = roms() else {
        return;
    };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xb5da0);
    for native in HANDLERS {
        for case in 0..160 {
            let mut m = random_machine(&mut rng, 1);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            m.ram.set_l(t + 28, native.address);
            m.ram.set_l(t + 32, 0xb5da0);
            m.ram
                .set_w(t + 40, [0, 1, 2, 3, 32767, 32768, 65535][case % 7]);
            m.ram.set_l(
                t + 120,
                [
                    0, 0x04040404, 0x78787878, 0x7c7c7c7c, 0x80808080, 0xfffffffc,
                ][case % 6],
            );
            m.ram.set_l(t + 62, 0x405c00);
            m.ram.set_w(tasks::vars::OBJECT_COUNT, (case % 128) as u16);
            m.ram.set_w(0x400cb2, rng.bits() as u16);
            m.ram.set_l(global(1224), 0x4007b0);
            m.ram.set_b(0x406eec, if case % 2 == 0 { 0 } else { 1 });
            m.ram.set_b(0x406eed, if case % 3 == 0 { 0 } else { 1 });
            let mut at = 0x405c00;
            let mut put = |v: u32| {
                m.ram.set_l(at, v);
                at += 4;
            };
            match case % 8 {
                0..=2 => {
                    put([0, 4, 16][case % 8]);
                    put((case % 32) as u32);
                    put((case % 32) as u32);
                    put([0, 32, 65500][case % 3]);
                    put(0x405d00);
                    put(12);
                }
                3 => {
                    put(20);
                    put(12);
                }
                4 => {
                    put(8);
                    put(64);
                }
                5 => {
                    put(24);
                    put(128);
                }
                6 => {
                    put(12);
                }
                _ => {
                    put(28);
                }
            }
            for (i, v) in [188, 156, 0, 1, 63, 191].into_iter().enumerate() {
                m.ram.set_b(0x405d00 + i as u32, v);
            }
            if case >= 120 {
                let free = ((case - 120) % 34) as u16;
                while m.ram.w(global(856)) < 127 - free {
                    tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
                }
            }
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            let regs = Registers {
                d: m.residue.d,
                a: [
                    tasks::vars::OBJECT_LIST + 4 * u32::from(m.ram.w(tasks::vars::OBJECT_COUNT)),
                    0,
                    0,
                    0,
                    0,
                    t,
                    0x400800,
                ],
                ..Default::default()
            };
            m.ram.set_l(regs.sp, ncv2_oracle::SENTINEL);
            let mut board = ncv2_oracle::Board::new(&roms.maincpu);
            board.ram.copy_from_slice(m.ram.image());
            board.vdp = m.vdp.clone();
            board.eeprom.copy_from_slice(&m.eeprom[..]);
            board.trace_pcs = std::env::var_os("NCV2_HIGH_COVERAGE").is_some();
            let out = board.run_until(native.address, regs, &[]).unwrap();
            assert!(
                out.faults.is_empty(),
                "{:x} case {case}: {:?}",
                native.address,
                out.faults
            );
            (native.run)(&mut m, &p, t);
            let diffs = machine_differences(&m, &ncv2_testkit::machine_from_board(&board), 16);
            assert!(
                diffs.is_empty(),
                "{:x} case {case}: {diffs:?}",
                native.address
            );
            for reg in 1..8 {
                assert_eq!(
                    m.residue.d[reg], out.registers.d[reg],
                    "{:x} case {case} D{reg}",
                    native.address
                );
            }
            assert_eq!(m.halt, None);
            if let Some(path) = std::env::var_os("NCV2_HIGH_COVERAGE") {
                use std::io::Write;
                let mut f = std::fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(path)
                    .unwrap();
                for pc in board.visited {
                    writeln!(f, "{pc:x}").unwrap();
                }
            }
        }
    }
}

#[test]
fn shared_statistics_recorders_match_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x14d58);
    for entry in [0x14d22, 0x14d58] {
        for case in 0..96 {
            let mut m = random_machine(&mut rng, 1);
            m.ram.set_l(global(1224), 0x4007b0);
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            let game = [0, 1, 2, 3, 4, 255, 32768, 65535][case % 8];
            let player = [0, 1, 2, 32768, 65535][case / 3 % 5];
            let counter = [0, 8, 9, 10, 32768, 65535][case / 5 % 6];
            let amount = rng.bits() as u16;
            for (reg, value) in [(0, game), (1, player), (2, counter), (3, amount)] {
                m.residue.d[reg] = (m.residue.d[reg] & 0xffff0000) | u32::from(value);
            }
            let regs = Registers {
                d: m.residue.d,
                ..Default::default()
            };
            m.ram.set_l(regs.sp, ncv2_oracle::SENTINEL);
            let mut board = ncv2_oracle::Board::new(&roms.maincpu);
            board.ram.copy_from_slice(m.ram.image());
            board.vdp = m.vdp.clone();
            board.eeprom.copy_from_slice(&m.eeprom[..]);
            board.trace_pcs = std::env::var_os("NCV2_HIGH_COVERAGE").is_some();
            let out = board.run_until(entry, regs, &[]).unwrap();
            assert!(out.faults.is_empty());
            if entry == 0x14d22 {
                ncv2_core::system::stats::record_end(&mut m, &roms.maincpu, game, player);
            } else {
                ncv2_core::system::stats::record_counter(
                    &mut m,
                    &roms.maincpu,
                    game,
                    player,
                    counter,
                    amount,
                );
            }
            assert!(
                machine_differences(&m, &ncv2_testkit::machine_from_board(&board), 16).is_empty(),
                "{entry:x} case {case}"
            );
            assert_eq!(m.residue.d, out.registers.d);
            if let Some(path) = std::env::var_os("NCV2_HIGH_COVERAGE") {
                use std::io::Write;
                let mut f = std::fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(path)
                    .unwrap();
                for pc in board.visited {
                    writeln!(f, "{pc:x}").unwrap();
                }
            }
        }
    }
}
