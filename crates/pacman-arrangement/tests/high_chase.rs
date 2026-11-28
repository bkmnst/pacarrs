//! Generated oracle comparisons for the bouncing actor and burst family.
use ncv2_core::system::{Halt, tasks};
use ncv2_oracle::Registers;
use ncv2_testkit::{Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{high_chase::HANDLERS, program::Program};
#[test]
fn bouncing_actor_and_burst_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xb7f36);
    let shape_end = (0..32).step_by(4).find(|i| p.b(0xb890e + i) == 0).unwrap();
    for native in HANDLERS {
        let count = if matches!(native.address, 0xb7f36 | 0xb8398 | 0xb7b4a) {
            328
        } else {
            96
        };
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
            if native.address == 0xb8924 {
                m.ram
                    .set_w(t + 76, ((case as u32 / 3) % (shape_end / 4 + 1) * 4) as u16);
                m.ram.set_w(t + 74, (case % 8) as u16);
            }
            if native.address == 0xb89ae {
                m.ram.set_l(t + 120, 0x405d00);
                m.ram
                    .set_w(0x405d00, [0, 3000, 3001, 5000, 5001, 65535][case % 6]);
                m.ram
                    .set_w(0x405d02, [0, 2048, 2049, 32768, 65535][case / 3 % 5]);
            }
            if native.address == 0xb885c {
                for _ in 0..case % 4 {
                    tasks::spawn(&mut m.ram, t, 3).unwrap();
                }
            }
            if native.address == 0xb8398 && case >= 256 {
                m.ram.set_w(t + 74, if case % 2 == 0 { 1 } else { 2 });
                m.ram.set_w(t + 76, 1);
                let spare = ((case - 256) % 36) as u16;
                while m.ram.w(ncv2_core::system::global(856)) < 127 - spare {
                    tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
                }
            }
            let marker_fault = native.address == 0xb7f36 && (304..312).contains(&case);
            let marker_loop = native.address == 0xb7f36 && (312..320).contains(&case);
            if marker_fault || marker_loop {
                m.ram.set_w(0x406ee2, 0);
                m.ram.set_w(0x407a48, 3);
            }
            if marker_fault {
                while m.ram.w(ncv2_core::system::global(856)) < 127 {
                    tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
                }
            }
            if marker_loop {
                let frame = m.ram.w(0x406eee);
                let mut col = frame & 31;
                if col > 25 {
                    col -= 18;
                }
                for i in 0..32 {
                    m.ram.set_b(0x407012 + u32::from((col + 9) * 32 + i), 0);
                }
            }
            if native.address == 0xb7f36 {
                match case {
                    320 => {
                        let zero_weight =
                            (0..32).step_by(2).find(|i| p.w(0xb81e6 + i) == 0).unwrap();
                        m.ram.set_w(0x406ee2, 0);
                        m.ram.set_w(0x407a48, 2);
                        m.ram.set_w(0x406eee, zero_weight as u16);
                        m.ram.set_l(0x406e78, 0);
                        m.ram.set_l(0x406e7c, 0);
                        m.ram.set_w(t + 32, 40);
                        m.ram.set_w(t + 36, (-128i16) as u16);
                        m.ram.set_w(t + 58, 0);
                        m.ram.set_w(t + 80, 1024);
                        m.ram.set_w(t + 82, 0);
                    }
                    321 => {
                        m.ram.set_w(0x406ee2, 0);
                        m.ram.set_w(0x407a48, 3);
                        let f = m.ram.w(0x406eee);
                        let mut col = f & 31;
                        if col > 25 {
                            col -= 18;
                        }
                        for i in 0..2 {
                            m.ram.set_b(
                                0x407012
                                    + u32::from((col + 9) * 32 + (((f >> 8) & 31) + i * 3) % 32),
                                0,
                            );
                        }
                    }
                    322 => {
                        m.ram.set_w(0x406ee2, 0);
                        m.ram.set_w(0x407a48, 1);
                        m.ram.set_w(0x4004fc, 0);
                        m.ram.set_w(0x4004fe, 0);
                    }
                    323 => {
                        m.ram.set_w(0x406ee2, 12);
                        m.ram.set_w(t + 36, (-362i16) as u16);
                    }
                    _ => {}
                }
            }
            if native.address == 0xb7b4a {
                m.ram.set_w(t + 56, ((case / 7 % 4) * 2) as u16);
                m.ram.set_w(0x406eec, if case % 2 == 0 { 257 } else { 0 });
                m.ram.set_w(
                    0x407a4a,
                    m.ram
                        .w(0x407a48)
                        .wrapping_add_signed([-1, 0, 1, 2, 15, 37, 38][case / 3 % 7]),
                );
                m.ram
                    .set_b(t + 79, [0, 63, 64, 73, 74, 127, 128, 255][case % 8]);
                m.ram.set_b(t + 90, (case % 4 * 2) as u8);
                m.ram
                    .set_b(t + 91, [0, 1, 2, 3, 4, 127, 128, 255][case / 5 % 8]);
                if case == 327 {
                    m.ram.set_w(0x407a48, 2);
                    m.ram.set_w(0x406ee2, 0);
                    m.ram.set_w(t + 74, 0);
                    m.ram.set_l(0x406e78, 0);
                    m.ram.set_l(0x406e7c, 0);
                    let angle = pacman_arrangement::round_banner::angle(
                        &p,
                        124u16.wrapping_sub(m.ram.w(t + 32)),
                        (-128i16 as u16).wrapping_sub(m.ram.w(t + 36)),
                    );
                    m.ram.set_w(t + 124, angle);
                }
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
            let stops = if marker_fault {
                vec![0x8426a]
            } else if marker_loop {
                vec![0xb9a7e]
            } else {
                vec![]
            };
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
            assert_eq!(
                m.halt,
                if marker_fault {
                    Some(Halt::CpuFault { address: 0x8426a })
                } else if marker_loop {
                    Some(Halt::DiagnosticLoop { address: 0xb9a7e })
                } else {
                    None
                }
            );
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
