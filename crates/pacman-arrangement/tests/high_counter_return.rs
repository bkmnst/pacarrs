//! Maze restoration and the counter actor's return to pursuit.
use ncv2_core::system::tasks;
use ncv2_oracle::Registers;
use ncv2_testkit::{OracleTasks, Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{high_counter, program::Program};
#[test]
fn counter_return_family_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb783a);
    for (entry, run) in [
        (
            0xb783a,
            high_counter::departure_sequence as pacman_arrangement::Handler,
        ),
        (0xb78ca, high_counter::return_motion),
        (0xb7a10, high_counter::return_sequence),
        (0xb7a52, high_counter::return_approach),
    ] {
        for case in 0..144 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            let players = [
                tasks::spawn(&mut m.ram, parent, 3).unwrap(),
                tasks::spawn(&mut m.ram, parent, 3).unwrap(),
            ];
            let panel = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            m.ram.set_l(0x406eac, panel);
            m.ram.set_w(panel + 46, 127);
            for i in 0..5 {
                m.ram.set_l(panel + 54 + i * 4, rng.bits() as u32);
            }
            m.ram.set_l(t + 28, entry);
            // The round-zero descriptor is null; the game uses 1 through 23.
            m.ram.set_w(0x406ee4, (case % 23 + 1) as u16);
            m.ram.set_w(0x406ee2, 20);
            m.ram.set_b(0x406eea, 1);
            m.ram.set_b(0x4008c3, (case % 4) as u8);
            m.ram
                .set_w(0x407a48, [0, 1, 2, 32767, 32768, 65535][case % 6]);
            m.ram.set_w(t + 32, 124);
            m.ram.set_w(t + 34, rng.bits() as u16);
            m.ram.set_w(
                t + 36,
                [
                    -184i16,
                    -183,
                    -177,
                    -176,
                    -175,
                    -105,
                    -104,
                    -103,
                    0,
                    32767,
                    32768u16 as i16,
                ][case % 11] as u16,
            );
            m.ram.set_w(t + 38, rng.bits() as u16);
            m.ram.set_w(
                t + 58,
                [0, 1, 64, 316, 320, 321, 1536, 32767, 32768, 65535][case / 3 % 10],
            );
            m.ram.set_w(
                t + 74,
                [0, 1, 2, 70, 71, 72, 32767, 32768, 65535][case / 5 % 9],
            );
            m.ram
                .set_w(t + 46, [64, 65, 66, 72, 73, 74, 32767, 65535][case % 8]);
            m.ram.set_b(t + 78, [0, 1, 2, 127, 128, 255][case / 7 % 6]);
            m.ram.set_l(t + 120, 0x405d00);
            m.ram.set_b(0x405d00, [0, 1, 66, 73][case / 2 % 4]);
            m.ram.set_b(0x405d01, [0, 1, 2, 127, 128, 255][case % 6]);
            for (i, a) in players.into_iter().enumerate() {
                m.ram.set_l(
                    0x406e78 + i as u32 * 4,
                    if (case / (i + 1)) % 4 == 0 { 0 } else { a },
                );
                m.ram
                    .set_l(a + 28, [0x90b4e, 0xb958c, 0x9042e][(case + i) % 3]);
            }
            if case >= 136 {
                m.ram.set_w(t + 36, (-184i16) as u16);
                m.ram.set_w(t + 58, 0);
                m.ram.set_b(t + 78, 1);
                m.ram.set_b(0x405d00, 0);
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
                let out = b.call(entry, regs).unwrap();
                assert!(out.faults.is_empty(), "{entry:x} case {case}");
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
            let expected = oracle.simulate(&m, entry, regs);
            run(&mut m, &p, t);
            let mut reference = m.clone();
            reference.ram.image_mut().copy_from_slice(&expected.ram);
            reference.vdp = expected.vdp;
            let diffs = machine_differences(&m, &reference, 16);
            assert!(diffs.is_empty(), "{entry:x} case {case}: {diffs:?}");
            for reg in 1..8 {
                assert_eq!(
                    m.residue.d[reg], expected.registers.d[reg],
                    "{entry:x} case {case} D{reg}"
                );
            }
        }
    }
}
