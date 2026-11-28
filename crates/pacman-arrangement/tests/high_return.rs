//! Oracle cases for approach setup and return continuations.
use ncv2_core::system::{Halt, tasks};
use ncv2_oracle::Registers;
use ncv2_testkit::{Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{high_return::HANDLERS, program::Program};
#[test]
fn approaches_and_returns_match_original() {
    let Some(roms) = roms() else {
        return;
    };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xb958c);
    for native in HANDLERS {
        for case in 0..240 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            m.ram.set_l(t + 28, native.address);
            for (field, value) in [
                (32, 124),
                (36, (-120i16) as u16),
                (42, [7, 8, 9, 10, 32767, 32768, 65535][case % 7]),
                (44, (case % 3) as u16),
                (
                    46,
                    [0, 48, 52, 60, 62, 63, 64, 32767, 32768, 65535][case % 10],
                ),
                (20, (case % 12 * 4) as u16),
                (
                    66,
                    124u16.wrapping_add_signed([-64, -5, -4, 0, 4, 5, 64][case % 7]),
                ),
                (
                    68,
                    ((-120i16) as u16).wrapping_add_signed([-64, -1, 0, 1, 64][case / 5 % 5]),
                ),
                (74, [0, 1, 2, 3, 32767, 32768, 65535][case % 7]),
                (76, [0, 1, 8, 65528, 32767, 32768, 65535][case / 3 % 7]),
                (80, [0, 64, 1024, 65535][case % 4]),
                (82, [0, 64, 1024, 65535][case / 4 % 4]),
                (108, 124),
                (110, [1, 2, 64, 32767, 32768, 65535][case % 6]),
                (112, (case % 2) as u16),
                (120, [0, 384, 490, 496, 32767, 32768, 65535][case / 3 % 7]),
                (96, 100),
            ] {
                m.ram.set_w(t + field, value);
            }
            m.ram.set_w(t + 34, rng.bits() as u16);
            m.ram.set_w(t + 38, rng.bits() as u16);
            m.ram.set_b(t + 54, (case % 2) as u8);
            m.ram.set_b(t + 64, if case % 2 == 0 { 1 } else { 3 });
            m.ram
                .set_w(0x406ee2, if case < 3 { [8, 12, 0][case] } else { 0 });
            m.ram.set_w(0x406eec, if case % 3 == 0 { 257 } else { 0 });
            m.ram.set_w(0x406e66, (case % 16) as u16);
            m.ram.set_w(0x406eee, rng.bits() as u16);
            m.ram.set_b(0x4008c3, (case % 4) as u8);
            m.ram.set_l(0x406ea4, 0x405c00);
            for (i, v) in [100u16, 100, 120, 140, 180, 200].into_iter().enumerate() {
                m.ram.set_w(0x405c00 + i as u32 * 2, v);
            }
            m.ram.set_l(t + 66, 0x90b4e);
            if matches!(native.address, 0xb2a98 | 0xb2aa4 | 0xb958c | 0xb9660) {
                m.ram.set_w(
                    t + 66,
                    124u16.wrapping_add_signed([-64, -5, -4, 0, 4, 5, 64][case % 7]),
                );
                m.ram.set_w(
                    t + 68,
                    ((-120i16) as u16).wrapping_add_signed([-64, -1, 0, 1, 64][case / 5 % 5]),
                );
            }
            if native.address == 0xb9836 {
                m.ram.set_w(t + 120, if case % 3 == 0 { 61 } else { 53 });
            }
            let mut stops = vec![];
            if native.address == 0xb9660 && case >= 216 {
                m.ram.set_w(t + 120, 0);
                let delta = [-6i16, -5, -4, 0, 4, 5][case % 6];
                m.ram
                    .set_w(t + 66, m.ram.w(t + 32).wrapping_add_signed(delta));
                m.ram.set_w(t + 68, m.ram.w(t + 36));
            }
            if native.address == 0xb9660 && case == 239 {
                m.ram.set_w(t + 66, 200);
                m.ram.set_w(t + 110, 0);
                stops.push(0xb96ec);
            }
            if case >= 200 && case % 3 == 0 {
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
