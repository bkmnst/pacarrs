//! Counter setup, opening/closing records and all four ghost stream phases.
use ncv2_core::system::tasks;
use ncv2_oracle::Registers;
use ncv2_testkit::{OracleTasks, Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{high_counter::HANDLERS, program::Program};
#[test]
fn counter_stream_family_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb71c8);
    for entry in [
        0xb6e06, 0xb6e3e, 0xb700e, 0xb7086, 0xb70c8, 0xb7154, 0xb71c8, 0xb767c,
    ] {
        let native = HANDLERS
            .iter()
            .find(|native| native.address == entry)
            .unwrap();
        let cases = if native.address == 0xb71c8 { 196 } else { 192 };
        for case in 0..cases {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            let old_ghost = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            let players = [
                tasks::spawn(&mut m.ram, parent, 3).unwrap(),
                tasks::spawn(&mut m.ram, parent, 3).unwrap(),
            ];
            m.ram.set_l(t + 28, native.address);
            m.ram.set_l(parent + 28, 0xb6e3c);
            m.ram
                .set_w(0x406ee2, if case < 3 { [8, 12, 0][case] } else { 0 });
            m.ram.set_w(0x407a48, 100);
            m.ram.set_w(0x406fc8, ((case / 3 % 4) * 4) as u16);
            m.ram.set_b(0x406eea, rng.bits() as u8);
            m.ram.set_w(0x406fca, rng.bits() as u16);
            m.ram.set_b(0x4008c3, (case % 4) as u8);
            m.ram.set_w(0x406eee, (case % 2) as u16);
            m.ram.set_l(0x406b62, 0x405c00);
            for i in 0..8 {
                m.ram.set_b(0x405c00 + i, rng.bits() as u8);
            }
            for i in 0..4 {
                m.ram.set_w(0x406f56 + i * 2, 128 + i as u16 * 16);
                m.ram.set_l(0x406fcc + i * 4, 1);
            }
            let head = if case % 2 == 0 { 0 } else { old_ghost };
            m.ram.set_l(0x406e88, head);
            m.ram.set_l(0x406e8c, head);
            m.ram.set_l(old_ghost + 116, 0);
            m.ram.set_w(t + 32, 124);
            m.ram.set_w(t + 34, rng.bits() as u16);
            m.ram.set_w(
                t + 36,
                [-369i16, -368, -367, -177, -176, -175, -81, -80, -79, 0][case % 10] as u16,
            );
            m.ram.set_w(t + 38, rng.bits() as u16);
            m.ram.set_w(
                t + 58,
                [0, 1, 64, 508, 512, 513, 32767, 32768, 65535][case / 3 % 9],
            );
            m.ram.set_w(
                t + 46,
                [64, 65, 66, 72, 73, 74, 127, 32767, 65535][case / 5 % 9],
            );
            m.ram.set_w(
                t + 74,
                [0, 1, 2, 3, 4, 5, 6, 7, 32767, 32768, 65535][case % 11],
            );
            m.ram
                .set_w(t + 76, [0, 1, 2, 36, 32767, 32768, 65535][case / 7 % 7]);
            m.ram
                .set_b(t + 78, [0, 1, 2, 30, 36, 127, 128, 255][case / 11 % 8]);
            m.ram.set_w(t + 124, 0);
            m.ram.set_w(t + 126, 25);
            m.ram.set_l(t + 120, 0x405d00);
            m.ram.set_b(0x405d00, [0, 1, 66, 73][case / 2 % 4]);
            m.ram
                .set_b(0x405d01, [0, 1, 2, 127, 128, 255][case / 9 % 6]);
            for (i, a) in players.into_iter().enumerate() {
                m.ram.set_l(
                    0x406e78 + i as u32 * 4,
                    if (case / (i + 1)) % 5 == 0 { 0 } else { a },
                );
                m.ram.set_w(a + 32, [92, 93, 124, 154, 155][(case + i) % 5]);
                m.ram.set_w(
                    a + 36,
                    [-97i16, -96, -95, -81, -80, -79][(case / 3 + i) % 6] as u16,
                );
                m.ram
                    .set_b(a + 55, [0, 1, 2, 127, 128, 255][(case / 5 + i) % 6]);
                m.ram.set_w(a + 96, if case % 3 == 0 { 60 } else { 0 });
                m.ram.set_w(a + 48, 10);
                m.ram.set_l(a + 28, 0x90b4e);
            }
            if case >= 176 {
                m.ram.set_w(0x406ee2, 0);
                m.ram.set_w(t + 36, (-176i16) as u16);
                m.ram.set_w(t + 58, 0);
                m.ram.set_w(t + 76, 1);
                m.ram.set_b(t + 78, 1);
                if native.address == 0xb71c8 && case >= 192 {
                    m.ram.set_w(0x406fc8, ((case - 192) * 4) as u16);
                }
                let free = if native.address == 0xb71c8 && case >= 192 {
                    0
                } else {
                    ((case - 176) % 8) as u16
                };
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
