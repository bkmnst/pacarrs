//! Threshold marker comparisons, including every particle-allocation edge.
use ncv2_core::system::{Halt, tasks};
use ncv2_oracle::Registers;
use ncv2_testkit::{Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{ending_objects, program::Program};
#[test]
fn threshold_marker_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xb928c);
    for case in 0..192 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let owner = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let controllers = [
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap(),
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap(),
        ];
        let t = tasks::spawn(&mut m.ram, owner, 3).unwrap();
        let players = controllers.map(|c| tasks::spawn(&mut m.ram, c, 3).unwrap());
        m.ram.set_l(t + 28, 0xb928c);
        m.ram
            .set_l(owner + 28, [0xb76c6, 0xba5a3, 0xba5a4, 0xba5ba][case % 4]);
        m.ram.set_b(owner + 70, 127);
        m.ram.set_b(owner + 72, 255);
        m.ram
            .set_w(0x406ee2, if case < 3 { [8, 12, 0][case] } else { 0 });
        m.ram.set_b(0x4008c3, (case % 4) as u8);
        m.ram.set_w(t + 32, 100);
        m.ram
            .set_w(t + 36, [-363i16, -362, -361, -120][case / 3 % 4] as u16);
        m.ram
            .set_w(t + 48, [0, 1, 2, 32767, 32768, 65535][case / 5 % 6]);
        m.ram.set_w(t + 50, 13);
        m.ram.set_w(t + 52, 1);
        m.ram.set_w(t + 120, (case % 4 * 4) as u16);
        m.ram.set_l(0x406fcc + (case % 4 * 4) as u32, t);
        m.ram.set_l(0x406b62, 0x405c00);
        for i in 0..8 {
            m.ram.set_b(0x405c00 + i, rng.bits() as u8);
        }
        m.ram.set_w(
            0x406e66,
            [0, 1, 3, 4, 7, 8, 15, 16, 27, 28, 31, 32, 55, 56, 63, 65535][case % 16],
        );
        for (i, a) in players.into_iter().enumerate() {
            m.ram.set_l(
                0x406e78 + i as u32 * 4,
                if (case / (i + 1)) % 5 == 0 { 0 } else { a },
            );
            m.ram.set_w(
                a + 32,
                100u16.wrapping_add_signed([-9, -8, -7, 0, 6, 7, 8][(case + i) % 7]),
            );
            m.ram.set_w(
                a + 36,
                m.ram
                    .w(t + 36)
                    .wrapping_add_signed([-9, -8, 0, 7, 8][(case / 2 + i) % 5]),
            );
            m.ram.set_w(a + 96, 0);
            m.ram.set_w(controllers[i] + 80, rng.bits() as u16);
            m.ram.set_w(controllers[i] + 84, rng.bits() as u16);
        }
        if case >= 176 {
            m.ram.set_w(0x406ee2, 0);
            m.ram.set_l(0x406e78, players[0]);
            m.ram.set_w(players[0] + 32, 100);
            m.ram.set_w(players[0] + 36, m.ram.w(t + 36));
            let free = ((case - 176) % 8) as u16;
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
        m.ram.set_l(regs.sp, ncv2_oracle::SENTINEL);
        let mut board = ncv2_oracle::Board::new(&roms.maincpu);
        board.ram.copy_from_slice(m.ram.image());
        board.vdp = m.vdp.clone();
        board.eeprom.copy_from_slice(&m.eeprom[..]);
        board.trace_pcs = std::env::var_os("NCV2_HIGH_COVERAGE").is_some();
        let out = board.run_until(0xb928c, regs, &[0x8426a]).unwrap();
        assert!(out.faults.is_empty(), "case {case}: {:?}", out.faults);
        ending_objects::threshold_marker(&mut m, &p, t);
        let diffs = machine_differences(&m, &ncv2_testkit::machine_from_board(&board), 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        for reg in 1..8 {
            assert_eq!(m.residue.d[reg], out.registers.d[reg], "case {case} D{reg}");
        }
        assert_eq!(
            m.halt,
            (out.stopped_at == Some(0x8426a)).then_some(Halt::CpuFault { address: 0x8426a })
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
