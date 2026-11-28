//! Direction dispatch, mirrored arcs and their input-mask continuation.
use ncv2_core::system::{Halt, tasks};
use ncv2_oracle::Registers;
use ncv2_testkit::{Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{high_arcs::HANDLERS, program::Program};
#[test]
fn mirrored_arcs_and_dispatch_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xaf9d6);
    for native in HANDLERS {
        let cases = if native.address == 0xb0064 { 32 } else { 392 };
        for case in 0..cases {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(
                &mut m.ram,
                parent,
                if native.address == 0xb0064 { 2 } else { 3 },
            )
            .unwrap();
            m.ram.set_l(parent + 28, 0x85628);
            m.ram.set_l(t + 28, native.address);
            m.ram
                .set_w(t + 32, [32, 69, 70, 71, 124, 184, 185, 186, 239][case % 9]);
            m.ram.set_w(t + 34, rng.bits() as u16);
            m.ram.set_w(t + 36, (-120i16) as u16);
            m.ram.set_w(t + 38, rng.bits() as u16);
            let mut dy = [-64, -17, -16, -1, 0, 1, 16, 17, 32, 64][case / 3 % 10];
            let dx = [-64, -17, -1, 0, 16, 32, 64][case / 5 % 7];
            if dy == 0 && dx == 0 {
                dy = 1;
            }
            m.ram.set_w(t + 66, m.ram.w(t + 32).wrapping_add_signed(dy));
            m.ram.set_w(t + 68, m.ram.w(t + 36).wrapping_add_signed(dx));
            m.ram.set_w(t + 64, (case % 4 * 257) as u16);
            let index = (m.ram.w(t + 32) >> 3)
                .wrapping_add((m.ram.w(t + 36).wrapping_neg() & !7).wrapping_mul(4));
            m.ram.set_b(
                0x407012u32.wrapping_add_signed(i32::from(index as i16)) - 2,
                (case / 4 % 2) as u8,
            );
            let kind = [0, 4, 8, 12, 16, 32, 36, 40, 44][case / 4 % 9];
            let state = if native.address == 0xb00ca {
                (case % 4) as u8
            } else {
                (case % 2) as u8
            };
            m.ram.set_w(t + 20, kind);
            m.ram.set_b(t + 54, state);
            m.ram.set_b(t + 95, state);
            m.ram.set_w(0x406f90, 120);
            m.ram.set_l(0x406b62, 0x405c00);
            for (i, colour) in [0u8, 4, 3, 5, 6, 8, 9, 10].into_iter().enumerate() {
                m.ram.set_b(0x405c00 + i as u32, colour);
            }
            m.ram
                .set_w(0x406ee2, if case < 3 { [8, 12, 0][case] } else { 0 });
            m.ram.set_w(0x406e66, [0, 1, 2, 3, 4, 65535][case / 7 % 6]);
            m.ram.set_w(0x406eec, if case % 3 == 0 { 257 } else { 0 });
            m.ram.set_b(0x4008c3, (case % 8) as u8);
            m.ram.set_w(
                t + 96,
                [0, 1, 56, 57, 127, 128, 32767, 32768, 65535][case / 5 % 9],
            );
            m.ram.set_w(t + 44, (case % 3) as u16);
            m.ram.set_w(t + 56, 16);
            m.ram
                .set_w(t + 46, [0, 1, 11, 96, 128, 144, 192, 224][case / 3 % 8]);
            m.ram.set_w(
                t + 74,
                [0, 1, 36, 256, 832, 896, 1024, 32767, 32768, 65535][case / 9 % 10],
            );
            m.ram.set_w(
                t + 76,
                [1, 2, 3, 64, 127, 32767, 32768, 65535][case / 11 % 8],
            );
            m.ram.set_w(t + 124, (case % 2) as u16);
            m.ram.set_w(
                t + 126,
                [0, 1, 64, 128, 256, 32767, 32768, 65535][case / 13 % 8],
            );
            m.ram.set_b(
                t + 78,
                [0, 1, 7, 8, 31, 32, 63, 64, 127, 255][case / 4 % 10],
            );
            let (vy, vx) = pacman_arrangement::round_banner::vector(
                &p,
                [0, 1, 8192, 16384, 32767, 32768, 49152, 65535][case % 8],
            );
            m.ram.set_w(t + 80, vy);
            m.ram.set_w(t + 82, vx);
            m.ram.set_l(t + 120, 0x405d00);
            m.ram
                .set_b(0x405d00, [0, 1, 80, 128, 254, 255][case / 2 % 6]);
            m.ram.set_w(
                0x406fdc,
                [-299i16, -300, -301, -809, -810, -811, -32768, 0, 32767][case / 3 % 9] as u16,
            );
            let finish = matches!(native.address, 0xafc34 | 0xaff68);
            if finish {
                m.ram.set_w(t + 74, [0, 4, 8, 36][case % 4]);
            }
            let travel = matches!(native.address, 0xafb1e | 0xafe5e);
            let dispatch = matches!(native.address, 0xaf9d6 | 0xb00ca);
            let mut stops = vec![];
            if travel && (336..360).contains(&case) {
                m.ram.set_w(t + 74, 0);
                m.ram.set_w(
                    t + 66,
                    m.ram.w(t + 32).wrapping_sub(
                        [(-4i16) as u16, (-3i16) as u16, (-2i16) as u16, 1, 2, 3][case % 6],
                    ),
                );
                m.ram.set_w(t + 68, m.ram.w(t + 36));
            }
            if travel && (360..368).contains(&case) {
                m.ram.set_w(t + 74, 0);
                m.ram.set_w(t + 66, 200);
                m.ram.set_w(t + 68, 200);
                m.ram.set_w(t + 76, 0);
                stops.push(if native.address == 0xafb1e {
                    0xafb7a
                } else {
                    0xafeba
                });
            }
            if finish && case >= 368 {
                m.ram.set_w(t + 74, 0);
                m.ram.set_w(t + 76, 1);
                m.ram.set_w(
                    0x406fdc,
                    [-299i16, -300, -301, -810, -32768][case % 5] as u16,
                );
                if case % 2 == 0 {
                    while m.ram.w(ncv2_core::system::global(856)) < 127 {
                        tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
                    }
                }
            }
            if dispatch && case >= 384 {
                let down = case % 4 >= 2;
                m.ram.set_b(t + 64, if down { 3 } else { 1 });
                let y_axis = case % 2 == 0;
                let dy = if y_axis { 0 } else { 32768u16 };
                let dx = if y_axis { 32768u16 } else { 0 };
                m.ram.set_w(t + 66, m.ram.w(t + 32).wrapping_add(dy));
                m.ram.set_w(t + 68, m.ram.w(t + 36).wrapping_add(dx));
                let shape = native.address == 0xb00ca;
                stops.push(match (shape, down, y_axis) {
                    (false, false, true) => 0xafa9e,
                    (false, false, false) => 0xafaac,
                    (false, true, true) => 0xafdde,
                    (false, true, false) => 0xafdec,
                    (true, false, true) => 0xb0224,
                    (true, false, false) => 0xb0232,
                    (true, true, true) => 0xb09a8,
                    (true, true, false) => 0xb09b6,
                });
            }
            if native.address == 0xb0064 {
                m.ram
                    .set_l(t + 120, if case % 2 == 0 { 0x400824 } else { 0x400826 });
                m.ram.set_w(t + 124, [0, 1, 65535, 65534, 65533][case % 5]);
                m.ram
                    .set_w(t + 74, [0, 1, 2, 6, 32767, 32768, 65535][case / 3 % 7]);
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
                out.stopped_at
                    .filter(|pc| stops.contains(pc))
                    .map(|address| Halt::CpuFault { address })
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
