//! Differential coverage for the two-player scene reached by gameplay soak.
//! No ROM bytes or private crash data are embedded.
use ncv2_core::system::{Complete, PartialTasks, Tasks, global, tasks};
use ncv2_testkit::{OracleTasks, Rng, machine_differences, random_machine};
use pacman_arrangement::{Game, versus};

#[test]
fn versus_handlers_match_original() {
    let Some(roms) = ncv2_testkit::roms() else {
        return;
    };
    let game = Game::new(&roms).unwrap();
    let mask = game.read_anywhere();
    let mut native = Complete(game);
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x987d2);
    let mut entries: Vec<_> = versus::HANDLERS
        .iter()
        .chain(versus::actor::HANDLERS)
        .map(|h| h.address)
        .collect();
    entries.extend([
        0x9875c, 0xaf6d8, 0x93538, 0x93592, 0x8940e, 0x93cbe, 0xb50f8, 0x87cd0, 0x87d18, 0x87d42,
        0x87d80, 0xb50a0, 0xb50be, 0xb50dc,
    ]);
    for entry in entries {
        for case in 0..96 {
            let mut m = random_machine(&mut rng, 0);
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let root = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(
                &mut m.ram,
                tasks::BLOCKS,
                if entry >= 0x99458 { 3 } else { 2 },
            )
            .unwrap();
            let first = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            let second = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            if case % 3 == 0 && entry != 0xaf6d8 {
                tasks::spawn(&mut m.ram, t, 3).unwrap();
            }
            m.ram.set_l(t + 28, entry);
            m.ram.set_l(t + 32, 0x9875c);
            m.ram.set_l(t + 42, if case % 5 == 0 { 0 } else { first });
            m.ram.set_w(t + 40, [0, 1, 2, 16][case % 4]);
            m.ram.set_w(t + 60, ((case / 4) % 2) as u16);
            m.ram.set_l(0x406e6c, root);
            m.ram.set_l(0x406e70, first);
            m.ram.set_l(0x406e74, second);
            m.ram.set_l(0x406b62, 0xa73d2);
            m.ram.set_l(0x406ec4, 0x408100);
            for i in 0..7 {
                m.ram.set_w(0x408100 + 2 * i, 0);
            }
            m.ram.set_w(0x408028, (case % 2) as u16);
            m.ram.set_w(0x408078, 0);
            m.ram.set_w(0x406ee4, [1, 2, 22, 23][case % 4]);
            m.ram.set_w(0x406f32, (case % 2) as u16);
            m.ram.set_w(0x406eec, 257);
            m.ram.set_w(0x406ee2, [65535, 0, 16, 8][case % 4]);
            m.ram.set_l(0x406ea4, if case % 2 == 0 { 0 } else { first });
            m.ram.set_w(global(182), (case % 2) as u16);
            m.ram.set_w(global(240), ((case / 2) % 2) as u16);
            m.ram.set_b(global(195), ((case / 7) % 4) as u8);
            m.ram.set_b(global(37), if case % 4 == 0 { 16 } else { 0 });
            m.ram.set_b(global(39), if case % 5 == 0 { 16 } else { 0 });
            m.ram.set_l(0x4004fc, if case % 2 == 0 { 0 } else { 256 });
            for player in 0..2u32 {
                m.ram.set_l(
                    0x406f0a + player * 4,
                    if entry == 0x98ece {
                        [0, 0x123456, 0x99999999, 0x9001][(case + player as usize) % 4]
                    } else {
                        [0, 123456, 999, 100000][(case + player as usize) % 4]
                    },
                );
                m.ram.set_w(
                    0x406f12 + player * 2,
                    [0, 1, 9, 10, 99, 100, 999][(case + player as usize) % 7],
                );
                m.ram.set_w(
                    0x406f16 + player * 2,
                    [0, 1, 9, 10, 99, 100, 999][(case + player as usize) % 7],
                );
                m.ram.set_w(
                    0x406f2a + player * 2,
                    [0, 1, 9, 10, 11, 99][(case + player as usize) % 6],
                );
            }
            m.ram.set_w(t + 126, [0, 1, 2, 32768, 65535][case % 5]);
            m.ram.set_w(t + 120, [0, 1, 10, 99, 100, 999][case % 6]);
            m.ram.set_w(t + 122, (case % 2) as u16);
            m.ram.set_w(t + 124, [0, 1, 9, 100, 1000][case % 5]);
            m.ram.set_w(global(64), [264, 516, 528, 600][case % 4]);
            match entry {
                0x987d2 => {
                    m.ram.set_w(t + 40, if case % 3 == 0 { 2 } else { 1 });
                }
                0x98a20 => {
                    m.ram
                        .set_l(t + 120, if case % 3 == 0 { 0 } else { 0x7c7c7c7c });
                }
                0x98b8a | 0x98bdc => {
                    m.ram
                        .set_w(t + 120, [-128i16, 0, 64, 384, 832][case % 5] as u16);
                }
                0x98fae => {
                    m.ram
                        .set_w(0x406f12, if case % 3 == 0 { 0 } else { 0x0f0f });
                }
                0x991aa => {
                    m.ram
                        .set_w(t + 120, [0, 149, 150, 151, 152, 240, 32768][case % 7]);
                }
                0x99294 => {
                    m.ram.set_w(t + 120, (case % 64) as u16);
                }
                0x99368 => {
                    m.ram.set_l(t + 32, 0x99294);
                }
                0x99458 => {
                    m.ram.set_w(t + 32, [100, 124, 200][case % 3]);
                    m.ram.set_w(t + 36, [-300i16, -254, -32][case % 3] as u16);
                    m.ram.set_w(t + 60, [0, 2, 512][case % 3]);
                    m.ram.set_w(t + 62, [0, 1, 1536][(case / 3) % 3]);
                }
                0x994ec | 0x99508 | 0x99566 | 0x995fc => {
                    m.ram.set_w(t + 32, 124);
                    m.ram.set_w(t + 74, [0, 9, 10, 37, 38, 47][case % 6]);
                    m.ram.set_l(t + 120, 0x99690 + ((case % 9) * 2) as u32);
                    m.ram
                        .set_w(0x406f16, if case % 4 != 0 { 0xf0f0 } else { 0 });
                    if case % 3 == 0 {
                        m.ram.set_l(0x406f0a, m.ram.l(0x406f0e));
                    }
                }
                0x99948 => {
                    m.ram.set_w(t + 74, (case % 48) as u16);
                }
                0x99968 | 0x999ec => {
                    m.ram.set_w(t + 74, ((case % 8) * 2) as u16);
                    m.ram
                        .set_w(0x406f18, [0, 0x1000, 0x2000, 0x3000][(case / 8) % 4]);
                }
                0x87cd0 => {
                    m.ram
                        .set_w(t + 74, [0, 1, 2, 42, 43, 44, 1500, 32768, 65535][case % 9]);
                }
                0x87d18 => {
                    m.ram.set_b(t + 79, [0, 7, 127, 255][case % 4]);
                }
                0x87d80 => {
                    m.ram.set_w(t + 74, [0, 1, 2, 32768, 65535][case % 5]);
                    m.ram.set_w(t + 76, [0, 1, 2, 32768, 65535][(case / 5) % 5]);
                    m.ram.set_l(t + 120, 0x87dee + (case % 64) as u32 * 2);
                    m.ram.set_l(t + 124, 0x8806e + (case % 64) as u32 * 2);
                    m.ram.set_b(t + 79, (case % 16) as u8);
                }
                0x8940e => {
                    m.ram
                        .set_w(t + 20, [0, 4, 8, 12, 16, 32, 36, 40, 44][case % 9]);
                    m.ram.set_w(0x406f94, ((case / 4) % 2) as u16);
                    m.ram.set_w(t + 44, if case % 3 == 0 { 2 } else { 1 });
                }
                0xb50a0 | 0xb50be | 0xb50dc => {
                    m.ram.set_w(
                        t + 36,
                        [
                            -32768i16, 32767, -352, -343, -291, -290, -289, -288, -275, -274, -273,
                            -272, -271, 0,
                        ][case % 14] as u16,
                    );
                }
                0xaf6d8 => {
                    m.ram.set_w(
                        t + 36,
                        [-32768i16, -32764, -311, -310, -306, -305, -304, 0, 32767][case % 9]
                            as u16,
                    );
                }
                _ => {}
            }
            m.ram.set_b(t + 78, [0, 1, 2, 16, 128, 255][case % 6]);
            if entry == 0x87d80 {
                m.ram.set_b(t + 78, (case % 16) as u8);
            }
            if matches!(
                entry,
                0x98fae | 0x98a20 | 0x99458 | 0x994ec | 0x99508 | 0x99566 | 0x995fc
            ) {
                m.ram
                    .set_w(tasks::vars::LIVE, tasks::MAX_LIVE - (case % 7) as u16);
            }
            if entry == 0x987d2 {
                m.ram
                    .set_w(tasks::vars::LIVE, tasks::MAX_LIVE - 1 - (case % 7) as u16);
            }
            oracle.registers.d = m.residue.d;
            oracle.registers.a[..7].copy_from_slice(&m.residue.a);
            let regs = oracle.handler_registers(&m, entry, t);
            let mut expected = m.clone();
            oracle.run_handler(&mut expected, entry, t);
            let mut ours = m.clone();
            native.run(&mut ours, entry, t);
            let diffs = machine_differences(&ours, &expected, 20);
            assert!(diffs.is_empty(), "{entry:x} case={case}: {diffs:?}");
            let wrong = ours
                .residue
                .differing(&ncv2_testkit::residue_of(&oracle.registers), &mask);
            assert!(
                wrong.is_empty(),
                "{entry:x} case={case}: registers {wrong:x?}"
            );
            if let Some(path) = std::env::var_os("NCV2_VERSUS_COVERAGE") {
                use std::io::Write;
                let mut board = ncv2_oracle::Board::new(&roms.maincpu);
                board.ram.copy_from_slice(m.ram.image());
                board.vdp = m.vdp.clone();
                board.eeprom.copy_from_slice(&m.eeprom[..]);
                board.acks = ncv2_testkit::SUB_ACKS.to_vec();
                board.trace_pcs = true;
                let result = board.call(entry, regs).unwrap();
                assert!(result.faults.is_empty());
                let text: String = board.visited.iter().map(|pc| format!("{pc:x}\n")).collect();
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .unwrap()
                    .write_all(text.as_bytes())
                    .unwrap();
            }
        }
    }
}
