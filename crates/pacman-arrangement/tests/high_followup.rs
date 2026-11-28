//! Further high-region animation, release and affine convergence cases.
use ncv2_core::system::tasks;
use ncv2_oracle::Registers;
use ncv2_testkit::{OracleTasks, Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{ending_objects, high_region, program::Program};
#[test]
fn release_animation_and_affine_convergence_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb2cbe);
    let cycle_end = (0..128).find(|i| p.b(0xb5448 + i) == 0).unwrap();
    for (entry, run) in [
        (
            0xb2cbe,
            high_region::captured_release as pacman_arrangement::Handler,
        ),
        (0xb5474, high_region::ending_cycle),
        (0xb5f58, high_region::affine_converge),
        (0xb8d8c, ending_objects::return_sequence),
        (0xb9400, ending_objects::marker_wait),
    ] {
        for case in 0..240 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            let other = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            m.ram.set_l(t + 28, entry);
            m.ram.set_w(t + 20, ((case / 3 % 12) * 4) as u16);
            for _ in 0..case % 3 {
                tasks::spawn(&mut m.ram, t, 3).unwrap();
            }
            m.ram
                .set_w(t + 32, [0, 1, 100, 150, 32767, 32768, 65535][case % 7]);
            m.ram.set_w(
                t + 36,
                [-363i16, -362, -361, -120, -8, 0, 32767][case / 3 % 7] as u16,
            );
            m.ram.set_w(t + 44, if case % 2 == 0 { 1 } else { 2 });
            m.ram.set_w(
                t + 42,
                [0, 1, 8, 9, 10, 24, 25, 26, 27, 28, 32767, 32768, 65535][case % 13],
            );
            m.ram.set_w(t + 50, rng.bits() as u16);
            m.ram.set_w(t + 126, rng.bits() as u16);
            m.ram.set_b(t + 95, if case % 4 == 0 { 255 } else { 0 });
            m.ram
                .set_w(0x406ee2, if case < 3 { [8, 12, 0][case] } else { 0 });
            m.ram.set_w(0x406f94, 0);
            m.ram
                .set_w(0x406f40, [0, 1, 32767, 32768, 65535][case / 2 % 5]);
            m.ram.set_w(0x406e66, rng.bits() as u16);
            m.ram.set_w(0x406eee, rng.bits() as u16);
            m.ram.set_w(0x406f74, 100);
            m.ram.set_l(0x406b62, 0x405c00);
            m.ram.set_l(0x406e88, if case % 2 == 0 { t } else { other });
            m.ram.set_l(0x406e8c, if case % 2 == 0 { other } else { t });
            m.ram.set_l(other + 116, if case % 2 == 0 { 0 } else { t });
            m.ram.set_l(t + 116, if case % 2 == 0 { other } else { 0 });
            m.ram.set_b(t + 78, [0, 1, 2, 127, 128, 255][case / 5 % 6]);
            m.ram.set_w(t + 74, (case as u32 % (cycle_end + 1)) as u16);
            m.ram.set_l(t + 120, 0x405d00);
            m.ram.set_b(
                0x405d00,
                if case % 3 == 0 {
                    0
                } else {
                    rng.bits() as u8 | 1
                },
            );
            m.ram.set_b(0x405d01, rng.bits() as u8);
            m.ram.set_b(0x405d02, [0, 1, 2, 127, 128, 255][case % 6]);
            if entry == 0xb5f58 {
                m.ram.set_w(
                    t + 120,
                    [
                        0, 1, 108, 128, 511, 512, 513, 1616, 1617, 2048, 32767, 32768, 65535,
                    ][case % 13],
                );
                m.ram.set_w(
                    t + 122,
                    [0, 1, 5, 6, 128, 512, 2048, 32767, 65535][case / 3 % 9],
                );
                m.ram.set_w(
                    t + 124,
                    [
                        0, 1, 127, 128, 296, 319, 320, 480, 511, 512, 513, 32767, 32768, 65535,
                    ][case / 5 % 14],
                );
                m.ram.set_w(
                    t + 68,
                    [0, 1, 108, 109, 127, 128, 129, 512, 32767, 32768, 65535][case / 7 % 11],
                );
                m.ram.set_w(t + 70, if case % 2 == 0 { 0 } else { 1 });
                if case >= 224 {
                    m.ram.set_w(t + 120, 512);
                    m.ram.set_w(t + 124, 512);
                    m.ram.set_w(t + 68, [0, 108, 128, 129][case % 4]);
                    m.ram.set_w(t + 70, (case / 4 % 2) as u16);
                }
                if case % 3 == 0 {
                    m.ram.set_w(0x4004fc, 0);
                    m.ram.set_w(0x4004fe, 0);
                }
            }
            if entry == 0xb8d8c && case == 239 {
                m.ram.set_w(0x406ee2, 12);
                m.ram.set_w(t + 36, (-361i16) as u16);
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
