//! Ending movement, fade input, owner animation and parent slowdown cases.
use ncv2_core::system::tasks;
use ncv2_oracle::Registers;
use ncv2_testkit::{OracleTasks, Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{ending_objects, high_region, program::Program};
#[test]
fn ending_continuations_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb5124);
    let offsets_end = (0..128).find(|i| p.b(0xb516c + i) == 0).unwrap();
    let resume_end = (0..256).find(|i| p.b(0xb8cdf + i) == 0).unwrap();
    for (entry, run) in [
        (
            0xb5124,
            high_region::letter_arrive as pacman_arrangement::Handler,
        ),
        (0xb4fdc, high_region::ending_fade_wait),
        (0xb505a, high_region::ending_fade),
        (0xba5ba, ending_objects::resume_animation),
        (0xb9df0, ending_objects::parent_slowdown),
    ] {
        let cases = if entry == 0xb5124 { 121 } else { 120 };
        for case in 0..cases {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            for _ in 0..case % 3 {
                tasks::spawn(&mut m.ram, t, 3).unwrap();
            }
            m.ram.set_l(t + 28, entry);
            m.ram.set_w(t + 32, 100);
            m.ram.set_w(t + 34, rng.bits() as u16);
            m.ram
                .set_w(t + 58, [0, 1, 64, 256, 32767, 32768, 65535][case / 3 % 7]);
            m.ram
                .set_w(t + 60, [0, 1, 16, 32767, 32768, 65535][case / 5 % 6]);
            m.ram
                .set_w(t + 66, [99, 100, 101, 200, 32767, 32768, 65535][case % 7]);
            m.ram
                .set_w(t + 74, (case as u32 % (offsets_end + 1)) as u16);
            m.ram.set_w(
                t + 78,
                [0, 1, 2, 3, 4, 8, 32767, 32768, 65535][case / 7 % 9],
            );
            m.ram.set_w(
                t + 40,
                [0, 1, 2, 127, 128, 129, 256, 32767, 32768, 65535][case / 5 % 10],
            );
            m.ram.set_b(0x400825, if case % 4 == 1 { 16 } else { 0 });
            m.ram.set_b(0x400827, if case % 4 == 2 { 16 } else { 0 });
            m.ram.set_w(
                parent + 58,
                [0, 127, 128, 129, 151, 152, 153, 320, 32767, 32768, 65535][case % 11],
            );
            if case % 3 == 0 {
                m.ram.set_w(0x4004fc, 0);
                m.ram.set_w(0x4004fe, 0);
            }
            if entry == 0xba5ba {
                m.ram.set_b(t + 70, [0, 1, 2, 127, 128, 255][case / 3 % 6]);
                m.ram.set_b(t + 72, (case as u32 % (resume_end + 1)) as u8);
                m.ram.set_l(t + 66, 0xb7b4a);
                m.ram.set_w(t + 96, rng.bits() as u16);
            }
            if entry == 0xb5124 && case == 120 {
                m.ram.set_w(t + 74, offsets_end as u16);
                m.ram.set_w(t + 78, 2);
                m.ram.set_w(t + 58, 0);
                m.ram.set_w(t + 66, 100);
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
                assert!(out.faults.is_empty());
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
