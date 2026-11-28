//! Ending collectible and synchronized companion actors, without dump fixtures.
use ncv2_core::system::{Halt, tasks};
use ncv2_oracle::Registers;
use ncv2_testkit::{OracleTasks, Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{high_awards::HANDLERS, program::Program};
#[test]
fn ending_collectible_and_companions_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb9b32);
    for native in HANDLERS {
        let cases = if native.address == 0xb9b32 { 320 } else { 192 };
        for case in 0..cases {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let owner = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let parent = tasks::spawn(&mut m.ram, owner, 3).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            let target = tasks::spawn(&mut m.ram, owner, 3).unwrap();
            let players = [
                tasks::spawn(&mut m.ram, owner, 3).unwrap(),
                tasks::spawn(&mut m.ram, owner, 3).unwrap(),
            ];
            m.ram.set_l(t + 28, native.address);
            m.ram.set_l(t + 120, target);
            m.ram.set_l(0x406ea0, target);
            m.ram.set_w(
                parent + 58,
                [0, 128, 129, 152, 153, 400, 32767, 32768, 65535][case % 9],
            );
            m.ram
                .set_w(parent + 76, [0, 1, 2, 3, 4, 65535][case / 3 % 6]);
            m.ram
                .set_w(0x406ee2, if case < 3 { [8, 12, 12][case] } else { 0 });
            m.ram.set_b(0x4008c3, (case % 4) as u8);
            m.ram.set_w(0x406e66, (case % 2) as u16);
            m.ram
                .set_w(target + 32, [0, 1, 124, 239, 255][case / 5 % 5]);
            m.ram.set_w(
                target + 36,
                [-300i16, -168, -19, -1, 0][case / 7 % 5] as u16,
            );
            let kind = match native.address {
                0xba00a | 0xba0e2 | 0xba152 => 1,
                0xba1e6 | 0xba32e => 2,
                _ => 0,
            };
            let dy = [0, -34, 34][kind];
            let dx = [19, 10, 10][kind];
            m.ram.set_w(
                t + 32,
                m.ram
                    .w(target + 32)
                    .wrapping_add_signed(dy + [-12, -11, -10, 0, 10, 11][case % 6]),
            );
            m.ram.set_w(
                t + 36,
                m.ram
                    .w(target + 36)
                    .wrapping_add_signed(dx + [-12, -11, -10, 0, 10, 11][case / 2 % 6]),
            );
            m.ram.set_w(t + 34, rng.bits() as u16);
            m.ram.set_w(t + 38, rng.bits() as u16);
            if native.address == 0xb9b32 {
                m.ram.set_w(t + 32, 100);
                m.ram.set_w(
                    t + 36,
                    if case == 1 {
                        (-362i16) as u16
                    } else if case == 2 {
                        (-361i16) as u16
                    } else {
                        (-120i16) as u16
                    },
                );
            }
            m.ram.set_w(
                t + 58,
                [0, 1, 256, 1112, 1152, 1153, 32767, 32768, 65535][case / 3 % 9],
            );
            m.ram
                .set_w(t + 46, [0, 112, 113, 114, 115, 116, 65535][case % 7]);
            m.ram
                .set_w(t + 50, [0, 1, 0x0405, 0x05ff, 65535][case / 5 % 5]);
            m.ram.set_w(t + 52, [0, 1, 65535][case % 3]);
            m.ram.set_w(
                t + 74,
                [
                    0, 1, 2, 6, 7, 15, 16, 23, 24, 31, 32, 47, 48, 63, 32767, 32768, 65535,
                ][case % 17],
            );
            m.ram.set_b(t + 78, [0, 1, 2, 127, 128, 255][case / 7 % 6]);
            m.ram.set_l(t + 124, 0x405d00);
            m.ram.set_b(0x405d00, [0, 1, 2][case / 3 % 3]);
            for i in 1..6 {
                m.ram.set_b(0x405d00 + i, rng.bits() as u8);
            }
            for (i, a) in players.into_iter().enumerate() {
                m.ram.set_l(
                    0x406e78 + i as u32 * 4,
                    if (case / (i + 1)) % 5 == 0 { 0 } else { a },
                );
                m.ram.set_w(
                    a + 32,
                    m.ram
                        .w(t + 32)
                        .wrapping_add_signed([-9, -8, -7, 0, 7, 8][(case + i) % 6]),
                );
                m.ram.set_w(
                    a + 36,
                    m.ram
                        .w(t + 36)
                        .wrapping_add_signed([-9, -8, 0, 7, 8][(case / 2 + i) % 5]),
                );
                m.ram.set_w(a + 96, rng.bits() as u16);
            }
            let sequence = matches!(native.address, 0xb9f62 | 0xba152 | 0xba32e);
            if native.address == 0xb9fec || sequence {
                for _ in 0..case % 3 {
                    tasks::spawn(&mut m.ram, t, 3).unwrap();
                }
            }
            let mut fault = false;
            if native.address == 0xb9b32 && case >= 288 {
                m.ram.set_w(0x406ee2, 0);
                m.ram.set_l(0x406e78, players[0]);
                m.ram.set_w(players[0] + 32, m.ram.w(t + 32));
                m.ram.set_w(players[0] + 36, m.ram.w(t + 36));
                let free = ((case - 288) % 11) as u16;
                fault = (3..10).contains(&free);
                while m.ram.w(ncv2_core::system::global(856)) < 127 - free {
                    tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
                }
            }
            if sequence && case >= 182 {
                m.ram.set_b(t + 78, 1);
                m.ram.set_b(0x405d00, 0);
                let free = ((case - 182) % 5) as u16;
                while m.ram.w(ncv2_core::system::global(856)) < 127 - free {
                    tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
                }
            }
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            let regs = Registers {
                d: m.residue.d,
                a: [0, 0, 0, 0, 0, t, 0x400800],
                ..Default::default()
            };
            if native.address == 0xb9b32 || std::env::var_os("NCV2_HIGH_COVERAGE").is_some() {
                m.ram.set_l(regs.sp, ncv2_oracle::SENTINEL);
                let mut board = ncv2_oracle::Board::new(&roms.maincpu);
                board.ram.copy_from_slice(m.ram.image());
                board.vdp = m.vdp.clone();
                board.eeprom.copy_from_slice(&m.eeprom[..]);
                board.trace_pcs = std::env::var_os("NCV2_HIGH_COVERAGE").is_some();
                let stops = if fault { vec![0x8426a] } else { vec![] };
                let out = board.run_until(native.address, regs, &stops).unwrap();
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
                assert_eq!(m.halt, fault.then_some(Halt::CpuFault { address: 0x8426a }));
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
            } else {
                let expected = oracle.simulate(&m, native.address, regs);
                (native.run)(&mut m, &p, t);
                let mut reference = m.clone();
                reference.ram.image_mut().copy_from_slice(&expected.ram);
                reference.vdp = expected.vdp;
                let diffs = machine_differences(&m, &reference, 16);
                assert!(
                    diffs.is_empty(),
                    "{:x} case {case}: {diffs:?}",
                    native.address
                );
                for reg in 1..8 {
                    assert_eq!(
                        m.residue.d[reg], expected.registers.d[reg],
                        "{:x} case {case} D{reg}",
                        native.address
                    );
                }
                assert!(m.halt.is_none());
            }
        }
    }
}
