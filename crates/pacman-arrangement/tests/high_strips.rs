//! Generated oracle cases for the strip-drawing and rise/departure family.
use ncv2_core::system::tasks;
use ncv2_oracle::Registers;
use ncv2_testkit::{OracleTasks, Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{high_strips::HANDLERS, program::Program};
#[test]
fn strip_objects_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb3658);
    for native in HANDLERS {
        for case in 0..192 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            if case % 5 == 0 {
                tasks::spawn(&mut m.ram, t, 3).unwrap();
            }
            m.ram.set_l(t + 28, native.address);
            // These exits run during the ending; phase 20 suppresses the
            // ordinary ghost pickup/collision scan in the shared renderer.
            m.ram.set_w(0x406ee2, 20);
            m.ram.set_l(0x406b62, 0x405e00);
            m.ram.set_l(0x406e78, 0);
            m.ram.set_l(0x406e7c, 0);

            m.ram.set_w(t + 20, ((case % 5) * 4) as u16);
            m.ram.set_w(
                t + 32,
                [
                    0, 1, 2, 100, 239, 240, 247, 248, 255, 271, 272, 273, 32767, 32768, 65535,
                ][case % 15],
            );
            m.ram.set_w(t + 34, rng.bits() as u16);
            m.ram.set_w(t + 36, (-120i16) as u16);
            m.ram.set_w(t + 38, rng.bits() as u16);
            let speed = [0, 1, 128, 256, (-256i16) as u16, 32767, 32768, 65535][case / 3 % 8];
            m.ram.set_w(t + 58, speed);
            let next_y = (m
                .ram
                .l(t + 32)
                .wrapping_add((i32::from(speed as i16) as u32) << 8)
                >> 16) as u16;
            let row = 31u16.wrapping_sub(next_y >> 3);
            m.ram.set_w(
                t + 66,
                row.wrapping_add_signed([-2, -1, 0, 1][case / 5 % 4]),
            );
            m.ram
                .set_w(t + 68, [0, 31, 32, 63, 255, 65535][case / 7 % 6]);
            m.ram
                .set_w(t + 80, [0, 1, 255, 256, 511, 65535][case / 9 % 6]);
            m.ram.set_w(
                t + 124,
                [0, 1, (-120i16) as u16, 32767, 32768, 65535][case / 11 % 6],
            );
            m.ram.set_b(t + 89, if case % 4 == 0 { 1 } else { 0 });
            m.ram.set_w(t + 92, if case % 3 == 0 { 16 } else { 0 });
            m.ram.set_l(t + 120, 0x405c00);
            m.ram
                .set_b(0x405c00, [0, 1, 156, 188, 191, 255][case / 2 % 6]);
            m.ram.set_b(t + 54, 2);
            m.ram.set_w(t + 56, 4);
            m.ram.set_b(t + 64, (case % 4) as u8);
            m.ram.set_b(t + 65, (case % 4) as u8);
            m.ram.set_b(t + 78, [0, 1, 2, 127, 128, 255][case / 13 % 6]);
            m.ram.set_w(t + 46, 0);
            if case >= 184 {
                while m.ram.w(ncv2_core::system::global(856)) < 127 {
                    tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
                }
            }
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | [0, 4, 8, 12][case / 4 % 4];
            let regs = Registers {
                d: m.residue.d,
                a: [0, 0, 0, 0, 0, t, 0x400800],
                ..Default::default()
            };
            if std::env::var_os("NCV2_HIGH_COVERAGE").is_some() {
                let mut board = ncv2_oracle::Board::new(&roms.maincpu);
                board.ram.copy_from_slice(m.ram.image());
                board.vdp = m.vdp.clone();
                board.trace_pcs = true;
                let out = board.call(native.address, regs).unwrap();
                assert!(out.faults.is_empty());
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
            for reg in [1, 3, 4, 5, 6, 7] {
                assert_eq!(
                    m.residue.d[reg], expected.registers.d[reg],
                    "{:x} case {case} D{reg}",
                    native.address
                );
            }
        }
    }
}
