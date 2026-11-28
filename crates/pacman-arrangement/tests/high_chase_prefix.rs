//! Generated oracle comparisons for the bouncing actor and burst family.
use ncv2_core::system::tasks;
use ncv2_oracle::Registers;
use ncv2_testkit::{Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{high_chase::HANDLERS, program::Program};
#[test]
fn accelerating_and_shaking_actors_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xb7f36);
    for native in HANDLERS
        .iter()
        .filter(|n| matches!(n.address, 0xb7e42 | 0xb7e80 | 0xb8a3c | 0xb8a58))
    {
        let count = 256;
        for case in 0..count {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let controller = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, controller, 3).unwrap();
            let players = [
                tasks::spawn(&mut m.ram, controller, 3).unwrap(),
                tasks::spawn(&mut m.ram, controller, 3).unwrap(),
            ];
            m.ram.set_l(t + 28, native.address);
            m.ram.set_l(t + 116, controller);
            m.ram.set_l(controller + 50, 0);
            m.ram.set_l(controller + 58, 0);
            m.ram.set_l(controller + 64, 0x00999999);
            m.ram.set_w(0x4008b6, if case % 3 == 0 { 1 } else { 0 });
            m.ram.set_w(0x406ee4, 3);
            for a in 0x407012..0x407c00 {
                m.ram.set_b(a, 1);
            }
            let phase = if case < 4 { [8, 12, 0, 20][case] } else { 0 };
            m.ram.set_w(0x406ee2, phase);
            m.ram.set_w(0x407a48, [0, 1, 2, 3, 4][case % 5]);
            let frame = [0, 1, 3, 7, 8, 13, 16, 23, 29, 31, 0xffff][case / 3 % 11];
            m.ram.set_w(0x406e66, frame);
            m.ram.set_w(0x406eee, rng.bits() as u16);
            m.ram.set_w(0x400cb2, rng.bits() as u16);
            m.ram.set_b(0x4008c3, (case % 4) as u8);
            m.ram.set_w(0x408052, if case % 5 == 0 { 1 } else { 0 });
            m.ram.set_l(0x406b62, 0x405c00);
            for i in 0..8 {
                m.ram.set_b(0x405c00 + i, rng.bits() as u8);
            }
            m.ram.set_b(0x406b0f, [128, 254, 255][case % 3]);
            m.ram.set_w(
                t + 32,
                [
                    40, 41, 44, 108, 120, 123, 124, 127, 128, 139, 140, 204, 207, 208,
                ][case % 14],
            );
            m.ram.set_w(
                t + 36,
                [
                    -272i16, -271, -269, -184, -168, -128, -73, -72, -70, -69, 16,
                ][case / 2 % 11] as u16,
            );
            m.ram.set_w(t + 34, rng.bits() as u16);
            m.ram.set_w(t + 38, rng.bits() as u16);
            m.ram.set_w(
                t + 58,
                [
                    0, 1, 32, 64, 119, 128, 256, 694, 704, 705, 32767, 32768, 65535,
                ][case / 3 % 13],
            );
            m.ram.set_w(
                t + 46,
                [63, 64, 72, 73, 74, 244, 245, 246, 32767, 65535][case / 5 % 10],
            );
            m.ram.set_w(t + 48, 128);
            m.ram.set_w(t + 52, [0, 1, 65535][case % 3]);
            m.ram.set_b(t + 78, [0, 1, 2, 127, 128, 255][case / 7 % 6]);
            m.ram.set_b(t + 79, [0, 1, 2, 127, 128, 255][case / 11 % 6]);
            m.ram
                .set_w(t + 74, [0, 1, 2, 90, 32767, 32768, 65535][case / 9 % 7]);
            m.ram
                .set_w(t + 76, [0, 1, 2, 300, 32767, 32768, 65535][case / 13 % 7]);
            m.ram.set_w(t + 124, rng.bits() as u16);
            let (vy, vx) = pacman_arrangement::round_banner::vector(
                &p,
                [0, 8192, 16384, 24576, 32768, 40960, 49152, 57344][case % 8],
            );
            m.ram.set_w(t + 80, vy);
            m.ram.set_w(t + 82, vx);
            for (i, a) in players.into_iter().enumerate() {
                m.ram.set_l(
                    0x406e78 + i as u32 * 4,
                    if (case / (i + 1)) % 4 == 0 { 0 } else { a },
                );
                m.ram.set_w(
                    a + 32,
                    m.ram
                        .w(t + 32)
                        .wrapping_add_signed([-23, -22, -1, 0, 1, 22, 23, 60][(case + i) % 8]),
                );
                m.ram.set_w(
                    a + 36,
                    m.ram
                        .w(t + 36)
                        .wrapping_add_signed([-10, -9, 0, 16, 17, 64][(case / 2 + i) % 6]),
                );
                m.ram
                    .set_b(a + 55, [0, 1, 2, 127, 128, 255][(case / 3 + i) % 6]);
                m.ram.set_w(a + 96, if case % 3 == 0 { 60 } else { 0 });
                m.ram.set_l(a + 28, 0x90b4e);
                m.ram.set_w(a + 48, 10);
            }
            if native.address == 0xb7e80 {
                m.ram.set_w(t + 46, [64, 65, 66, 72, 73, 74][case % 6]);
                m.ram.set_w(t + 76, [1, 2, 3, 6][case / 3 % 4]);
                m.ram.set_w(t + 74, if case % 2 == 0 { 1 } else { 2 });
                m.ram.set_b(t + 78, if case % 3 == 0 { 1 } else { 2 });
            }
            if native.address == 0xb8a58 {
                m.ram.set_w(
                    t + 74,
                    [0, 1, 2, 3, 4, 8, 13, 16, 29, 32, 32767, 32768, 65535][case % 13],
                );
                m.ram.set_l(t + 112, 0xb7b4a);
            }
            if case >= 224 {
                while m.ram.w(ncv2_core::system::global(856)) < 127 {
                    tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
                }
            }
            if native.address == 0xb7e80 && (208..216).contains(&case) {
                m.ram.set_w(t + 46, 65);
                m.ram.set_w(t + 74, 1);
                m.ram.set_w(t + 76, if case % 3 == 0 { 3 } else { 2 });
                m.ram.set_b(t + 78, 2);
                m.ram.set_w(0x406ee2, 0);
                m.ram.set_w(0x407a48, 2);
            }
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            let regs = Registers {
                d: m.residue.d,
                a: [0, 0, 0, 0, 0, t, 0x400800],
                ..Default::default()
            };
            m.ram.set_l(regs.sp, ncv2_oracle::SENTINEL);
            let mut board = ncv2_oracle::Board::new(&roms.maincpu);
            board.ram.copy_from_slice(m.ram.image());
            board.vdp = m.vdp.clone();
            board.eeprom.copy_from_slice(&m.eeprom[..]);
            board.trace_pcs = std::env::var_os("NCV2_HIGH_COVERAGE").is_some();
            let stops = vec![];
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
