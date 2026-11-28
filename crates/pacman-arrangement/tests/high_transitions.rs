//! Generated oracle cases for the paired transitions at 0xb027a..0xb101a.
use ncv2_core::system::{Halt, tasks};
use ncv2_oracle::Registers;
use ncv2_testkit::{Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{high_transitions::HANDLERS, program::Program};

#[test]
fn paired_transitions_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xb027a);
    let passable = (1..=255u8)
        .find(|tile| p.b(0xb101c + u32::from(tile >> 3)) != 0)
        .unwrap();
    let blocked = (1..=255u8)
        .find(|tile| p.b(0xb101c + u32::from(tile >> 3)) == 0)
        .unwrap();
    for native in HANDLERS {
        for case in 0..400 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            m.ram.set_l(t + 28, native.address);
            m.ram
                .set_w(0x406ee2, if case < 4 { [8, 12, 0, 4][case] } else { 0 });
            let kind = [0, 4, 8, 12, 16, 32, 36, 40, 44][case / 4 % 9];
            let state = if kind >= 32 && case % 7 == 0 {
                0x80 + (case % 2) as u8
            } else {
                (case % 4) as u8
            };
            m.ram.set_w(t + 20, kind);
            m.ram.set_b(t + 54, state);
            // Keep the saved state valid, while exercising both conversion
            // directions and the no-conversion path in the existing helper.
            m.ram.set_b(t + 95, if case % 5 == 0 { 1 } else { state });
            m.ram.set_w(0x406f90, if case % 3 == 0 { 0 } else { 120 });
            m.ram.set_l(0x406b62, 0x405c00);
            for i in 0..8 {
                m.ram.set_b(0x405c00 + i, (rng.bits() & 255) as u8);
            }
            m.ram.set_w(t + 44, (case / 3 % 4) as u16);
            m.ram.set_w(
                t + 46,
                [0, 1, 11, 12, 96, 128, 144, 192, 207, 224, 231][case / 5 % 11],
            );
            m.ram.set_b(
                t + 103,
                [0, 1, 2, 3, 7, 12, 16, 127, 128, 255][case / 7 % 10],
            );
            m.ram
                .set_w(t + 122, [0, 1, 2, 32767, 32768, 65535][case / 11 % 6]);
            m.ram.set_w(t + 32, 100);
            m.ram.set_w(t + 34, rng.bits() as u16);
            m.ram.set_w(t + 36, (-120i16) as u16);
            m.ram.set_w(t + 38, rng.bits() as u16);
            m.ram.set_w(t + 40, rng.bits() as u16);
            m.ram.set_w(
                t + 42,
                [8, 24, 26, 32, 64, 0, 32767, 32768, 65535][case / 9 % 9],
            );
            m.ram.set_w(
                t + 58,
                [0, 383, 384, 385, 512, 32767, 32768, 65535][case % 8],
            );
            let near = case % 3 == 0;
            m.ram.set_w(
                t + 66,
                if near {
                    100u16.wrapping_add_signed([-4, -3, -2, 0, 1, 2, 3][case / 3 % 7])
                } else {
                    150
                },
            );
            m.ram.set_w(
                t + 68,
                if near {
                    (-120i16) as u16
                } else {
                    (-160i16) as u16
                },
            );
            m.ram.set_w(
                t + 72,
                [0, 1, 2, 3, 5, 15, 16, 17, 32, 32767, 32768, 65535][case % 12],
            );
            m.ram.set_w(
                t + 74,
                if near {
                    0
                } else {
                    [1, 3, 5, 16, 256, 448, 32767, 32768, 65535][case / 2 % 9]
                },
            );
            m.ram.set_w(
                t + 76,
                [1, 2, 3, 7, 128, 256, 32767, 32768, 65535][case / 5 % 9],
            );
            m.ram.set_b(
                t + 78,
                [0, 1, 6, 7, 30, 31, 32, 62, 63, 64, 127, 255][case / 4 % 12],
            );
            let (vy, vx) = pacman_arrangement::round_banner::vector(
                &p,
                [0, 1, 16383, 16384, 32767, 32768, 49152, 65535][case % 8],
            );
            m.ram.set_w(t + 80, vy);
            m.ram.set_w(t + 82, vx);
            m.ram.set_l(
                t + 124,
                [
                    0x00008000, 0x00010000, 0x00018000, 0xffff0001, 0x7fffffff, 0x80000000,
                ][case / 7 % 6],
            );
            let travel = matches!(native.address, 0xb02f2 | 0xb0a76);
            if travel {
                m.ram
                    .set_w(t + 120, [0, 1, 31, 32, 32767, 32768, 65535][case / 2 % 7]);
            } else {
                let stream = 0x405d00;
                m.ram.set_l(t + 120, stream);
                m.ram.set_b(stream, [0, 1, 2, 3, 14, 255][case / 3 % 6]);
                m.ram.set_b(
                    stream + 1,
                    [0, 1, 7, 12, 16, 96, 128, 192, 224][case / 4 % 9],
                );
                m.ram.set_b(stream + 2, (rng.bits() & 255) as u8);
                m.ram
                    .set_b(stream + 3, [0, 1, 2, 127, 128, 255][case / 9 % 6]);
            }
            let zero_divisor = travel && (376..384).contains(&case);
            if zero_divisor {
                m.ram.set_w(t + 76, 0);
                m.ram.set_w(t + 74, 0);
                m.ram.set_w(t + 66, 200);
                m.ram.set_w(t + 68, 200);
            }
            // A bounded generated map reaches both immediate search exits,
            // expansion to either side, and the exhausted-search fallback.
            for a in 0x407000..0x407c00 {
                m.ram.set_b(a, passable);
            }
            let index = (m.ram.w(t + 66) >> 3)
                .wrapping_add((m.ram.w(t + 68).wrapping_neg() & !7).wrapping_mul(4));
            let centre = 0x407012u32.wrapping_add_signed(i32::from(index as i16));
            for radius in 0..3i32 {
                for side in [-1, 1] {
                    for delta in [0, 32, -32] {
                        let tile = match case % 7 {
                            0 => 0,
                            1 => blocked,
                            2 if side < 0 && radius == 1 => 0,
                            3 if side > 0 && radius == 1 => blocked,
                            4 if side < 0 && radius == 2 => 0,
                            5 => [0, blocked, passable][(delta + 32) as usize % 3],
                            _ => passable,
                        };
                        m.ram
                            .set_b(centre.wrapping_add_signed(side * radius + delta), tile);
                    }
                }
            }
            if case >= 384 {
                m.ram.set_w(t + 20, 36);
                m.ram.set_w(t + 44, 2);
                m.ram.set_b(t + 54, if travel { 128 } else { 0 });
                m.ram.set_b(t + 95, if travel { 128 } else { 0 });
                m.ram.set_w(t + 74, 0);
                m.ram.set_w(t + 66, 100);
                m.ram.set_w(t + 68, (-120i16) as u16);
                m.ram.set_b(t + 103, 1);
                if !travel {
                    m.ram.set_l(t + 120, 0x405d00);
                    m.ram.set_b(0x405d00, 255);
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
            let fault_pc = if native.address == 0xb02f2 {
                0xb03d2
            } else {
                0xb0b5e
            };
            let stops = if zero_divisor { vec![fault_pc] } else { vec![] };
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
                zero_divisor.then_some(Halt::CpuFault { address: fault_pc })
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
