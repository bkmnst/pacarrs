//! Generated scene-script and result-screen oracle comparisons.
use ncv2_core::system::{Halt, global, tasks};
use ncv2_oracle::Registers;
use ncv2_testkit::{Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{high_scenes::HANDLERS, program::Program};
#[test]
fn scene_scripts_and_result_setup_match_original() {
    let Some(roms) = roms() else {
        return;
    };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xb33b4);
    let mut commands = Vec::new();
    let mut cursor = 0xb3d14;
    loop {
        commands.push(cursor);
        let op = p.l(cursor);
        let args = match op {
            0 | 4 => 6,
            8 | 28 => 4,
            12 | 16 | 24 => 0,
            20 => 1,
            _ => panic!("invalid scene command"),
        };
        cursor += 4 * (args + 1);
        if op == 24 {
            break;
        }
    }
    for native in HANDLERS {
        let cases = match native.address {
            0xb495a => 225,
            0xb33b4 => 207 + commands.len() * 2,
            _ => 192,
        };
        for case in 0..cases {
            let mut m = random_machine(&mut rng, 1);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let owners = [
                tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap(),
                tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap(),
            ];
            m.ram.set_l(0x406e70, owners[0]);
            m.ram.set_l(0x406e74, owners[1]);
            m.ram.set_l(
                owners[0] + 50,
                [0, 1, 0x12345678, 0x80000000, 0xffffffff][case % 5],
            );
            m.ram.set_l(
                owners[1] + 50,
                [0, 1, 0x12345678, 0x7fffffff, 0xffffffff][case / 3 % 5],
            );
            m.ram.set_l(t + 28, native.address);
            m.ram.set_l(t + 32, 0xb33b4);
            m.ram
                .set_w(t + 40, [0, 1, 2, 24, 60, 32767, 32768, 65535][case % 8]);
            m.ram.set_l(
                t + 120,
                [0, 0x78787878, 0x7c7c7c7c, 0x80808080, 0xffffffff][case % 5],
            );
            m.ram.set_l(t + 62, 0x405c00);
            let mode = [0, 1, 256, 257][case / 8 % 4];
            m.ram.set_w(0x406eec, mode);
            m.ram
                .set_w(0x408078, if case % 3 == 0 { mode } else { mode ^ 1 });
            m.ram.set_w(0x406f2a, [0, 1, 9, 10, 99, 65535][case % 6]);
            m.ram.set_w(
                0x406f2c,
                [0, 1, 9, 10, 99, 32767, 32768, 65535][case / 3 % 8],
            );
            m.ram.set_b(0x4008c3, (case / 7 % 4) as u8);
            m.ram.set_b(0x400825, if case % 5 == 0 { 16 } else { 0 });
            m.ram.set_b(0x400827, if case % 7 == 0 { 16 } else { 0 });
            let mut at = 0x405c00;
            let mut put = |v: u32| {
                m.ram.set_l(at, v);
                at += 4;
            };
            match case % 8 {
                0 | 1 => {
                    put(if case % 2 == 0 { 0 } else { 4 });
                    for n in [
                        20,
                        3,
                        32,
                        0xb3d14,
                        if case % 3 == 0 { 14 } else { 10 },
                        if case % 2 == 0 { 28 } else { 32 },
                    ] {
                        put(n);
                    }
                }
                2 | 7 => {
                    put(if case % 8 == 2 { 8 } else { 28 });
                    for n in [20, 3, 32, 0xb3d14] {
                        put(n);
                    }
                }
                3 | 4 => {
                    put(if case % 8 == 3 { 12 } else { 16 });
                }
                6 => {
                    put(24);
                }
                _ => {}
            }
            put(20);
            put([0, 1, 2, 32768, 65535][case % 5]);
            if native.address == 0xb33b4 && (192..207).contains(&case) {
                m.ram.set_l(0x405c00, if case % 2 == 0 { 12 } else { 16 });
                m.ram.set_l(0x405c04, 20);
                m.ram.set_l(0x405c08, 2);
            }
            if native.address == 0xb495a && case >= 192 {
                m.ram.set_w(0x406eec, 257);
                m.ram.set_w(0x408078, 257);
                m.ram.set_l(owners[0] + 50, case as u32 / 11 % 3);
                m.ram.set_l(owners[1] + 50, 1);
            }
            if case >= 144 && native.address != 0xb3342 {
                let free = if case >= 192 {
                    ((case - 192) % if native.address == 0xb495a { 11 } else { 6 }) as u16
                } else {
                    ((case - 144) % 13) as u16
                };
                let free = if native.address == 0xb33b4 && case >= 207 {
                    ((case - 207) % 2) as u16
                } else {
                    free
                };
                while m.ram.w(global(856)) < 127 - free {
                    tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
                }
            }
            if native.address == 0xb33b4 && case >= 207 {
                m.ram.set_l(t + 62, commands[(case - 207) / 2]);
            }
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            let regs = Registers {
                d: m.residue.d,
                a: [tasks::vars::OBJECT_LIST, 0, 0, 0, 0, t, 0x400800],
                ..Default::default()
            };
            m.ram.set_l(regs.sp, ncv2_oracle::SENTINEL);
            let mut board = ncv2_oracle::Board::new(&roms.maincpu);
            board.ram.copy_from_slice(m.ram.image());
            board.vdp = m.vdp.clone();
            board.eeprom.copy_from_slice(&m.eeprom[..]);
            board.trace_pcs = std::env::var_os("NCV2_HIGH_COVERAGE").is_some();
            (native.run)(&mut m, &p, t);
            let out = if m.halt.is_some() {
                let mut step = board.run_until(native.address, regs, &[0xb33ba]).unwrap();
                loop {
                    assert!(step.faults.is_empty());
                    assert_eq!(step.stopped_at, Some(0xb33ba));
                    if step.registers.d[0] & 1 != 0 {
                        break step;
                    }
                    step = board
                        .run_until(0xb33ba, step.registers, &[0xb33be])
                        .unwrap();
                    assert!(step.faults.is_empty());
                    assert_eq!(step.stopped_at, Some(0xb33be));
                    if step.registers.a[4] & 1 != 0 {
                        break step;
                    }
                    step = board
                        .run_until(0xb33be, step.registers, &[0xb33ba])
                        .unwrap();
                }
            } else {
                board.run_until(native.address, regs, &[]).unwrap()
            };
            assert!(
                out.faults.is_empty(),
                "{:x} case {case}: {:?}",
                native.address,
                out.faults
            );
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
                out.stopped_at.map(|address| Halt::CpuFault { address })
            );
            if let Some(Halt::CpuFault { address }) = m.halt {
                let fault = board.run_until(address, out.registers, &[]).unwrap();
                assert!(
                    matches!(
                        fault.faults.as_slice(),
                        [ncv2_oracle::Fault::ExceptionVector { address: 12 }]
                    ),
                    "{:x} case {case}: {:?}",
                    native.address,
                    fault.faults
                );
            }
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
