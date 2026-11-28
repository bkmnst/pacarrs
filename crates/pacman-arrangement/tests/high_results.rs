//! Ending result headers, count animations and packed-decimal awards.
use ncv2_core::system::tasks;
use ncv2_oracle::Registers;
use ncv2_testkit::{OracleTasks, Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{high_results::HANDLERS, program::Program};
#[test]
fn result_rows_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb536e);
    for native in HANDLERS {
        for case in 0..192 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let owner = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, owner, 3).unwrap();
            m.ram.set_l(t + 28, native.address);
            m.ram.set_l(t + 120, owner);
            m.ram.set_w(t + 46, [256, 512, 1024][case % 3]);
            m.ram.set_b(t + 54, (case % 2) as u8);
            m.ram
                .set_w(t + 66, [0, 1, 16, 27, 28, 31, 32, 255, 65535][case / 3 % 9]);
            m.ram
                .set_w(t + 68, [0, 1, 16, 31, 32, 63, 255, 65535][case / 5 % 8]);
            m.ram
                .set_w(t + 74, [0, 1, 2, 9, 10, 999, 32767, 32768, 65535][case % 9]);
            m.ram.set_w(
                t + 76,
                [0, 1, 2, 9, 10, 99, 100, 999, 1000, 65535][case / 7 % 10],
            );
            m.ram.set_b(t + 78, [0, 1, 2, 127, 128, 255][case / 11 % 6]);
            m.ram.set_w(0x406ee2, 20);
            m.ram.set_w(0x406eec, if case % 3 == 0 { 257 } else { 0 });
            m.ram.set_b(0x4008c3, (case % 4) as u8);
            m.ram.set_w(0x4008b6, if case % 5 == 0 { 1 } else { 0 });
            m.ram
                .set_l(owner + 50, [0, 1, 0x99, 0x123456, 0x09999998][case / 3 % 5]);
            m.ram.set_l(owner + 58, 0);
            m.ram.set_w(owner + 62, 0);
            m.ram
                .set_w(owner + 76, [0, 1, 2, 32767, 32768, 65535][case / 5 % 6]);
            m.ram.set_w(owner + 78, [0, 1, 2, 8, 9][case / 7 % 5]);
            m.ram.set_w(
                owner + 80,
                [0, 1, 9, 10, 99, 100, 999, 1000, 9999, 10000, 65535][case % 11],
            );
            m.ram.set_w(
                owner + 86,
                [0, 1, 9, 10, 99, 100, 999, 1000, 9999, 10000, 65535][case / 3 % 11],
            );
            if native.address == 0xb51c8 {
                m.ram
                    .set_w(owner + 78, [0, 1, 9, 10, 11, 32767, 32768, 65535][case % 8]);
            }
            if case >= 184 && matches!(native.address, 0xb51c8 | 0xb549e | 0xb572a) {
                while m.ram.w(ncv2_core::system::global(856)) < 127 {
                    tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
                }
            }
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            let regs = Registers {
                d: m.residue.d,
                a: [0, 0, 0, 0, 0, t, 0x400800],
                ..Default::default()
            };
            if let Some(path) = std::env::var_os("NCV2_HIGH_COVERAGE") {
                let mut b = ncv2_oracle::Board::new(&roms.maincpu);
                b.ram.copy_from_slice(m.ram.image());
                b.vdp = m.vdp.clone();
                b.trace_pcs = true;
                let out = b.call(native.address, regs).unwrap();
                assert!(out.faults.is_empty(), "{:x} case {case}", native.address);
                use std::io::Write;
                let mut f = std::fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(path)
                    .unwrap();
                for pc in b.visited {
                    writeln!(f, "{pc:x}").unwrap();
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
            for reg in 1..8 {
                assert_eq!(
                    m.residue.d[reg], expected.registers.d[reg],
                    "{:x} case {case} D{reg}",
                    native.address
                );
            }
        }
    }
}
