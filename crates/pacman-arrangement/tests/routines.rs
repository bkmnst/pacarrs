//! Randomized differential tests of individual Arrangement routines
//! against the original (paths a play session rarely reaches).  Requires
//! `NCV2_ROM_PATH`; skipped otherwise.

use ncv2_core::system::Machine;
use ncv2_core::system::global;
use ncv2_core::system::video::PALETTE;
use ncv2_oracle::{Registers, SENTINEL, VDP_BASE};
use ncv2_testkit::{
    OracleCall, OracleTasks, Rng, compare_routine, machine_differences, random_machine, roms,
};
use pacman_arrangement::palette;
use pacman_arrangement::program::Program;
use pacman_arrangement::root;
use pacman_arrangement::vdp::{self, Plane};

const CASES: usize = 400;

#[test]
fn name_plane_fill_matches_original() {
    let Some(roms) = roms() else { return };
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x0842_d2ba);
    for (entry, plane) in [(0x842d2, Plane::A), (0x842ba, Plane::B)] {
        // Public helpers accept any tile byte and discard the prior VDP
        // position. The session's callers use fixed fill codes.
        for _ in 0..32 {
            let mut machine = random_machine(&mut rng, 0);
            vdp::set(&mut machine, 0, rng.byte());
            vdp::set(&mut machine, 1, rng.byte());
            let mut registers = Registers::default();
            registers.d[0] = rng.bits() as u32;
            let original = oracle.simulate(&machine, entry, registers);
            let mut reference = machine.clone();
            apply_vdp_result(&mut reference, original);

            vdp::fill_name_plane(&mut machine, plane, registers.d[0] as u8);
            assert_eq!(
                machine.vdp.read(vdp::PORT_DATA),
                reference.vdp.read(vdp::PORT_DATA),
                "entry {entry:#x}: selected register"
            );
            // Probe the retained plane and position through the next tile.
            let next = !(registers.d[0] as u8);
            machine.vdp.write(vdp::PORT_NAME, next);
            reference.vdp.write(vdp::PORT_NAME, next);
            let diffs = machine_differences(&machine, &reference, 16);
            assert!(diffs.is_empty(), "entry {entry:#x}: {diffs:#?}");
        }
    }
}

#[test]
fn upward_tiles_match_original() {
    let Some(roms) = roms() else { return };
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x0841_ce17);
    for len in 0..32 {
        let mut machine = random_machine(&mut rng, 0);
        let mut registers = Registers {
            sp: 0x40_ffd0,
            ..Registers::default()
        };
        registers.a[0] = 0x40_8000;
        registers.a[2] = VDP_BASE + 8;
        registers.a[3] = VDP_BASE;
        // 0x841ce restores a six-longword MOVEM frame before returning.
        machine.ram.set_l(registers.sp - 4 + 6 * 4, SENTINEL);

        // Exercise both immediate termination and texts that decrement R#0
        // through zero. Put arbitrary tiles on both sides of the terminator.
        let tiles: Vec<u8> = (0..len)
            .map(|_| {
                let tile = rng.below(255) as u8;
                tile + u8::from(tile >= vdp::END)
            })
            .collect();
        for (i, &tile) in tiles.iter().enumerate() {
            machine.ram.set_b(registers.a[0] + i as u32, tile);
        }
        machine.ram.set_b(registers.a[0] + len, vdp::END);
        vdp::set(&mut machine, 1, rng.below(64) as u8);
        vdp::set(&mut machine, 0, (len / 2) as u8);
        let original = oracle.simulate(&machine, 0x841ce, registers);
        let mut reference = machine.clone();
        apply_vdp_result(&mut reference, original);

        vdp::write_tiles_up(&mut machine, tiles);
        let diffs = machine_differences(&machine, &reference, 16);
        assert!(diffs.is_empty(), "length {len}: {diffs:#?}");
    }
}

fn apply_vdp_result(machine: &mut Machine, original: OracleCall) {
    machine.ram.image_mut().copy_from_slice(&original.ram);
    machine.vdp = original.vdp;
    machine.eeprom.copy_from_slice(&original.eeprom);
    if let Some(bank) = original.gfx_bank {
        machine.gfx_bank = bank;
    }
}

#[test]
fn credit_display_matches_original() {
    let Some(roms) = roms() else { return };
    let program = Program::new(&roms).expect("program");
    let mut rng = Rng(0x00c4_ed17);
    for case in 0..CASES {
        let mut machine = random_machine(&mut rng, 0);
        machine.residue.d[3] = rng.bits() as u32;
        let task = 0x40_0d00 + 128 * (1 + rng.below(100) as u32);
        let ram = &mut machine.ram;
        ram.set_b(task + 46, rng.below(2) as u8);
        ram.set_w(
            root::vars::PHASE,
            if rng.chance(80) {
                rng.below(8) as u16
            } else {
                0xfffd
            },
        );
        ram.set_w(
            root::vars::FRAMES,
            (rng.below(8) as u16) << 4 | if rng.chance(80) { 0 } else { 3 },
        );
        let price = [1, 2, 3, 0xff][rng.below(4) as usize];
        ram.set_b(global(202), rng.below(10) as u8);
        ram.set_b(global(203), price);
        ram.set_w(
            global(206),
            if rng.chance(25) {
                rng.below(12) as u16
            } else {
                0
            },
        );
        ram.set_w(global(228), rng.below(2) as u16);
        for p in 0..2u32 {
            ram.set_w(global(222) + 2 * p, rng.below(2) as u16);
            ram.set_b(root::vars::PLAYING + p, if rng.chance(50) { 0 } else { 1 });
            let player_task = 0x40_0d00 + 128 * (1 + rng.below(100) as u32);
            ram.set_l(root::vars::PLAYER_TASKS[p as usize], player_task);
            ram.set_w(player_task + 76, [0, 1, 0xffff][rng.below(3) as usize]);
        }
        let diffs = compare_round(&roms, &machine, 0x94fc6, task, |m| {
            root::credit_display(m, &program, task)
        });
        assert!(diffs.is_empty(), "case {case}: {diffs:#?}");
    }
}

#[test]
fn palette_transform_matches_original() {
    let Some(roms) = roms() else { return };
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x844f_0a32);
    for count in 0..=64 {
        let machine = random_machine(&mut rng, 0);
        for level in 0..=255 {
            for d1_bit31 in [false, true] {
                let source = palette::vars::SOURCE + 2 * rng.below(16) as u32;
                let destination = if rng.chance(20) {
                    // Distinguish overlapping byte, longword and MOVEM copies.
                    source + 2 * rng.below(12) as u32
                } else {
                    PALETTE + 2 * rng.below(16) as u32
                };
                let mut registers = Registers::default();
                registers.d[0] = (rng.bits() as u32 & 0xffff_0000) | count;
                registers.d[1] =
                    (rng.bits() as u32 & 0x7fff_ff00) | (u32::from(d1_bit31) << 31) | level;
                registers.a[0] = source;
                registers.a[1] = destination;
                check_palette_transform(&mut oracle, &machine, registers);
            }
        }
    }
    // Reach the remaining valid MOVEM table entries through the last
    // supported block count. The matrix above covers all tail lengths.
    let machine = random_machine(&mut rng, 0);
    for count in (80..=240).step_by(16) {
        let mut registers = Registers::default();
        registers.d[0] = count;
        registers.d[1] = 0x8000_0080;
        registers.a[0] = palette::vars::SOURCE;
        registers.a[1] = PALETTE;
        check_palette_transform(&mut oracle, &machine, registers);
    }
}

/// Routine `0x844f0` takes its palette arguments in D0/D1/A0/A1.
fn check_palette_transform(oracle: &mut OracleTasks<'_>, machine: &Machine, registers: Registers) {
    let expected = oracle.simulate(machine, 0x844f0, registers);
    let mut reference = machine.clone();
    reference.ram.image_mut().copy_from_slice(&expected.ram);
    reference.vdp = expected.vdp;
    reference.eeprom.copy_from_slice(&expected.eeprom);
    if let Some(bank) = expected.gfx_bank {
        reference.gfx_bank = bank;
    }
    let mut ours = machine.clone();
    palette::transform(
        &mut ours.ram,
        registers.d[1] as u8,
        registers.d[0] as u16,
        registers.a[0],
        registers.a[1],
        registers.d[1] >> 31 != 0,
    );
    let diffs = machine_differences(&ours, &reference, 16);
    assert!(diffs.is_empty(), "registers {registers:x?}: {diffs:#?}");
}

#[test]
fn palette_handler_matches_original() {
    use palette::vars::{CURRENT_LEVEL, QUEUE, TARGET_LEVEL};

    let Some(roms) = roms() else { return };
    let program = Program::new(&roms).expect("program");
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x84d9_8c9d);
    for case in 0..CASES {
        let mut machine = random_machine(&mut rng, 0);
        let task = 0x40_0d00 + 128 * (1 + rng.below(100) as u32);
        for d in machine.residue.d.iter_mut().skip(1) {
            *d = rng.bits() as u32;
        }
        let ram = &mut machine.ram;
        for group in 0..16 {
            let current = [0, 127, 128, 129, 254, 255, rng.byte()][rng.below(7) as usize];
            let target = [current, 0xff, 127, 128, 129, 254, rng.byte()][rng.below(7) as usize];
            ram.set_b(CURRENT_LEVEL + group, current);
            ram.set_b(TARGET_LEVEL + group, target);
        }
        let entries = rng.below(9) as u32;
        let repeated_offset = rng.below(766) as u16;
        for i in 0..entries {
            let command = QUEUE + 8 * i;
            ram.set_w(command, [4, 8, 12][rng.below(3) as usize]);
            let offset = if rng.chance(30) {
                repeated_offset
            } else {
                (rng.below(782) as i16 - 16) as u16
            };
            ram.set_w(command + 2, offset);
        }
        ram.set_w(QUEUE + 8 * entries, 0);

        let mut reference = machine.clone();
        oracle.registers.d = machine.residue.d;
        let expected = oracle.run_handler(&mut reference, root::MAIN, task);
        palette::main(&mut machine, &program, task);
        let diffs = machine_differences(&machine, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:#?}");
        assert_eq!(machine.residue.d, expected.registers.d, "case {case}");
    }
}

#[test]
fn approach_minimum_speed_matches_original() {
    // The session never takes 0x9f084: clamp the decelerating speed to 256.
    let Some(roms) = roms() else { return };
    let program = Program::new(&roms).expect("program");
    let mut rng = Rng(0x9f03_c084);
    for case in 0..64 {
        let mut machine = random_machine(&mut rng, 0);
        machine.residue.d[3] = rng.bits() as u32;
        let task = 0x400d80;
        let y = 40 + rng.below(160) as u16;
        machine
            .ram
            .set_l(task + 32, u32::from(y) << 16 | rng.below(65536) as u32);
        machine.ram.set_w(
            task + 66,
            y.wrapping_add((rng.below(61) as i16 - 30) as u16),
        );
        machine.ram.set_w(task + 58, 128 + rng.below(256) as u16);
        machine
            .ram
            .set_w(task + 80, (rng.below(129) as i16 - 64) as u16);
        machine
            .ram
            .set_w(task + 82, (rng.below(129) as i16 - 64) as u16);
        let diffs = compare_round(&roms, &machine, 0x9f03c, task, |m| {
            pacman_arrangement::object_motion::approach(m, &program, task)
        });
        assert!(diffs.is_empty(), "case {case}: {diffs:#?}");
    }
}

#[test]
fn palette_transition_uncovered_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::palette_transition;
    let Some(roms) = roms() else { return };
    let program = Program::new(&roms).expect("program");
    let mut rng = Rng(0x9ef2_4eed);
    for case in 0..48 {
        let mut machine = random_machine(&mut rng, 0);
        tasks::init(&mut machine.ram);
        tasks::spawn(&mut machine.ram, tasks::BLOCKS, 2).unwrap();
        let task = tasks::spawn(&mut machine.ram, tasks::BLOCKS, 2).unwrap();
        machine
            .ram
            .set_w(task + 16, if case % 2 == 0 { 0 } else { 1 });
        machine
            .ram
            .set_l(0x406b62, 0xa73d2 + 64 * rng.below(4) as u32);
        machine.ram.set_w(global(182), 1);
        machine.ram.set_w(0x408054, 0);
        machine.ram.set_b(task + 79, 128);
        machine.ram.set_w(task + 124, 0);
        machine.ram.set_w(task + 126, 1);
        machine.residue.d[1] = if case & 2 == 0 { 0 } else { 0x80000000 };
        machine.residue.d[3] = rng.bits() as u32;
        let mut reference = machine.clone();
        let mut oracle = OracleTasks::new(&roms);
        oracle.registers.d = machine.residue.d;
        oracle.run_handler(&mut reference, 0x9ee28, task);
        palette_transition::blend(&mut machine, &program, task);
        assert_eq!(
            machine.residue.d[3], oracle.registers.d[3],
            "blend case {case} D3"
        );
        let diffs = machine_differences(&machine, &reference, 16);
        assert!(diffs.is_empty(), "blend case {case}: {diffs:#?}");

        let mut machine = random_machine(&mut rng, 0);
        tasks::init(&mut machine.ram);
        tasks::spawn(&mut machine.ram, tasks::BLOCKS, 2).unwrap();
        let task = tasks::spawn(&mut machine.ram, tasks::BLOCKS, 2).unwrap();
        machine
            .ram
            .set_w(task + 74, if case % 2 == 0 { 2 } else { 1 });
        machine.ram.set_w(task + 56, 513 + rng.below(64) as u16);
        machine.ram.set_w(task + 42, rng.below(16) as u16);
        let diffs = compare_routine(&roms, &machine, 0x9eebe, task, |m| {
            palette_transition::fade(m, &program, task)
        });
        assert!(diffs.is_empty(), "fade case {case}: {diffs:#?}");
    }
}

#[test]
fn round_start_demo_and_sound_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::round_start;
    let Some(roms) = roms() else { return };
    let program = Program::new(&roms).expect("program");
    let mut rng = Rng(0x9e79_a84a);
    for case in 0..48 {
        let mut machine = random_machine(&mut rng, 0);
        tasks::init(&mut machine.ram);
        let task = tasks::spawn(&mut machine.ram, tasks::BLOCKS, 2).unwrap();
        machine.ram.set_w(task + 40, 1);
        machine.ram.set_w(0x406ee4, [1, 2, 5, 10][case % 4]);
        machine.ram.set_b(global(195), ((case / 4) % 2) as u8);
        machine.ram.set_w(global(182), (case % 3) as u16);
        machine.ram.set_w(global(240), (case % 2) as u16);
        let diffs = compare_routine(&roms, &machine, 0x9e79a, task, |m| {
            round_start::cue(m, &program, task)
        });
        assert!(diffs.is_empty(), "cue {case}: {diffs:#?}");
        machine.ram.set_w(task + 40, 1);
        machine.ram.set_w(global(182), 1);
        if case % 4 == 0 {
            machine.ram.set_w(tasks::vars::LIVE, tasks::MAX_LIVE);
        }
        let diffs = compare_routine(&roms, &machine, 0x9e84a, task, |m| {
            round_start::finish(m, &program, task)
        });
        assert!(diffs.is_empty(), "finish {case}: {diffs:#?}");
    }
}

#[test]
fn prompt_boundaries_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::start_prompts;
    let Some(roms) = roms() else { return };
    let program = Program::new(&roms).unwrap();
    let mut rng = Rng(0x95776959);
    // Session misses reverse movement, timer boundaries and many exits.
    for native in start_prompts::HANDLERS {
        for case in 0..128 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let t = tasks::spawn_keep(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            let r = &mut m.ram;
            r.set_w(tasks::BLOCKS + 98, rng.below(2) as u16);
            r.set_w(0x406ee2, if rng.chance(70) { 8 } else { 9 });
            r.set_w(0x406ef8, rng.below(20) as u16);
            r.set_w(t + 32, [0, 16, 128, 240][rng.below(4) as usize]);
            r.set_w(
                t + 36,
                [-300i16, -295, 0, 256][rng.below(4) as usize] as u16,
            );
            r.set_w(t + 58, [0, 64, 32760, 65535][rng.below(4) as usize]);
            r.set_w(t + 60, if rng.chance(50) { 32 } else { (-32i16) as u16 });
            r.set_w(t + 62, rng.below(96) as u16);
            r.set_w(t + 66, rng.below(256) as u16);
            r.set_w(t + 74, [0, 1, 15, 16, 17][rng.below(5) as usize]);
            r.set_w(t + 76, rng.below(64) as u16);
            r.set_w(t + 94, rng.below(5) as u16);
            r.set_w(t + 120, [22, 63, 64, 128][rng.below(4) as usize]);
            r.set_w(t + 124, rng.below(256) as u16);
            let mut regs = Registers::default();
            regs.a[5] = t;
            regs.d[0] = t;
            regs.d[1] = rng.bits() as u32;
            m.residue.d[1] = regs.d[1];
            let original = OracleTasks::new(&roms).simulate(&m, native.address, regs);
            let mut ours = m.clone();
            (native.run)(&mut ours, &program, t);
            assert_eq!(
                ours.residue.d[1], original.registers.d[1],
                "outgoing D1 entry {:x} case {case}",
                native.address
            );
            let diffs = compare_routine(&roms, &m, native.address, t, |m| {
                (native.run)(m, &program, t)
            });
            assert!(
                diffs.is_empty(),
                "entry {:x} case {case}: {diffs:?}",
                native.address
            );
        }
    }
}

#[test]
fn transformation_boundaries_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::transformation;
    let Some(roms) = roms() else { return };
    let program = Program::new(&roms).unwrap();
    let mut rng = Rng(0x9555234);
    for (entry, run) in [
        (
            0x953c8,
            transformation::begin as pacman_arrangement::Handler,
        ),
        (0x953e4, transformation::animate),
        (0x95552, transformation::particle),
        (0x90a78, transformation::pulse),
    ] {
        // Random stale locals, both player palettes, terminal animation,
        // pulse clipping, and exhausted task pool are absent in the session.
        for case in 0..256 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let t = tasks::spawn_keep(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            if case % 16 == 0 {
                while tasks::spawn_keep(&mut m.ram, t, 3).is_some() {}
                m.ram.set_w(t + 16, 0);
            }
            let r = &mut m.ram;
            r.set_w(
                t + 74,
                if entry == 0x95552 {
                    rng.below(13) as u16
                } else {
                    rng.below(39) as u16
                },
            );
            r.set_b(t + 78, [0, 1, 2, 128][rng.below(4) as usize]);
            r.set_w(t + 96, [0, 1, 56, 57, 127, 128, 200][rng.below(7) as usize]);
            r.set_b(t + 54, rng.below(2) as u8);
            r.set_l(0x406b62, 0x408100);
            r.set_b(0x408100, 4);
            r.set_b(0x408101, 5);
            m.residue.d[1] = if rng.chance(50) { 0x8000_0000 } else { 0 };
            m.residue.d[3] = rng.bits() as u32;
            let mut oracle = OracleTasks::new(&roms);
            oracle.registers.d = m.residue.d;
            let mut reference = m.clone();
            oracle.run_handler(&mut reference, entry, t);
            run(&mut m, &program, t);
            assert_eq!(
                m.residue.d[3], oracle.registers.d[3],
                "transformation {entry:x} case {case} D3"
            );
            use ncv2_core::system::PartialTasks;
            let mask = pacman_arrangement::Game::new(&roms)
                .unwrap()
                .read_anywhere();
            let wrong = m
                .residue
                .differing(&ncv2_testkit::residue_of(&oracle.registers), &mask);
            assert!(
                wrong.is_empty(),
                "transformation {entry:x} case {case}: {wrong:x?}"
            );
            let diffs = machine_differences(&m, &reference, 16);
            assert!(diffs.is_empty(), "entry {entry:x} case {case}: {diffs:?}");
        }
    }
}

#[test]
fn player_score_uncovered_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::player_score;
    let Some(roms) = roms() else { return };
    let program = Program::new(&roms).unwrap();
    let mut rng = Rng(0x906a0906);
    for case in 0..128 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        m.ram.set_b(t + 46, rng.below(2) as u8);
        m.ram.set_w(root::vars::PHASE, [4, 20, 0, 8][case % 4]);
        m.ram.set_w(global(182), (case % 3 == 0) as u16);
        m.ram.set_w(root::vars::FRAMES, rng.below(64) as u16);
        if case % 4 == 1 && case % 3 == 0 {
            tasks::spawn(&mut m.ram, t, 3).unwrap();
        }
        for offset in [50, 54] {
            let mut bcd = 0;
            for _ in 0..8 {
                bcd = (bcd << 4) | rng.below(10) as u32;
            }
            m.ram.set_l(t + offset, bcd);
        }
        for offset in [80, 82, 84] {
            m.ram.set_w(t + offset, rng.below(65536) as u16);
        }
        let diffs = compare_routine(&roms, &m, 0x906a0, t, |m| {
            player_score::display(m, &program, t)
        });
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
    }
}

#[test]
fn player_spawn_uncovered_paths_match_original() {
    // Session misses player two, the five-life clamp, diagnostic dispatch,
    // the both-playing coordinate branch, and allocation failure.
    use ncv2_core::system::tasks;
    use pacman_arrangement::player_start;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x9042e);
    for case in 0..128 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        m.ram.set_b(t + 46, (case % 2) as u8);
        m.ram.set_w(t + 78, rng.below(10) as u16);
        m.ram.set_w(global(182), (case % 3 == 0) as u16);
        m.ram.set_b(0x406eec, rng.below(3) as u8);
        m.ram.set_b(0x406eed, rng.below(3) as u8);
        m.ram.set_l(0x406ea4, 0x408100);
        m.ram.set_l(0x406b62, 0x408200);
        if case % 7 == 0 {
            m.ram.set_w(tasks::vars::LIVE, tasks::MAX_LIVE);
        }
        m.ram.set_w(0x406ee2, [0xfffe, 0xffff, 8, 2][case % 4]);
        for (entry, run) in [
            (
                0x9042e,
                player_start::spawn_player as pacman_arrangement::Handler,
            ),
            (0x90314, player_start::erase),
        ] {
            let diffs = compare_routine(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "entry {entry:x} case {case}: {diffs:?}");
        }
    }
}

#[test]
fn player_start_uncovered_paths_match_original() {
    // Session misses continuing-player initialization, player two, the
    // repeat-start statistics event, and several sound/spawn branches.
    use ncv2_core::system::{stats, tasks};
    use pacman_arrangement::player_start;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x900d4);
    for case in 0..192 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        stats::reset_queue(&mut m.ram);
        let player = (case % 2) as u32;
        m.ram.set_b(t + 46, player as u8);
        m.ram.set_w(t + 76, rng.below(4) as u16);
        m.ram.set_w(global(182), (case % 5 == 0) as u16);
        m.ram
            .set_w(global(218) + 2 * player, (case % 3 != 0) as u16);
        m.ram.set_w(0x406ee2, [0, 8, 2, 0xfffe][case % 4]);
        m.ram.set_w(0x406ee4, rng.below(3) as u16);
        m.ram.set_b(0x406eec, rng.below(2) as u8);
        m.ram.set_b(0x406eed, rng.below(2) as u8);
        m.ram.set_l(0x406ede, 0x408300);
        m.ram.set_l(0x406ea4, 0x408100);
        m.ram.set_l(0x406b62, 0x408200);
        if case % 7 == 0 {
            m.ram.set_w(tasks::vars::LIVE, tasks::MAX_LIVE);
        }
        let diffs = compare_routine(&roms, &m, 0x900d4, t, |m| player_start::start(m, &p, t));
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
    }
}

#[test]
fn round_setup_alternate_rounds_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::{round_banner, round_setup};
    let Some(roms) = roms() else {
        return;
    };
    let program = Program::new(&roms).unwrap();
    let mut rng = Rng(0x9ddc6e1e4);
    for case in 0..96 {
        let mut machine = random_machine(&mut rng, 0);
        machine.residue.d[3] = rng.bits() as u32;
        tasks::init(&mut machine.ram);
        let task = tasks::spawn(&mut machine.ram, tasks::BLOCKS, 2).unwrap();
        machine
            .ram
            .set_w(task + 40, if case % 7 == 0 { 2 } else { 1 });
        machine.ram.set_w(0x406ee4, 1 + (case % 23) as u16);
        machine.ram.set_w(global(258), (case % 5) as u16);
        machine.ram.set_w(global(182), (case % 3 == 0) as u16);
        for at in [0x406ffa, 0x406ffc] {
            machine.ram.set_w(at, rng.below(5) as u16);
        }
        let diffs = compare_round(&roms, &machine, 0x9ddc6, task, |m| {
            round_setup::init(m, &program, task)
        });
        assert!(diffs.is_empty(), "setup {case}: {diffs:#?}");
        machine.ram.set_w(task + 40, 1);
        round_setup::init(&mut machine, &program, task);
        let diffs = compare_round(&roms, &machine, 0x9e1e4, task, |m| {
            round_setup::screen(m, &program, task)
        });
        assert!(diffs.is_empty(), "screen {case}: {diffs:#?}");
        round_setup::screen(&mut machine, &program, task);
        machine.ram.set_w(0x408054, 0xffff);
        let diffs = compare_round(&roms, &machine, 0x9e9ca, task, |m| {
            round_banner::init(m, &program, task)
        });
        assert!(diffs.is_empty(), "banner {case}: {diffs:#?}");
    }
}

#[test]
fn round_banner_stream_boundaries_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::round_banner;
    let Some(roms) = roms() else {
        return;
    };
    let program = Program::new(&roms).unwrap();
    let mut rng = Rng(0x9ece4);
    for case in 0..240 {
        let mut machine = random_machine(&mut rng, 0);
        tasks::init(&mut machine.ram);
        let task = tasks::spawn(&mut machine.ram, tasks::BLOCKS, 2).unwrap();
        let demo = case % 3 == 0;
        let round = if case % 3 == 1 { 23 } else { 1 };
        machine.ram.set_w(global(182), u16::from(demo));
        machine.ram.set_w(0x406ee4, round);
        machine.ram.set_w(0x408054, 65535);
        machine.ram.set_w(0x406b02, 0x8080);
        machine.ram.set_w(task + 42, rng.below(12) as u16);
        machine.ram.set_w(task + 74, 2 * (case % 6) as u16);
        machine
            .ram
            .set_b(task + 78, [0, 1, 2, 127, 128, 255][case % 6]);
        machine
            .ram
            .set_b(task + 79, [0, 124, 125, 127, 128, 255][(case / 6) % 6]);
        machine.ram.set_w(task + 120, 80 + 18 * rng.below(5) as u16);
        machine.ram.set_w(task + 124, 0);
        machine.ram.set_w(task + 126, 7);
        if case % 4 == 0 {
            while tasks::spawn(&mut machine.ram, tasks::BLOCKS, 3).is_some() {}
        }
        let diffs = compare_round(&roms, &machine, 0x9ece4, task, |m| {
            round_banner::emit(m, &program, task)
        });
        assert!(diffs.is_empty(), "emit {case}: {diffs:#?}");
    }
}

#[test]
fn special_round_renderer_matches_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::{round_setup, round_video};
    let Some(roms) = roms() else {
        return;
    };
    let program = Program::new(&roms).unwrap();
    let mut rng = Rng(0xbaad8);
    for case in 0..16 {
        let mut machine = random_machine(&mut rng, 0);
        tasks::init(&mut machine.ram);
        let task = tasks::spawn(&mut machine.ram, tasks::BLOCKS, 2).unwrap();
        machine.ram.set_w(0x406ee4, 1);
        machine.ram.set_w(task + 40, 1);
        machine.ram.set_w(global(258), 1);
        machine.ram.set_w(global(182), 0);
        round_setup::init(&mut machine, &program, task);
        machine.ram.set_w(0x408028, (case % 2) as u16);
        // Real decoded maze bytes provide valid renderer table indices;
        // also exercise adjacency stamps with valid alternate tile selectors.
        for i in 0..1216 {
            let at = 0x407012 + i;
            let code = machine.ram.b(at);
            machine.ram.set_b(
                at,
                (if case % 4 < 2 {
                    code & 248
                } else {
                    [0, 8, 16, 16, 16, 48, 56, 128, 240][rng.below(9) as usize]
                }) | rng.below(8) as u8,
            );
        }
        machine.residue.d[3] = rng.bits() as u32;
        let mut regs = Registers {
            d: machine.residue.d,
            ..Registers::default()
        };
        regs.a[5] = task;
        regs.a[6] = 0x400800;
        let expected = OracleTasks::new(&roms).simulate(&machine, 0xbaad8, regs);
        let diffs = compare_round(&roms, &machine, 0xbaad8, task, |m| {
            round_video::special(m, &program);
            assert_eq!(
                m.residue.d[3], expected.registers.d[3],
                "special renderer case {case} D3"
            );
        });
        assert!(diffs.is_empty(), "special {case}: {diffs:#?}");
    }
}

// Optional instruction trace for the uncovered-path tests, in the same
// address-per-line format consumed by tools/re/m68k.py cover.
fn compare_round(
    roms: &ncv2_rom::RomSet,
    machine: &Machine,
    entry: u32,
    task: u32,
    native: impl FnOnce(&mut Machine),
) -> Vec<String> {
    if let Some(path) = std::env::var_os("NCV2_ROUTINE_COVERAGE") {
        use std::io::Write;
        let mut board = ncv2_oracle::Board::new(&roms.maincpu);
        board.ram.copy_from_slice(machine.ram.image());
        board.vdp = machine.vdp.clone();
        board.eeprom.copy_from_slice(&machine.eeprom[..]);
        board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
        let mut registers = Registers {
            sr: 0x2000,
            ..Registers::default()
        };
        registers.a[5] = task;
        registers.d[0] = task;
        let outcome = board.call(entry, registers).expect("coverage oracle call");
        assert!(outcome.faults.is_empty());
        let lines: String = board.visited.iter().map(|pc| format!("{pc:x}\n")).collect();
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap()
            .write_all(lines.as_bytes())
            .unwrap();
    }
    if matches!(
        entry,
        0x94fc6 | 0x88384 | 0x9ddc6 | 0x9e1e4 | 0x9e9ca | 0x9f03c
    ) {
        let mut registers = Registers {
            d: machine.residue.d,
            ..Registers::default()
        };
        registers.a[..7].copy_from_slice(&machine.residue.a);
        registers.a[5] = task;
        registers.a[6] = 0x400800;
        registers.d[0] = task;
        let expected = OracleTasks::new(roms).simulate(machine, entry, registers);
        let mut ours = machine.clone();
        native(&mut ours);
        if matches!(entry, 0x88384 | 0x94fc6 | 0x9e1e4 | 0x9e9ca | 0x9f03c) {
            assert_eq!(
                ours.residue.d[3], expected.registers.d[3],
                "{entry:x}: forwarded D3"
            );
        }

        use ncv2_core::system::PartialTasks;
        let mask = pacman_arrangement::Game::new(roms).unwrap().read_anywhere();
        let wrong = ours
            .residue
            .differing(&ncv2_testkit::residue_of(&expected.registers), &mask);
        assert!(wrong.is_empty(), "outgoing residue {entry:x}: {wrong:x?}");
        let mut reference = machine.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        reference.eeprom.copy_from_slice(&expected.eeprom);
        if let Some(bank) = expected.gfx_bank {
            reference.gfx_bank = bank;
        }
        machine_differences(&ours, &reference, 16)
    } else {
        compare_routine(roms, machine, entry, task, native)
    }
}

#[test]
fn round_spawn_exhaustion_matches_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::{round_banner, round_setup};
    let Some(roms) = roms() else {
        return;
    };
    let program = Program::new(&roms).unwrap();
    let mut rng = Rng(0x33509e);
    for slots in 0..24 {
        let mut machine = random_machine(&mut rng, 0);
        tasks::init(&mut machine.ram);
        let task = tasks::spawn(&mut machine.ram, tasks::BLOCKS, 2).unwrap();
        machine
            .ram
            .set_w(0x406ee4, if slots % 2 == 0 { 3 } else { 12 });
        machine.ram.set_w(task + 40, 1);
        machine.ram.set_w(global(258), 1);
        machine.ram.set_w(global(182), 0);
        round_setup::init(&mut machine, &program, task);
        machine.ram.set_l(0x4079c2, 0x0101);
        for i in 0..12 {
            machine
                .ram
                .set_w(0x407992 + 2 * i, 224 + rng.below(224) as u16);
        }
        let mut allocated = Vec::new();
        while let Some(t) = tasks::spawn(&mut machine.ram, tasks::BLOCKS, 3) {
            allocated.push(t);
        }
        for _ in 0..slots {
            tasks::kill(&mut machine.ram, allocated.pop().unwrap()).unwrap();
        }
        if slots > 0 {
            let diffs = compare_round(&roms, &machine, 0x9e1e4, task, |m| {
                round_setup::screen(m, &program, task)
            });
            assert!(diffs.is_empty(), "screen slots {slots}: {diffs:#?}");
        }
        machine.ram.set_l(0x406b62, 0xa73d2);
        machine.ram.set_w(0x408054, 65535);
        if slots == 0 {
            machine.ram.set_w(0x406ee4, 12);
        }
        let diffs = compare_round(&roms, &machine, 0x9e9ca, task, |m| {
            round_banner::init(m, &program, task)
        });
        assert!(diffs.is_empty(), "banner slots {slots}: {diffs:#?}");
    }
    for slots in 0..2 {
        let mut machine = random_machine(&mut rng, 0);
        tasks::init(&mut machine.ram);
        let task = tasks::spawn(&mut machine.ram, tasks::BLOCKS, 2).unwrap();
        machine.ram.set_w(task + 40, 1);
        machine.ram.set_w(0x406ee4, 1);
        machine.ram.set_w(global(258), 1);
        machine.ram.set_w(global(182), 0);
        let mut allocated = Vec::new();
        while let Some(t) = tasks::spawn(&mut machine.ram, tasks::BLOCKS, 3) {
            allocated.push(t);
        }
        for _ in 0..slots {
            tasks::kill(&mut machine.ram, allocated.pop().unwrap()).unwrap();
        }
        let diffs = compare_round(&roms, &machine, 0x9ddc6, task, |m| {
            round_setup::init(m, &program, task)
        });
        assert!(diffs.is_empty(), "setup slots {slots}: {diffs:#?}");
    }
}

#[test]
fn banner_ramp_inherited_sign_matches_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::round_banner;
    let Some(roms) = roms() else {
        return;
    };
    let program = Program::new(&roms).unwrap();
    let mut rng = Rng(0x9ece4128);
    let mut oracle = OracleTasks::new(&roms);
    for case in 0..16 {
        let mut machine = random_machine(&mut rng, 0);
        tasks::init(&mut machine.ram);
        let task = tasks::spawn(&mut machine.ram, tasks::BLOCKS, 2).unwrap();
        tasks::spawn(&mut machine.ram, task, 3).unwrap();
        machine.ram.set_l(0x406b62, 0xa73d2 + 64 * (case % 4));
        machine.ram.set_w(0x408054, 0);
        machine.ram.set_w(0x406b02, 0);
        machine.ram.set_b(task + 79, 125);
        machine.ram.set_b(task + 78, 10);
        machine.ram.set_w(global(182), (case % 2) as u16);
        machine.residue.d[1] = if case & 4 == 0 { 0 } else { 0x80000000 };
        machine.residue.d[3] = rng.bits() as u32;
        oracle.registers.d = machine.residue.d;
        let mut reference = machine.clone();
        oracle.run_handler(&mut reference, 0x9ece4, task);
        round_banner::emit(&mut machine, &program, task);
        let diffs = machine_differences(&machine, &reference, 16);
        assert!(diffs.is_empty(), "sign case {case}: {diffs:#?}");
        assert_eq!(machine.residue.d[1], oracle.registers.d[1]);
        assert_eq!(machine.residue.d[3], oracle.registers.d[3]);
    }
}

#[test]
fn player_turn_uncovered_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::player_turn;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x908b4909);
    let mut oracle = OracleTasks::new(&roms);
    for case in 0..256 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        let r = &mut m.ram;
        r.set_b(t + 54, (case % 2) as u8);
        r.set_b(t + 64, rng.below(16) as u8);
        r.set_b(t + 65, rng.below(4) as u8);
        r.set_b(t + 71, [0, 4, 0x81, 0x85][case % 4]);
        r.set_w(t + 74, 2 * rng.below(8) as u16);
        r.set_w(t + 76, [0, 1, 2, 4][case % 4]);
        r.set_w(t + 120, 2 * rng.below(8) as u16);
        r.set_w(t + 96, rng.below(181) as u16);
        r.set_w(t + 58, [0, 0xffff, 256][case % 3]);
        r.set_l(t + 112, if case % 3 == 0 { 0x909b4 } else { 0x90b4e });
        r.set_b(0x406eea, (case / 3 % 2) as u8);
        r.set_l(0x406b62, 0x408100);
        r.set_b(0x408100, 4);
        r.set_b(0x408101, 5);
        r.set_w(0x406e66, (case % 16) as u16);
        if case % 17 == 0 {
            r.set_w(tasks::vars::LIVE, tasks::MAX_LIVE);
        }
        for (entry, run) in [
            (0x908b4, player_turn::begin as pacman_arrangement::Handler),
            (0x9090c, player_turn::animate),
            (0x909b4, player_turn::resume),
        ] {
            let diffs = compare_routine(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "entry {entry:x} case {case}: {diffs:?}");
            if entry == 0x909b4 {
                let mut registers = Registers::default();
                registers.a[5] = t;
                registers.a[6] = 0x400800;
                for d in &mut registers.d {
                    *d = rng.bits() as u32;
                }
                let expected = oracle.simulate(&m, entry, registers);
                let mut native = m.clone();
                native.residue.d = registers.d;
                run(&mut native, &p, t);
                for index in [1, 4, 5, 7] {
                    assert_eq!(
                        native.residue.d[index], expected.registers.d[index],
                        "resume case {case} D{index}"
                    );
                }
            }
        }
    }
}

#[test]
fn player_trail_matches_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x95f10);
    for i in 0..400 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_w(t + 90, [0, 1, 60, 420, 600, 65535][i % 6]);
        m.ram.set_w(0x406e66, i as u16);

        let speed = [0, 375, 376, 65535][i % 4];
        let mut regs = Registers::default();
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        regs.d[0] = speed as u32;
        let expected = oracle.simulate(&m, 0x95f10, regs);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        pacman_arrangement::player_effects::trail(&mut m, &p, t, speed);
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {i}: {diffs:#?}");
    }
}

#[test]
fn player_burst_matches_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x95b08);
    for i in 0..80 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        if i % 5 != 4 {
            m.ram
                .set_w(tasks::vars::LIVE, tasks::MAX_LIVE - (i % 5) as u16);
        }
        let mut regs = Registers::default();
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        for d in &mut regs.d {
            *d = u32::from(rng.bits() as u16);
        }
        let expected = oracle.simulate(&m, 0x95b08, regs);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        pacman_arrangement::player_effects::burst(
            &mut m,
            t,
            regs.d[1] as u16,
            regs.d[2] as u16,
            regs.d[3] as u8,
        );
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {i}: {diffs:#?}");
    }
}

#[test]
fn player_tile_effect_matches_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x936f0);
    for i in 0..100 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_l(0x406e6c, tasks::BLOCKS);
        m.ram.set_l(0x406b62, 0x406c00);

        let mut regs = Registers::default();
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        regs.a[2] = 0x4074d2;
        regs.d[0] = 1 + (i % 100) as u32;
        regs.d[2] = u32::from(rng.bits() as u16 & 1023);
        let expected = oracle.simulate(&m, 0x936f0, regs);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        pacman_arrangement::player_effects::tile_effect(
            &mut m,
            &p,
            t,
            regs.d[0] as u16,
            regs.d[2] as u16,
            regs.a[2],
        );
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {i}: {diffs:#?}");
    }
}

#[test]
fn ghost_release_uncovered_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::ghost_entry;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x88856889);
    for case in 0..192 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let old = tasks::spawn(&mut m.ram, t, 3).unwrap();
        m.ram.set_l(0x406e8c, old);
        m.ram.set_l(0x406ea0, 0);
        for a in [0x406f90, 0x406f94, 0x406f40] {
            m.ram.set_w(a, 0);
        }
        if case % 8 < 3 {
            m.ram.set_w([0x406f90, 0x406f94, 0x406f40][case % 8], 1);
        }
        m.ram.set_w(0x406f82, if case % 13 == 0 { 7 } else { 8 });
        m.ram.set_w(0x406f46, 1 + (case % 3) as u16);
        m.ram.set_w(0x406f74, rng.below(256) as u16);
        m.ram.set_w(0x406f76, [-256i16, 0, 64][case % 3] as u16);
        m.ram
            .set_w(0x406f78, if case % 2 == 0 { 16 } else { 0xfff0 });
        m.ram.set_l(0x406b62, 0xa73d2);
        m.ram.set_w(global(182), (case % 2) as u16);
        m.ram.set_w(global(240), ((case / 2) % 2) as u16);
        m.ram.set_b(global(195), if case % 5 == 0 { 4 } else { 0 });
        m.ram.set_w(old + 20, if case % 4 == 0 { 16 } else { 4 });
        m.ram.set_w(0x406f9a, rng.below(65536) as u16);
        for i in 0..4 {
            m.ram
                .set_l(p.l(0x8a790 + 4 * i), if case % 7 == 0 { 0 } else { old });
        }
        if case % 11 == 0 {
            m.ram.set_w(tasks::vars::LIVE, tasks::MAX_LIVE);
        }
        for (entry, run) in [
            (0x88856, ghost_entry::release as pacman_arrangement::Handler),
            (0x889e6, ghost_entry::retry),
        ] {
            let diffs = compare_round(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "entry {entry:x} case {case}: {diffs:?}");
            // Release/retry preserve D4/D5 on every exit; later ghosts read them.
            // D1's low byte can also be inherited by the following task.
            let mut oracle = OracleTasks::new(&roms);
            for reg in [1, 4, 5] {
                m.residue.d[reg] = rng.bits() as u32;
            }
            oracle.registers.d = m.residue.d;
            let mut reference = m.clone();
            oracle.run_handler(&mut reference, entry, t);
            let mut native = m.clone();
            run(&mut native, &p, t);
            for reg in [1, 4, 5] {
                assert_eq!(
                    native.residue.d[reg], oracle.registers.d[reg],
                    "D{reg} entry {entry:x} case {case}"
                );
            }
        }
    }
}

#[test]
fn ghost_setup_uncovered_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::ghost_entry;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x88384);
    for case in 0..128 {
        let mut m = random_machine(&mut rng, 0);
        m.residue.d[3] = rng.bits() as u32;
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        m.ram.set_w(0x406ee4, if case % 8 == 0 { 23 } else { 1 });
        m.ram.set_w(t + 124, if case % 7 == 0 { 2 } else { 1 });
        m.ram.set_l(0x406b62, 0xa73d2);
        m.ram.set_w(0x406f82, 0);
        for i in 0..1216 {
            m.ram.set_b(0x407012 + i, (rng.byte() & 7) | 16);
        }
        let at = 32 + rng.below(1100) as u32;
        if case % 2 == 0 {
            m.ram.set_b(0x407012, 224);
        }
        m.ram.set_b(0x407012 + at, 240);
        if case % 9 < 5 {
            let slots = case % 9;
            let mut blocks = Vec::new();
            while let Some(c) = tasks::spawn(&mut m.ram, t, 3) {
                blocks.push(c);
            }
            for _ in 0..slots {
                tasks::kill(&mut m.ram, blocks.pop().unwrap()).unwrap();
            }
        }
        let diffs = compare_round(&roms, &m, 0x88384, t, |m| ghost_entry::setup(m, &p, t));
        assert!(diffs.is_empty(), "setup {case}: {diffs:?}");
    }
}

#[test]
fn ghost_effect_allocation_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::ghost_entry;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x88bc8);
    for case in 0..96 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_l(t + 120, 0x8eb22);
        m.ram.set_b(t + 78, 0);
        m.ram.set_w(t + 32, rng.below(256) as u16);
        m.ram.set_w(t + 36, rng.below(512) as u16);
        let mut blocks = Vec::new();
        while let Some(c) = tasks::spawn(&mut m.ram, t, 3) {
            blocks.push(c);
        }
        for _ in 0..case % 3 {
            tasks::kill(&mut m.ram, blocks.pop().unwrap()).unwrap();
        }
        let diffs = compare_round(&roms, &m, 0x88bc8, t, |m| {
            ghost_entry::begin_effect(m, &p, t)
        });
        assert!(diffs.is_empty(), "effect {case}: {diffs:?}");
    }
}

#[test]
fn player_movement_uncovered_paths_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x90b4e);
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut covered = std::collections::BTreeSet::new();
    // Broad missing-path states, then item/bumper matrices, shared slope
    // completions, corner limits, and the remaining arithmetic boundaries.
    // At most a handful of tasks are live, including all effect children.
    for case in 0..2390 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
        let r = &mut m.ram;
        r.set_l(t + 28, 0x90b4e);
        r.set_l(0x406e6c, tasks::BLOCKS);
        r.set_l(0x406b62, 0x406c00);
        for i in 0..32 {
            r.set_b(0x406c00 + i, (i % 8) as u8);
        }
        for at in [
            0x406e70, 0x406e74, 0x406e78, 0x406e7c, 0x406e80, 0x406e84, 0x406e88,
        ] {
            r.set_l(at, 0);
        }
        r.set_l(0x406eb0, 0x406c40);
        for i in 0..256 {
            r.set_b(0x406c40 + i, [16, 23, 25, 28, 31][rng.below(5) as usize]);
        }
        for i in 0..5 {
            r.set_w(0x406f4a + i * 2, [256, 311, 376, 432, 496][i as usize]);
        }
        for (at, v) in [
            (0x406f52, 8),
            (0x406f54, 496),
            (0x406ee2, 0),
            (0x406eec, 257),
            (0x406f90, 0),
            (0x406f92, 120),
            (0x406f94, 0),
            (0x406fc8, 0),
            (0x406ec2, 0),
            (0x4008b6, 0),
        ] {
            r.set_w(at, v);
        }
        r.set_b(0x4008c3, rng.below(8) as u8);
        r.set_w(0x406efc, rng.below(2) as u16);
        r.set_l(parent + 64, 0x09999999);
        r.set_l(parent + 50, 0x00009990);
        r.set_l(parent + 58, 0x00009000);
        r.set_w(t + 32, 64 + rng.below(128) as u16);
        r.set_w(t + 34, rng.bits() as u16);
        r.set_w(t + 36, (-64i16 - rng.below(160) as i16) as u16);
        r.set_w(t + 38, rng.bits() as u16);
        r.set_w(t + 42, 8);
        r.set_w(
            t + 58,
            [0, 120, 256, 311, 376, 432, 496, 768, 1255][rng.below(9) as usize],
        );
        r.set_b(t + 54, rng.below(2) as u8);
        r.set_b(t + 55, 1);
        r.set_b(t + 64, rng.below(4) as u8);
        r.set_b(t + 65, rng.below(4) as u8);
        r.set_b(t + 70, 1 + rng.below(2) as u8);
        r.set_b(t + 71, [0, 1, 4, 128, 129, 133][rng.below(6) as usize]);
        r.set_w(t + 60, [0, 1, 65535][rng.below(3) as usize]);
        r.set_w(t + 62, [0, 1, 65535][rng.below(3) as usize]);
        r.set_w(t + 80, 1024);
        r.set_w(t + 82, 1024);
        r.set_b(t + 85, rng.below(3) as u8 | ((rng.below(2) as u8) * 32));
        r.set_b(t + 88, rng.below(3) as u8);
        r.set_b(t + 89, [0, 1, 2, 30, 46, 58][rng.below(6) as usize]);
        r.set_w(t + 90, rng.below(60) as u16);
        r.set_w(t + 92, [0, 4, 16][rng.below(3) as usize]);
        r.set_w(t + 96, [0, 1, 30, 120, 240][rng.below(5) as usize]);
        r.set_b(0x400824, rng.below(16) as u8);
        r.set_b(0x400826, rng.below(16) as u8);
        for i in 0..1216 {
            r.set_b(
                0x407012 + i,
                if rng.chance(if case >= 512 { 70 } else { 10 }) {
                    0
                } else {
                    (rng.below(32) as u8) * 8 + 1 + rng.below(2) as u8
                },
            );
            r.set_b(0x4074d2 + i, 0);
        }
        // Sparse, internally consistent item records and tile positions.
        for i in 0..48 {
            let tile = rng.below(1024) as u32;
            r.set_b(0x4074d2 + tile, (i + 1) as u8);
            r.set_w(0x407a4c + i * 6, [0, 32, 64, 96][rng.below(4) as usize]);
            r.set_l(
                0x407a4e + i * 6,
                (((!tile) & 31) << 24) | ((tile & !31) << 3),
            );
        }
        r.set_w(0x407a48, 48);
        if case >= 512 {
            r.set_w(0x406f90, if case & 1 == 0 { 120 } else { 0 });
            r.set_w(
                t + 58,
                [0xff00, 0xfff8, 0xffff, 1, 8, 255, 1260, 376][case % 8],
            );
            r.set_w(t + 32, [16, 240, 0, 255, 128, 129, 130, 131][case % 8]);
            r.set_l(0x406e80, t);
            r.set_b(t + 64, [0, 2, 16, 18, 48, 50, 1, 3][case % 8]);
            r.set_b(t + 89, 0);
            if case & 16 != 0 {
                r.set_w(t + 80, r.w(t + 32).wrapping_add((case % 8) as u16));
                r.set_w(t + 82, r.w(t + 36).wrapping_sub((case % 8) as u16));
            }
        }

        if (768..1024).contains(&case) {
            r.set_w(t + 80, r.w(t + 32));
        }
        if case >= 1024 {
            r.set_w(0x406f90, if case & 16 != 0 { 120 } else { 0 });
            r.set_b(t + 64, 0);
            r.set_w(t + 60, 0);
            r.set_w(t + 62, 0);
            r.set_w(t + 96, 0);
            r.set_b(0x400824, 0);
            r.set_b(0x400826, 0);
            r.set_b(t + 89, 0);
            r.set_l(t + 32, 128 << 16);
            r.set_l(t + 36, (-128i32 as u32) << 16);
            for i in 0..1216 {
                r.set_b(0x407012 + i, 1);
                r.set_b(0x4074d2 + i, 0);
            }
            let tile = 16 + 128 * 4;
            r.set_b(0x4074d2 + tile, 1);
            r.set_w(0x407a4c, ((case % 4) * 32) as u16);
            r.set_l(0x407a4e, (((!tile) & 31) << 24) | ((tile & !31) << 3));
            r.set_w(0x407a48, 2);
            r.set_w(0x406fc8, if case % 4 == 0 { 0x9999 } else { 0 });
            r.set_l(0x406e70, t);
            r.set_l(0x406e74, t);
            r.set_w(t + 46, (case % 128) as u16);
            if case & 8 != 0 {
                r.set_l(parent + 64, 0);
                r.set_l(parent + 68, 0x406d40);
                r.set_l(0x406d40, 0x99999999);
            }
        }
        if (1280..1536).contains(&case) {
            let arm = (case - 1280) % 32;
            let direction = ((case - 1280) / 32) % 4;
            let vertical = case >= 1408;
            r.set_l(t + 32, 128 << 16);
            r.set_l(t + 36, (-128i32 as u32) << 16);
            r.set_w(t + 58, 311);
            r.set_b(t + 64, direction as u8);
            r.set_b(t + 65, direction as u8);
            r.set_w(t + 60, u16::from(!vertical));
            r.set_w(t + 62, u16::from(vertical));
            r.set_w(t + 80, 1024);
            r.set_w(t + 82, 1024);
            r.set_w(t + 92, 0);
            r.set_w(t + 96, 0);
            r.set_b(t + 89, 0);
            r.set_b(t + 88, 0);
            r.set_b(0x400824, 0);
            r.set_b(0x400826, 0);
            for i in 0..1216 {
                r.set_b(0x407012 + i, 1);
                r.set_b(0x4074d2 + i, 0);
            }
            r.set_b(
                0x407012 + if vertical { 560 } else { 529 },
                (arm * 8 + 1) as u8,
            );
        }
        if case < 1536 && case % 32 == 0 {
            r.set_w(0x406ee2, 4);
        }
        if case < 1536 && case % 32 == 1 {
            r.set_b(t + 55, 0);
        }
        if case % 32 == 2 {
            r.set_w(0x406fc8, 0x9999);
        }
        if case >= 1024 && case % 4 == 2 {
            let mut next = 0;
            for i in 0..4 {
                let ghost = tasks::spawn(&mut m.ram, parent, 3).unwrap();
                m.ram.set_l(ghost + 116, next);
                m.ram.set_b(ghost + 54, i);
                m.ram
                    .set_b(ghost + 55, if case & 16 != 0 { 255 } else { 0 });
                m.ram.set_w(ghost + 20, if i & 1 == 0 { 32 } else { 0 });
                next = ghost;
            }
            m.ram.set_l(0x406e88, next);
        }
        // Exercise the shared slope tails after their first frame: their
        // completion branches cannot run on the entry frame from 0x90b4e.
        let entry = if case == 2389 {
            0x90b4e
        } else if case >= 2261 {
            0x91b90
        } else if case == 2260 {
            0x90b4e
        } else if case >= 2252 {
            0x921fe
        } else if case >= 2240 {
            [
                0x9200c, 0x9200c, 0x9200c, 0x91e88, 0x91cec, 0x91cec, 0x90b4e, 0x90b4e, 0x90b4e,
                0x91cec, 0x91cec, 0x91e88,
            ][case - 2240]
        } else if case >= 2176 {
            0x90b4e
        } else if case >= 1792 {
            0x92a0c
        } else if case >= 1536 {
            [0x91cec, 0x91e88, 0x9200c][case % 3]
        } else {
            0x90b4e
        };
        if case >= 1536 {
            let r = &mut m.ram;
            r.set_l(t + 28, if entry == 0x92a0c { 0x90b4e } else { entry });
            r.set_l(t + 32, (128 << 16) | u32::from(rng.bits() as u16));
            r.set_l(
                t + 36,
                ((-128i32 as u32) << 16) | u32::from(rng.bits() as u16),
            );
            r.set_w(t + 58, [120, 311, 432, 1255][case % 4]);
            r.set_w(t + 60, [0, 1, 65535][(case / 4) % 3]);
            r.set_w(t + 62, [0, 1, 65535][(case / 12) % 3]);
            r.set_w(t + 66, 128 + (case % 3) as u16);
            r.set_w(t + 68, (-128i16 + (case % 3) as i16) as u16);
            r.set_w(t + 102, 128);
            r.set_w(t + 104, (-128i16) as u16);
            r.set_w(t + 80, if case & 16 != 0 { 128 } else { 1024 });
            r.set_w(
                t + 82,
                if case & 32 != 0 {
                    (-128i16) as u16
                } else {
                    1024
                },
            );
            r.set_b(t + 89, 0);
            r.set_b(0x400824, 2);
            r.set_b(0x400826, 2);
            r.set_b(t + 64, [0, 2, 16, 18, 48, 50, 1, 3][case % 8]);
            r.set_b(t + 65, (case % 4) as u8);
            r.set_w(t + 56, [0, 4, 8, 16][case % 4]);
            r.set_w(0x408032, [0, 1, 65535][case % 3]);
            r.set_w(0x408034, [0, 1, 65535][(case / 3) % 3]);
            r.set_l(0x40803a, r.l(t + 32));
            r.set_l(0x40803e, r.l(t + 36));
            r.set_w(0x408036, 7);
            r.set_w(0x408038, 7);
            if entry == 0x92a0c {
                let n = case - 1792;
                r.set_w(t + 60, [0, 1, 65535][n % 3]);
                r.set_w(t + 62, [0, 1, 65535][(n / 3) % 3]);
                r.set_w(0x408032, [0, 1, 65535][(n / 9) % 3]);
                r.set_w(0x408034, [0, 1, 65535][(n / 27) % 3]);
                r.set_b(t + 65, ((n / 81) % 8) as u8);
                r.set_w(t + 32, 128 + (n % 2) as u16);
                r.set_w(t + 36, (-128i16 + (n % 2) as i16) as u16);
                r.set_w(t + 80, 1024);
                r.set_w(t + 82, 1024);
                if n & 4 != 0 {
                    r.set_b(0x407012 + 528, 0);
                }
                for offset in [496, 497, 499, 560, 561, 563] {
                    r.set_b(0x407012 + offset, if n & 8 != 0 { 0 } else { 1 });
                }
                if n >= 324 {
                    r.set_w(t + 60, if n & 1 == 0 { 1 } else { 65535 });
                    r.set_w(t + 62, 65535);
                    r.set_w(0x408032, if n & 1 == 0 { 1 } else { 65535 });
                    r.set_w(0x408034, 0);
                    r.set_w(t + 32, 128 + (n % 8) as u16);
                    r.set_w(t + 36, (-128i16) as u16);
                    r.set_b(0x407012 + 496 + 16, 0);
                    r.set_b(0x407012 + 496 + 15, 1);
                    r.set_b(0x407012 + 496 + 17, 1);
                    r.set_b(0x407012 + 16 + 480, 0);
                    r.set_b(0x407012 + 15 + 480, 1);
                    r.set_b(0x407012 + 17 + 480, 1);
                }
            } else {
                r.set_w(
                    t + 66,
                    if case & 8 != 0 {
                        0
                    } else {
                        (128i16 + if case & 16 != 0 { -1 } else { 1 }) as u16
                    },
                );
                r.set_w(
                    t + 68,
                    if case & 8 != 0 {
                        0
                    } else {
                        (-128i16 + if case & 16 != 0 { -1 } else { 1 }) as u16
                    },
                );
                r.set_b(0x400824, if case & 32 != 0 { 0 } else { 1 });
                r.set_b(0x400826, if case & 32 != 0 { 0 } else { 1 });
                for i in 0..1216 {
                    r.set_b(0x407012 + i, if i % 4 == (case % 4) as u32 { 0 } else { 1 });
                }
                r.set_b(t + 70, 2);
            }
        }
        if case >= 2176 {
            let r = &mut m.ram;
            let n = case - 2176;
            r.set_l(t + 28, 0x90b4e);
            r.set_w(0x406ee2, 0);
            r.set_b(t + 55, 1);
            r.set_w(t + 96, 0);
            r.set_w(t + 92, 0);
            r.set_l(t + 32, 128 << 16);
            r.set_l(t + 36, (-128i32 as u32) << 16);
            r.set_w(t + 58, 311);
            r.set_w(t + 60, 1);
            r.set_w(t + 62, 1);
            r.set_b(t + 89, 0);
            r.set_b(t + 88, 0);
            r.set_b(t + 64, [48, 50, 16, 18][n % 4]);
            r.set_b(t + 65, 0);
            r.set_w(t + 80, 128);
            r.set_w(t + 82, 1024);
            for i in 0..1216 {
                r.set_b(0x407012 + i, 1);
                r.set_b(0x4074d2 + i, 0);
            }
            r.set_b(0x407012 + 529, 17);
            if n >= 16 {
                r.set_b(t + 64, 4);
                r.set_b(t + 89, 30);
                r.set_b(0x407012 + 529, 0);
            }
            if (16..32).contains(&n) {
                r.set_b(0x407012 + 560, 225);
            }
            if n >= 32 {
                r.set_w(t + 60, 0);
                r.set_w(t + 62, 65535);
                r.set_b(t + 64, 1);
                r.set_b(t + 65, 2);
                r.set_b(t + 89, 0);
                r.set_l(t + 36, (-132i32 as u32) << 16);
                r.set_b(0x407012 + 528, 0);
                if n >= 48 {
                    r.set_l(t + 36, ((-136i32 as u32) << 16) | 0x8000);
                    r.set_w(t + 58, 120);
                    r.set_w(t + 62, 1);
                    r.set_b(0x407012 + 560, 0);
                }
            }
        }
        if case >= 2240 {
            let r = &mut m.ram;
            let n = case - 2240;
            r.set_l(t + 28, entry);
            r.set_w(0x406ee2, 0);
            r.set_b(t + 55, 1);
            r.set_w(t + 96, 0);
            r.set_w(t + 92, 0);
            r.set_b(t + 89, 0);
            r.set_l(t + 32, 128 << 16);
            r.set_l(t + 36, (-128i32 as u32) << 16);
            r.set_w(t + 58, 311);
            r.set_w(t + 60, if n & 1 == 0 { 1 } else { 65535 });
            r.set_w(t + 62, if entry == 0x91e88 { 65535 } else { 1 });
            r.set_w(t + 66, 0);
            r.set_w(
                t + 68,
                if entry == 0x91e88 {
                    (-112i16) as u16
                } else {
                    (-144i16) as u16
                },
            );
            r.set_w(t + 102, 128);
            r.set_w(t + 104, (-128i16) as u16);
            r.set_w(t + 80, 1024);
            r.set_w(t + 82, 1024);
            for i in 0..1216 {
                r.set_b(0x407012 + i, 1);
                r.set_b(0x4074d2 + i, 0);
            }
            if n < 4 {
                r.set_b(0x407012 + 529, 0);
                r.set_b(0x407012 + 527, 0);
            }
            if n == 2 {
                r.set_w(t + 60, 65535);
                r.set_b(0x407012 + 527, 1);
                r.set_w(t + 80, 128);
                r.set_b(0x407012 + 529, 1);
            }
            if n == 4 {
                r.set_w(t + 102, 104);
            }
            if n == 5 {
                r.set_w(t + 102, 152);
            }
            if (6..9).contains(&n) {
                r.set_b(t + 70, 1);
                r.set_w(0x406f4c, if n == 8 { 1 } else { (-255i16) as u16 });
                r.set_w(t + 58, if n == 8 { 65535 } else { (-250i16) as u16 });
            }
            if n >= 9 {
                r.set_w(t + 60, 0);
                r.set_w(t + 62, 0);
                r.set_w(t + 66, 128);
                r.set_w(t + 68, (-144i16) as u16);
            }
        }
        if case >= 2252 {
            m.ram
                .set_l(t + 28, if case & 1 == 0 { 596880 } else { 598028 });
            m.ram.set_w(t + 68, 0);
            m.ram.set_w(t + 66, 0);
        }
        if case == 2260 {
            m.ram.set_w(0x406ee2, 4);
            m.ram.set_l(t + 36, 0);
        }
        if case >= 2261 {
            let r = &mut m.ram;
            r.set_l(t + 28, 0x91b90);
            r.set_b(t + 64, (case % 2) as u8);
            r.set_w(t + 60, [0, 1, 65535][case % 3]);
            r.set_w(t + 62, [0, 1, 65535][case / 3 % 3]);
            r.set_w(t + 66, [0, 127, 128, 129][case / 9 % 4]);
            r.set_w(t + 68, [0, 65407, 65408, 65409][case / 13 % 4]);
            r.set_w(t + 96, [0, 1, 60][case / 5 % 3]);
            r.set_w(t + 92, if case % 7 == 0 { 4 } else { 0 });
            r.set_w(t + 90, 120);
            r.set_w(t + 58, [75, 256, 376][case % 3]);
        }
        if case == 2389 {
            let r = &mut m.ram;
            r.set_l(t + 28, 0x90b4e);
            r.set_w(0x406ee2, 0);
            r.set_b(t + 55, 1);
            r.set_b(t + 89, 2);
            r.set_b(t + 70, 0);
            r.set_w(0x406e66, 1);
            r.set_w(tasks::vars::LIVE, tasks::MAX_LIVE);
        }
        if case == 1536 {
            m.ram.set_w(t + 60, 0);
            m.ram.set_w(t + 66, 128);
        }
        let mut regs = Registers::default();
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        regs.a[1] = entry;
        regs.d[0] = t;
        regs.d[1] = rng.bits() as u32;
        regs.d[7] = regs.d[1].rotate_left(7) & 0xffff0000;
        regs.d[3] = regs.d[1].rotate_right(5);
        m.residue.d[3] = regs.d[3];
        regs.d[4] = regs.d[1].rotate_left(13);
        regs.d[5] = regs.d[1].rotate_right(9);
        m.residue.d[4] = regs.d[4];
        m.residue.d[5] = regs.d[5];
        m.residue.d[7] = regs.d[7];
        m.residue.d[1] = regs.d[1];
        board.ram.copy_from_slice(m.ram.image());
        board.eeprom.copy_from_slice(&m.eeprom[..]);
        board.vdp = m.vdp.clone();
        let expected = board
            .call(entry, regs)
            .unwrap_or_else(|e| panic!("case {case}: {e}"));
        assert!(
            expected.faults.is_empty(),
            "case {case}: {:?}",
            expected.faults
        );

        covered.extend(board.visited.drain(..));
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        reference.vdp = board.vdp.clone();
        reference.eeprom.copy_from_slice(&board.eeprom);

        match entry {
            0x91b90 => {
                pacman_arrangement::player_movement::transitions::slope_falling(&mut m, &p, t)
            }
            0x921fe => pacman_arrangement::player_movement::collect_items(&mut m, &p, t),
            0x91cec => {
                pacman_arrangement::player_movement::transitions::slope_horizontal(&mut m, &p, t)
            }
            0x91e88 | 0x9200c => pacman_arrangement::player_movement::transitions::slope_vertical(
                &mut m,
                &p,
                t,
                entry == 0x91e88,
            ),
            0x92a0c => pacman_arrangement::player_movement::complete_movement(&mut m, &p, t),
            _ => pacman_arrangement::player_movement::movement(&mut m, &p, t),
        }
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:#?}");
        assert_eq!(
            m.residue.d[1] & 0x80000000,
            expected.registers.d[1] & 0x80000000,
            "case {case}: D1 sign"
        );
        assert_eq!(
            m.residue.d[7] & 0xffff0000,
            expected.registers.d[7] & 0xffff0000,
            "case {case}: D7 high word"
        );
        assert_eq!(
            m.residue.d[3], expected.registers.d[3],
            "case {case}: D3 at {entry:x}"
        );
        if matches!(entry, 0x91b90 | 0x91cec | 0x91e88 | 0x9200c) {
            for register in [1, 4, 5] {
                assert_eq!(
                    m.residue.d[register], expected.registers.d[register],
                    "slope case {case}: D{register}"
                );
            }
        }
        if entry == 0x90b4e {
            for register in [4, 5] {
                assert_eq!(
                    m.residue.d[register], expected.registers.d[register],
                    "movement case {case}: D{register}"
                );
            }
        }
    }
    if let Some(path) = std::env::var_os("NCV2_MOVEMENT_COVERAGE") {
        std::fs::write(
            path,
            covered
                .iter()
                .map(|pc| format!("{pc:x}\n"))
                .collect::<String>(),
        )
        .unwrap();
    }
}

#[test]
fn ghost_fall_uncovered_phases_match_original() {
    let Some(roms) = roms() else { return };
    let program = Program::new(&roms).expect("program");
    let mut rng = Rng(0x89832);
    for phase in [0, 4, 16, 20] {
        for _ in 0..8 {
            let mut m = random_machine(&mut rng, 0);
            let t = 0x400d80;
            m.ram.set_w(0x406ee2, phase);
            m.ram.set_l(t + 124, rng.bits() as u32);
            let diffs = compare_routine(&roms, &m, 0x89832, t, |m| {
                pacman_arrangement::ghost_state::falling(m, &program, t);
            });
            assert!(diffs.is_empty(), "phase {phase}: {diffs:#?}");
        }
    }
}

#[test]
fn ghost_entry_continuations_uncovered_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::ghost_entry;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x88cb888f);
    let mut oracle = OracleTasks::new(&roms);
    for case in 0..320 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
        let player = tasks::spawn(&mut m.ram, parent, 3).unwrap();
        let others: Vec<_> = (0..4)
            .map(|_| tasks::spawn(&mut m.ram, parent, 3).unwrap())
            .collect();
        let r = &mut m.ram;
        r.set_l(0x406e88, t);
        r.set_l(0x406e8c, others[3]);
        r.set_l(t + 116, others[0]);
        for (i, &ghost) in others.iter().enumerate() {
            r.set_l(ghost + 116, others.get(i + 1).copied().unwrap_or(0));
            r.set_w(ghost + 20, [0, 4, 32, 44][i]);
            r.set_b(ghost + 54, [0, 1, 2, 3][i]);
            r.set_b(ghost + 55, if case & 1 == 0 { 0 } else { 255 });
        }
        r.set_l(0x406ea0, t);
        r.set_l(0x406b62, 0x408100);
        for i in 0..20 {
            r.set_b(0x408100 + i, rng.below(16) as u8);
        }
        for a in [0x406e78, 0x406e7c, 0x406e80, 0x406e84] {
            r.set_l(a, 0);
        }
        r.set_l(0x406e78, player);
        r.set_w(parent + 64, 0x9999);
        r.set_l(parent + 68, 0x408200);
        r.set_l(0x408200, 0x99999999);
        r.set_l(parent + 50, 0);
        r.set_l(parent + 58, 0);
        r.set_w(0x4008b6, 0);
        r.set_b(0x4008c3, 0);
        r.set_w(t + 20, 4 * (case % 5) as u16);
        r.set_w(t + 32, 119 + rng.below(3) as u16);
        r.set_w(t + 36, (-96i16 + rng.below(32) as i16) as u16);
        r.set_w(player + 32, if case % 3 == 0 { 120 } else { 160 });
        r.set_w(player + 36, (-80i16) as u16);
        r.set_w(player + 42, 8);
        r.set_b(player + 55, 1);
        r.set_b(player + 89, (case % 7 == 0) as u8);
        r.set_l(player + 28, 0x90b4e);
        r.set_w(0x407a48, 1);
        r.set_w(0x406f74, 120);
        r.set_w(0x406f76, (-80i16) as u16);
        r.set_w(0x406f78, if case & 1 == 0 { 16 } else { 65520 });
        r.set_w(0x406ee2, [0, 8, 12, 20][rng.below(4) as usize]);
        r.set_w(0x406f94, if case % 13 == 0 { 1 } else { 0 });
        r.set_w(0x406f90, if case % 3 == 0 { 0 } else { 120 });
        r.set_w(0x406eec, if case % 2 == 0 { 257 } else { 0 });
        r.set_w(0x406fe0, 0);
        r.set_w(0x406f44, 4);
        r.set_w(0x406f3c, 1);
        r.set_w(0x406f36, 0);
        r.set_w(
            t + 46,
            [0, 96, 128, 176, 208][rng.below(5) as usize] + rng.below(12) as u16,
        );
        r.set_w(t + 124, 103);
        r.set_w(t + 44, rng.below(3) as u16);
        r.set_w(t + 42, 8);
        r.set_b(t + 54, (case % 3) as u8);
        r.set_b(t + 95, ((case / 2) % 2) as u8);
        r.set_b(t + 64, rng.below(4) as u8);
        r.set_b(t + 65, rng.below(4) as u8);
        r.set_w(t + 80, 1024);
        r.set_w(t + 82, 1024);
        r.set_b(t + 78, [0, 1, 2, 128][rng.below(4) as usize]);
        r.set_b(t + 91, 1);
        r.set_l(
            t + 120,
            if r.w(t + 32) > 120 {
                0xffff8000
            } else {
                0x8000
            },
        );
        r.set_w(t + 34, rng.below(65536) as u16);
        r.set_w(t + 38, rng.below(65536) as u16);
        // The item probes' empty map avoids allocations already covered by movement tests.
        for a in 0x4074d2..0x4079b0 {
            r.set_b(a, 0);
        }
        if case < 24 {
            r.set_w(t + 32, 120);
            r.set_w(t + 36, (-80i16) as u16);
            r.set_w(player + 32, 120);
            r.set_w(0x406ee2, 0);
            r.set_b(t + 54, (case % 3) as u8);
            r.set_b(t + 95, (case % 3) as u8);
            r.set_b(player + 89, (case % 2) as u8);
            r.set_b(t + 78, 1);
            if case % 13 == 0 {
                r.set_w(t + 46, 108);
            }
        }
        for (entry, run) in [
            (
                0x88d6c,
                ghost_entry::align_begin as pacman_arrangement::Handler,
            ),
            (0x88dd6, ghost_entry::align_turn),
            (0x88e96, ghost_entry::align_move),
            (0x88ed8, ghost_entry::exit_turn),
            (0x88fd2, ghost_entry::exit_move),
            (0x8911c, ghost_entry::state_sprite),
            (0x8ba1a, pacman_arrangement::ghost_sprite::update),
        ] {
            let mut input = m.clone();
            if entry == 0x8ba1a {
                input.ram.set_b(t + 101, [0, 1, 255][case % 3]);
                input.ram.set_w(t + 56, if case % 5 == 0 { 4 } else { 0 });
                input.ram.set_b(t + 87, if case % 7 == 0 { 4 } else { 0 });
                input
                    .ram
                    .set_l(0x406fcc, if case % 14 == 0 { 0 } else { 1 });
                input.ram.set_b(t + 54, (case % 5) as u8);
                if case % 11 == 0 {
                    input.ram.set_l(0x406e78, 0);
                    input.ram.set_l(0x406e7c, 0);
                }
                // Multiple player slots execute the remaining collision call sites.
                if case % 11 != 0 {
                    for slot in [0x406e7c, 0x406e80, 0x406e84] {
                        input.ram.set_l(slot, player);
                    }
                }
            }
            let diffs = compare_round(&roms, &input, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "entry {entry:x} case {case}: {diffs:?}");
            let mut native = input.clone();
            native.residue.d[1] = if case & 1 == 0 { 0x8000_0000 } else { 0 };
            native.residue.d[3] = rng.bits() as u32;
            native.residue.d[5] = 0xa55a0100;
            native.residue.d[7] = 0xa55a0000;
            let mut original = native.clone();
            oracle.registers.d = native.residue.d;
            oracle.run_handler(&mut original, entry, t);
            run(&mut native, &p, t);
            assert_eq!(
                native.residue.d[3], oracle.registers.d[3],
                "D3 entry {entry:x} case {case}"
            );

            assert_eq!(
                native.residue.d[1], oracle.registers.d[1],
                "D1 entry {entry:x} case {case}"
            );
            assert_eq!(
                native.residue.d[7] & 0xffff0000,
                oracle.registers.d[7] & 0xffff0000,
                "D7 entry {entry:x} case {case}"
            );
            if matches!(entry, 0x88ed8 | 0x88fd2) {
                assert_eq!(
                    native.residue.d[5] as u16, oracle.registers.d[5] as u16,
                    "D5 entry {entry:x} case {case}"
                );
            }
            if entry == 0x8ba1a {
                assert_eq!(
                    native.residue.d[3], oracle.registers.d[3],
                    "D3 ghost sprite case {case}"
                );
                assert_eq!(
                    native.residue.d[5], oracle.registers.d[5],
                    "D5 after eating a ghost in case {case}"
                );
            }

            if entry == 0x88dd6 && case < 16 {
                let mut native = m.clone();
                native.ram.set_w(0x406ee2, 0);
                native.ram.set_b(t + 78, 1);
                native.ram.set_w(t + 32, 119);
                native
                    .ram
                    .set_w(t + 46, if case & 1 == 0 { 96 } else { 98 });
                native.ram.set_w(t + 124, 0xa1);
                native.residue.d[4] = 0x72000061;
                native.residue.d[5] = 0;
                let mut original = native.clone();
                oracle.registers.d = native.residue.d;
                oracle.run_handler(&mut original, entry, t);
                run(&mut native, &p, t);
                let diffs = machine_differences(&native, &original, 16);
                assert!(diffs.is_empty(), "inherited candidate {case}: {diffs:?}");
                assert_eq!(native.residue.d[4], oracle.registers.d[4], "turn D4 {case}");
            }
        }
    }
}

#[test]
fn ghost_eaten_during_movement_matches_original() {
    use ncv2_core::system::{PartialTasks, Tasks, tasks};
    let Some(roms) = roms() else { return };
    let mut hybrid =
        ncv2_testkit::Hybrid::new(pacman_arrangement::Game::new(&roms).unwrap(), &roms);
    for previous_streak in [0, 5, 6] {
        // Different maze rows retain each of D5's reported bits 8 and 9
        // when the catch's word store is missing.
        let x = match previous_streak {
            0 => -80i16,
            5 => -144,
            _ => -208,
        };
        let mut m = Machine::default();
        tasks::init(&mut m.ram);
        let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let ghost = tasks::spawn(&mut m.ram, parent, 3).unwrap();
        let player = tasks::spawn(&mut m.ram, parent, 3).unwrap();
        let r = &mut m.ram;
        r.set_l(0x406e78, player);
        r.set_w(0x406f90, 120);
        r.set_w(0x406fe0, previous_streak);
        r.set_w(0x406f3c, 2);
        r.set_w(0x407a48, 1);
        r.set_l(parent + 68, 0x408200);
        r.set_l(ghost + 28, 0x898cc);
        r.set_l(player + 28, 0x90b4e);
        for task in [ghost, player] {
            r.set_w(task + 32, 120);
            r.set_w(task + 36, x as u16);
            r.set_w(task + 42, 8);
        }
        r.set_w(ghost + 20, 4);
        r.set_w(ghost + 38, 0x1000);
        r.set_w(ghost + 44, 1);
        r.set_b(ghost + 54, 1);
        r.set_w(ghost + 58, 256);
        r.set_w(ghost + 64, 0x0303);
        r.set_w(ghost + 80, 1024);
        r.set_w(ghost + 82, 1024);
        r.set_b(ghost + 88, 15);
        r.set_w(ghost + 92, 2);
        r.set_b(
            0x407012 + u32::from(x.wrapping_neg() as u16 / 8) * 32 + 15,
            1,
        );
        r.set_b(
            0x407012 + u32::from(x.wrapping_neg() as u16 / 8) * 32 + 16,
            1,
        );
        for kind in [4, 32, 44] {
            for state in [0, 1, 2, 3] {
                for direction in 0..4 {
                    for entry in [0x898cc, 0x89890, 0x8989e] {
                        let mut input = m.clone();
                        input.ram.set_w(0x406f74, 120);
                        input.ram.set_w(0x406f76, (-120i16) as u16);
                        input.ram.set_w(0x406f70, 80);
                        input.ram.set_w(0x406f72, (-200i16) as u16);
                        input.ram.set_b(0x406f89, 1);
                        input.ram.set_l(0x406ec8, 0x406893);
                        input.ram.set_l(0x406ecc, 0x406863);
                        input.ram.set_l(0x406ed0, 0x40681b);
                        input.ram.set_w(0x406ed4, 4);
                        input.ram.set_w(ghost + 20, kind);
                        input.ram.set_b(ghost + 54, state);
                        input.ram.set_b(ghost + 95, state);
                        input.ram.set_w(ghost + 64, direction * 257);
                        input.ram.set_b(0x406eea, 1);
                        input.ram.set_l(0x406b62, 0xa73d2);
                        input.ram.set_b(player + 89, u8::from(direction & 1 != 0));
                        input.ram.set_w(player + 96, u16::from(state == 0));
                        input.ram.set_b(player + 55, 1);
                        input.ram.set_b(player + 70, 0x2d);
                        input.ram.set_w(ghost + 56, if state == 0 { 20 } else { 0 });
                        input.residue = ncv2_testkit::residue_of(&hybrid.oracle.registers);

                        if std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some() {
                            let mut board = ncv2_oracle::Board::new(&roms.maincpu);
                            board.ram.copy_from_slice(input.ram.image());
                            board.vdp = input.vdp.clone();
                            board.eeprom.copy_from_slice(&input.eeprom[..]);
                            board.acks = ncv2_testkit::SUB_ACKS.to_vec();
                            board.trace_pcs = true;
                            board
                                .call(entry, hybrid.oracle.handler_registers(&input, entry, ghost))
                                .unwrap();
                            record_movement_coverage(&mut board);
                        }
                        if state == 0 && direction == 1 && entry == 0x898cc {
                            let mut repeat = input.clone();
                            repeat.ram.set_l(ghost + 28, 0x8ca06);
                            let mut oracle = OracleTasks::new(&roms);
                            oracle.registers = hybrid.oracle.registers;
                            let mut reference = repeat.clone();
                            oracle.run_handler(&mut reference, 0x8ba1a, ghost);
                            pacman_arrangement::ghost_sprite::update(
                                &mut repeat,
                                &Program::new(&roms).unwrap(),
                                ghost,
                            );
                            let diffs = machine_differences(&repeat, &reference, 16);
                            assert!(diffs.is_empty(), "repeat boost kind {kind}: {diffs:?}");
                            let mask = pacman_arrangement::Game::new(&roms)
                                .unwrap()
                                .read_anywhere();
                            let wrong = repeat
                                .residue
                                .differing(&ncv2_testkit::residue_of(&oracle.registers), &mask);
                            assert!(wrong.is_empty(), "repeat boost kind {kind}: {wrong:x?}");
                        }
                        hybrid.run(&mut input, entry, ghost);
                    }
                }
            }
        }
        m.residue = ncv2_testkit::residue_of(&hybrid.oracle.registers);
        hybrid.run(&mut m, 0x898cc, ghost);
        assert_eq!(
            m.ram.b(ghost + 54),
            2,
            "ghost must be eaten during the call (coordinates {:08x}, {:08x})",
            m.ram.l(ghost + 32),
            m.ram.l(ghost + 36)
        );
    }
}

#[test]
fn ghost_restore_state_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x891fa);
    let mut coverage = std::env::var_os("NCV2_RESTORE_COVERAGE").map(|_| {
        let mut board = ncv2_oracle::Board::new(&roms.maincpu);
        board.trace_pcs = true;
        board
    });
    let mut covered = std::collections::BTreeSet::new();
    for case in 0..360 {
        let mut m = random_machine(&mut rng, 0);
        let t = 0x400d80;
        m.ram.set_l(0x406b62, 0x408100);
        m.ram.set_w(0x406f90, if case % 5 == 0 { 1 } else { 0 });
        m.ram.set_b(t + 54, if case % 7 == 0 { 2 } else { 1 });
        m.ram.set_b(t + 95, rng.below(4) as u8);
        m.ram
            .set_w(t + 20, [0, 4, 8, 12, 16, 32, 36, 40, 44][case % 9]);
        m.ram.set_w(t + 44, (case / 9 % 3) as u16);
        m.ram.set_w(
            t + 46,
            if case & 1 == 0 {
                [0, 127, 128, 143, 191, 192, 203, 204, 230, 231, 255][case / 2 % 11]
            } else {
                rng.below(256) as u16
            },
        );
        let mut regs = Registers::default();
        for d in &mut regs.d {
            *d = rng.bits() as u32;
        }
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        m.residue.d = regs.d;
        let result = oracle.simulate(&m, 0x891fa, regs);
        let expected_d1 = result.registers.d[1];
        if let Some(board) = &mut coverage {
            board.ram.copy_from_slice(m.ram.image());
            board.vdp = m.vdp.clone();
            board.eeprom.copy_from_slice(&m.eeprom[..]);
            let outcome = board.call(0x891fa, regs).expect("coverage call");
            assert!(outcome.faults.is_empty());
            covered.extend(board.visited.iter().copied());
            board.visited.clear();
        }
        let mut reference = m.clone();
        apply_vdp_result(&mut reference, result);
        let mut native = m.clone();
        pacman_arrangement::ghost_entry::restore_state(&mut native, &p, t);
        let diffs = machine_differences(&native, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        assert_eq!(native.residue.d[1], expected_d1, "D1 case {case}");
    }
    if let Some(path) = std::env::var_os("NCV2_RESTORE_COVERAGE") {
        std::fs::write(
            path,
            covered
                .iter()
                .map(|pc| format!("{pc:x}\n"))
                .collect::<String>(),
        )
        .unwrap();
    }
}

#[test]
fn player_overlay_uncovered_matches_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::player_overlay;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x9321c);
    let mut oracle = OracleTasks::new(&roms);
    for case in 0..240 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
        m.ram
            .set_w(parent + 20, [0, 4, 8, 12, 16, 20][rng.below(6) as usize]);
        m.ram.set_w(parent + 44, rng.below(3) as u16);
        m.ram
            .set_w(parent + 46, [4, 24, 55, 63, 79, 85][rng.below(6) as usize]);
        m.ram.set_w(
            parent + 42,
            [0, 6, 8, 10, 16, 18, 20, 24, 32, 47, 48][rng.below(11) as usize],
        );
        m.ram
            .set_w(parent + 56, [0, 2, 4, 8, 16][rng.below(5) as usize]);
        m.ram.set_w(parent + 60, rng.below(3) as u16);
        m.ram.set_w(parent + 62, rng.below(3) as u16);
        m.ram.set_b(t + 78, (rng.below(4) * 4) as u8);
        m.residue.d[1] = rng.bits() as u32;
        m.residue.d[3] = rng.bits() as u32;
        m.residue.d[5] = rng.bits() as u32;
        let mut regs = oracle.handler_registers(&m, 0x9321c, t);
        regs.d[1] = m.residue.d[1];
        regs.d[3] = m.residue.d[3];
        regs.d[5] = m.residue.d[5];
        let expected = oracle.simulate(&m, 0x9321c, regs);
        let mut ours = m.clone();
        player_overlay::overlay(&mut ours, &p, t);
        assert_eq!(ours.residue.d[1], expected.registers.d[1], "D1 case {case}");
        assert_eq!(ours.residue.d[3], expected.registers.d[3], "D3 case {case}");
        assert_eq!(ours.residue.d[5], expected.registers.d[5], "D5 case {case}");
        let diffs = compare_round(&roms, &m, 0x9321c, t, |m| player_overlay::overlay(m, &p, t));
        assert!(diffs.is_empty(), "overlay case {case}: {diffs:#?}");
    }
}

#[test]
fn item_overlay_uncovered_matches_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::item_overlay;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x937f8);
    let mut oracle = OracleTasks::new(&roms);
    for case in 0..360 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let mut objects = Vec::new();
        for _ in 0..4 {
            objects.push(tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap());
        }
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_l(t + 54, 0x4074d2);
        m.ram.set_b(
            0x4074d2,
            if case % 4 == 0 {
                0
            } else {
                (1 + rng.below(64)) as u8
            },
        );
        m.ram
            .set_w(t + 74, [0, 1, 2, 0xffff][rng.below(4) as usize]);
        m.ram.set_w(t + 32, 120);
        m.ram.set_w(t + 36, (-120i16) as u16);
        m.ram.set_b(t + 49, rng.byte());
        for (i, &other) in objects.iter().enumerate() {
            let delta = [
                -15i16, -14, -13, -10, -2, -1, 0, 1, 2, 3, 4, 9, 10, 12, 13, 14,
            ];
            m.ram.set_w(
                other + 32,
                120u16.wrapping_add(delta[rng.below(16) as usize] as u16),
            );
            m.ram.set_w(
                other + 36,
                (-120i16 as u16).wrapping_add(delta[rng.below(16) as usize] as u16),
            );
            m.ram.set_b(other + 49, rng.byte());
            m.ram
                .set_l(other + 116, if i == 2 { objects[3] } else { 0 });
        }
        for (i, slot) in [0x406e78, 0x406e7c, 0x406e88].into_iter().enumerate() {
            m.ram
                .set_l(slot, if rng.chance(20) { 0 } else { objects[i] });
        }
        if case < 5 {
            // Exact edges of the asymmetric 0..3 removal window.
            // Keep the overlay alive outside that window so a narrowed
            // window cannot be hidden by the no-nearby-object removal.
            m.ram.set_b(t + 49, 0);
            m.ram.set_b(objects[0] + 49, 255);
            m.ram.set_b(0x4074d2, 1);
            m.ram.set_w(t + 74, 0);
            m.ram.set_l(0x406e78, objects[0]);
            m.ram.set_l(0x406e7c, 0);
            m.ram.set_l(0x406e88, 0);
            m.ram.set_w(objects[0] + 32, 120);
            m.ram
                .set_w(objects[0] + 36, (-120i16 as u16).wrapping_sub(case as u16));
        }
        m.residue.d[1] = rng.bits() as u32;
        m.residue.d[3] = rng.bits() as u32;
        let mut regs = oracle.handler_registers(&m, 0x937f8, t);
        regs.d[1] = m.residue.d[1];
        regs.d[3] = m.residue.d[3];
        let expected = oracle.simulate(&m, 0x937f8, regs);
        let mut ours = m.clone();
        item_overlay::update(&mut ours, &p, t);
        assert_eq!(
            ours.residue.d[4] as u16, expected.registers.d[4] as u16,
            "D4 case {case}"
        );
        assert_eq!(ours.residue.d[3], expected.registers.d[3], "D3 case {case}");
        assert_eq!(ours.residue.d[1], expected.registers.d[1], "D1 case {case}");
        let diffs = compare_round(&roms, &m, 0x937f8, t, |m| item_overlay::update(m, &p, t));
        assert!(diffs.is_empty(), "item overlay case {case}: {diffs:#?}");
    }
}

#[test]
fn item_retirement_uncovered_matches_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::item_overlay;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x9398a);
    let mut oracle = OracleTasks::new(&roms);
    for case in 0..180 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let player = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_w(t + 32, 120);
        m.ram.set_w(t + 36, (-120i16) as u16);
        m.ram.set_w(t + 58, (1 + case % 3) as u16);
        let deltas = [-11i16, -10, -2, -1, 0, 1, 2, 3, 4, 9, 10];
        m.ram.set_w(
            player + 32,
            120u16.wrapping_sub(deltas[rng.below(11) as usize] as u16),
        );
        m.ram.set_w(
            player + 36,
            (-120i16 as u16).wrapping_sub(deltas[rng.below(11) as usize] as u16),
        );
        for slot in [0x406e78, 0x406e7c] {
            m.ram.set_l(slot, if rng.chance(40) { 0 } else { player });
        }
        m.ram
            .set_w(tasks::vars::OBJECT_COUNT, rng.below(100) as u16);
        m.residue.d[1] = rng.bits() as u32;
        let mut regs = oracle.handler_registers(&m, 0x9398a, t);
        regs.d[1] = m.residue.d[1];
        let expected = oracle.simulate(&m, 0x9398a, regs);
        let d1 = expected.registers.d[1];
        let mut reference = m.clone();
        apply_vdp_result(&mut reference, expected);
        let mut ours = m.clone();
        item_overlay::retire(&mut ours, &p, t);
        assert_eq!(ours.residue.d[1], d1, "D1 case {case}");
        let diffs = machine_differences(&ours, &reference, 16);
        assert!(diffs.is_empty(), "retirement case {case}: {diffs:#?}");
        if let Some(path) = std::env::var_os("NCV2_ROUTINE_COVERAGE") {
            use std::io::Write;
            let mut board = ncv2_oracle::Board::new(&roms.maincpu);
            board.ram.copy_from_slice(m.ram.image());
            board.vdp = m.vdp.clone();
            board.eeprom.copy_from_slice(&m.eeprom[..]);
            board.trace_pcs = true;
            assert!(board.call(0x9398a, regs).unwrap().faults.is_empty());
            let lines: String = board.visited.iter().map(|pc| format!("{pc:x}\n")).collect();
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .unwrap()
                .write_all(lines.as_bytes())
                .unwrap();
        }
    }
}

#[test]
fn ghost_movement_entry_inherited_d1_matches_original() {
    let Some(roms) = roms() else { return };
    let program = Program::new(&roms).expect("program");
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x898c_c098);
    // Stop at the next part of the body: test the entry independently of
    // navigation, including states outside the session's initial ghost set.
    for case in 0..64 {
        let mut machine = random_machine(&mut rng, 0);
        let task = 0x400d80;
        machine.ram.set_l(0x406b62, 0xa73d2);
        machine
            .ram
            .set_w(task + 20, [0, 4, 8, 12, 16, 32, 36, 40, 44][case % 9]);
        machine.ram.set_w(task + 58, [0, 496, 497, 65535][case % 4]);
        machine
            .ram
            .set_b(task + 95, if case % 3 == 0 { 0 } else { 1 });
        machine
            .ram
            .set_w(task + 56, if case & 1 == 0 { 16 } else { 0 });
        let mut registers = Registers::default();
        registers.a[5] = task;
        registers.a[6] = 0x400800;
        registers.d[1] = rng.bits() as u32;
        board.ram.copy_from_slice(machine.ram.image());
        board.vdp = machine.vdp.clone();
        board.eeprom.copy_from_slice(&machine.eeprom[..]);
        let expected = board
            .run_until(0x898cc, registers, &[0x8997c])
            .expect("movement entry");
        assert_eq!(expected.stopped_at, Some(0x8997c));
        assert!(expected.faults.is_empty());
        record_movement_coverage(&mut board);
        let mut reference = machine.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        pacman_arrangement::ghost_state::prepare_movement(
            &mut machine,
            &program,
            task,
            registers.d[1],
        );
        let diffs = machine_differences(&machine, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:#?}");
        assert_eq!(machine.residue.d[1], expected.registers.d[1]);
    }
}

#[test]
fn ghost_collision_pause_boundaries_match_original() {
    let Some(roms) = roms() else { return };
    let program = Program::new(&roms).expect("program");
    let mut rng = Rng(0x8c11_4122);
    for case in 0..48 {
        let mut machine = random_machine(&mut rng, 0);
        let task = 0x400d80;
        machine.ram.set_w(0x406ee2, 20);
        machine.ram.set_l(0x406b62, 0xa73d2);
        machine.ram.set_w(task + 20, [0, 4, 8, 12, 16][case % 5]);
        machine.ram.set_b(task + 54, 0);
        machine.ram.set_w(task + 56, [0, 8, 9, 16, 65535][case % 5]);
        machine
            .ram
            .set_w(task + 122, [0, 1, 2, 40, 41, 65535][case % 6]);
        machine.ram.set_b(task + 64, (case % 4) as u8);
        machine.ram.set_b(task + 65, (case % 4) as u8);
        let diffs = compare_routine(&roms, &machine, 0x8c114, task, |m| {
            pacman_arrangement::ghost_state::collision_pause(m, &program, task);
        });
        assert!(diffs.is_empty(), "case {case}: {diffs:#?}");
    }
}

#[test]
fn disappearance_begin_uncovered_matches_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::player_disappearance;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x93a8c);
    let mut oracle = OracleTasks::new(&roms);
    for case in 0..160 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_w(t + 122, [0, 1, 2, 30, 0x8000][case % 5]);
        m.ram.set_w(t + 36, (-(rng.below(64) as i16)) as u16);
        m.ram.set_w(t + 32, rng.below(200) as u16);
        m.ram.set_b(t + 54, rng.below(2) as u8);
        m.ram.set_w(0x406eec, if case & 1 == 0 { 257 } else { 1 });
        m.ram.set_w(global(182), u16::from(case % 3 == 0));
        m.ram
            .set_w(0x406ee4, [0, 1, 2, 3, 5, 6, 21, 22, 23, 40][case % 10]);
        m.ram.set_l(global(1224), 0x4007ba);
        m.ram.set_l(0x406e6c, tasks::BLOCKS);
        m.ram.set_l(0x406b62, 0x408100);
        for offset in 0..400u32 {
            m.ram.set_b(
                0x4074d2 + offset,
                if case % 4 == 0 {
                    0
                } else {
                    (offset % 8 + 1) as u8
                },
            );
        }
        m.residue.d[1] = rng.bits() as u32;
        m.residue.d[3] = rng.bits() as u32;
        let mut regs = oracle.handler_registers(&m, 0x93a8c, t);
        regs.d[1] = m.residue.d[1];
        regs.d[3] = m.residue.d[3];
        let expected = oracle.simulate(&m, 0x93a8c, regs);
        let mut ours = m.clone();
        player_disappearance::begin(&mut ours, &p, t);
        assert_eq!(ours.residue.d[3], expected.registers.d[3], "D3 case {case}");
        assert_eq!(ours.residue.d[1], expected.registers.d[1], "D1 case {case}");
        let diffs = compare_round(&roms, &m, 0x93a8c, t, |m| {
            player_disappearance::begin(m, &p, t)
        });
        assert!(diffs.is_empty(), "disappearance case {case}: {diffs:#?}");
    }
}

#[test]
fn disappearance_animation_uncovered_matches_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::player_disappearance as port;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x93bb4);
    let mut oracle = OracleTasks::new(&roms);
    for case in 0..240 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let ghost = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
        // A following root child bounds the descendants walk.
        m.ram.set_l(ghost + 116, 0);
        m.ram.set_l(0x406e88, if case % 4 == 0 { 0 } else { ghost });
        m.ram.set_w(ghost + 20, [0, 4, 8, 12, 16][case % 5]);
        m.ram.set_b(ghost + 54, if case & 1 == 0 { 3 } else { 0 });
        m.ram.set_b(ghost + 95, if case & 2 == 0 { 3 } else { 0 });
        if case == 229 {
            m.ram.set_w(ghost + 20, 0);
            m.ram.set_b(ghost + 95, 3);
        }
        m.ram.set_w(parent + 78, [0, 1, 2, 3, 0x8000][case % 5]);
        m.ram.set_w(t + 122, [0, 1, 2, 3, 0x8000][case % 5]);
        m.ram.set_w(t + 32, 80);
        m.ram.set_w(t + 36, (-80i16) as u16);
        m.ram.set_l(0x406e6c, tasks::BLOCKS);
        m.ram.set_l(0x406b62, 0x408100);
        for offset in 0..500 {
            m.ram.set_b(0x4074d2 + offset, 0);
        }
        let (entry, run): (u32, pacman_arrangement::Handler) = match case % 3 {
            0 => {
                m.ram.set_w(t + 120, (case / 3 % 26) as u16);
                (0x93b18, port::animate)
            }
            1 => {
                m.ram.set_w(
                    t + 120,
                    if case >= 216 {
                        62
                    } else {
                        (case / 3 % 63) as u16
                    },
                );
                (0x93bb4, port::second)
            }
            _ => {
                m.ram.set_w(t + 120, [0, 1, 2, 30, 0x8000][case % 5]);
                (0x93c92, port::retire)
            }
        };
        m.residue.d[1] = rng.bits() as u32;
        m.residue.d[3] = rng.bits() as u32;
        let mut regs = oracle.handler_registers(&m, entry, t);
        regs.d[1] = m.residue.d[1];
        regs.d[3] = m.residue.d[3];
        let expected = oracle.simulate(&m, entry, regs);
        let mut ours = m.clone();
        run(&mut ours, &p, t);
        assert_eq!(ours.residue.d[3], expected.registers.d[3], "D3 case {case}");
        assert_eq!(ours.residue.d[1], expected.registers.d[1], "D1 case {case}");
        let diffs = compare_round(&roms, &m, entry, t, |m| run(m, &p, t));
        assert!(
            diffs.is_empty(),
            "animation case {case} entry {entry:x}: {diffs:#?}"
        );
    }
}

#[test]
fn player_continue_uncovered_matches_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::player_continue;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x93dda);
    let mut oracle = OracleTasks::new(&roms);
    for case in 0..120 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let _boundary = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let sentinel = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let owner = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, owner, 2).unwrap();
        let player = (case % 2) as u8;
        m.ram.set_b(t + 46, player);
        let score = (0..8).fold(0u32, |score, _| (score << 4) | rng.below(10) as u32);
        m.ram.set_l(t + 50, if case % 8 == 0 { 0 } else { score });
        m.ram.set_l(t + 72, [0, 0x3000, 0x408500][case / 3 % 3]);
        m.ram.set_w(0x406eec, if case % 3 == 0 { 257 } else { 1 });
        m.ram.set_l(global(1224), 0x4007b0);
        m.ram
            .set_l(0x406ff4, if case % 5 == 0 { sentinel } else { 0 });
        m.ram.set_w(0x406fc6, u16::from(case % 7 == 0));
        m.ram.set_w(0x406ff8, u16::from(case % 11 == 0));
        m.ram.set_l(0x406b62, 0x408100);
        m.ram.set_b(0x408105, rng.below(16) as u8);
        m.ram.set_l(0x406e88, 0x408300);
        m.ram.set_l(0x408300 + 116, 0);
        m.ram.set_w(0x408300 + 58, [256, 280, 320][case % 3]);
        for offset in [214, 216, 218, 220, 222, 224] {
            m.ram.set_w(global(offset), 0);
        }
        if case / 2 % 4 == 0 {
            m.ram.set_w(global(218), 1);
        }
        if case / 2 % 4 == 1 {
            m.ram.set_w(global(220), 1);
        }
        m.residue.d[1] = rng.bits() as u32;
        let mut regs = oracle.handler_registers(&m, 0x93dda, t);
        regs.d = m.residue.d;
        let expected = oracle.simulate(&m, 0x93dda, regs);
        let mut ours = m.clone();
        player_continue::begin(&mut ours, &p, t);
        assert_eq!(
            ours.residue.d[1], expected.registers.d[1],
            "D1 continue {case}"
        );
        for register in [5, 6, 7] {
            assert_eq!(
                ours.residue.d[register], expected.registers.d[register],
                "D{register} continue {case}"
            );
        }
        let diffs = compare_round(&roms, &m, 0x93dda, t, |m| player_continue::begin(m, &p, t));
        assert!(diffs.is_empty(), "continue {case}: {diffs:#?}");
    }
}

#[test]
fn player_continue_update_uncovered_matches_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::player_continue;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x94200);
    for case in 0..48 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let owner = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, owner, 2).unwrap();
        m.ram.set_b(t + 46, (case % 2) as u8);
        m.ram.set_l(t + 120, 0x406b7b);
        m.ram.set_l(t + 124, 0x409015);
        m.ram.set_w(t + 96, 0);
        m.ram.set_w(0x406eec, 1);
        m.ram.set_l(0x406ff4, 0);
        m.ram.set_l(0x406e88, 0);
        for offset in [214, 216, 218, 220] {
            m.ram.set_w(global(offset), 0);
        }
        m.ram.set_b(global(37), if case % 3 == 0 { 1 } else { 0 });
        m.ram.set_w(t + 88, [0, 1, 8, 9][case % 4]);
        m.ram.set_w(t + 90, [1, 2, 80][case % 3]);
        for (local, offset) in [(100, 206), (102, 208)] {
            m.ram.set_w(
                t + local,
                m.ram
                    .w(global(offset))
                    .wrapping_add(u16::from(case % 5 == 0)),
            );
        }
        m.residue.d[7] = 65535;
        let diffs = compare_round(&roms, &m, 0x94200, t, |m| player_continue::update(m, &p, t));
        assert!(diffs.is_empty(), "continue update {case}: {diffs:#?}");
    }
}

#[test]
fn ghost_round_end_blocks_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x8998_8cbf);
    for case in 0..98 {
        let mut m = random_machine(&mut rng, 0);
        m.ram.set_w(0x406ee2, 4);
        m.ram.set_w(0x406f94, 0);
        m.ram.set_w(0x406fde, 0);
        m.ram.set_l(0x406b62, 0xa73d2);
        for slot in [0x406e78, 0x406e7c, 0x406e80, 0x406e84] {
            m.ram.set_l(slot, 0);
        }
        for at in 0x4074d2..0x4079b0 {
            m.ram.set_b(at, 0);
        }
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram
            .set_w(t + 20, [0, 4, 8, 12, 16, 32, 36, 40, 44][case % 9]);
        m.ram.set_w(t + 44, (case % 3) as u16);
        m.ram.set_w(t + 46, [0x80, 0x8b, 0x8c, 0x93][case % 4]);
        m.ram.set_b(t + 54, (case % 4) as u8);
        m.ram.set_b(t + 64, (case % 4) as u8);
        m.ram.set_b(t + 65, (case % 4) as u8);
        m.ram.set_w(t + 74, [0, 3, 69, 70, 71, 65535][case % 6]);
        m.ram.set_w(t + 76, [0, 4, 12, 0x1234][case % 4]);
        m.ram.set_b(t + 78, (case % 3) as u8);
        m.ram.set_b(t + 79, (case % 4) as u8);
        m.ram.set_w(t + 58, 80);
        m.ram.set_l(t + 36, (-120i32 as u32) << 16);
        m.ram.set_l(t + 120, (-80i32 as u32) << 16);
        if case >= 88 {
            m.ram.set_w(t + 74, 3);
            m.ram.set_w(t + 76, 12);
            m.ram.set_w(t + 46, 0x83);
            m.ram.set_w(t + 120, 65535);
            m.ram.set_w(t + 58, 496);
        }
        if case >= 96 {
            m.ram.set_l(t + 120, (-80i32 as u32) << 16);
            m.ram.set_b(t + 79, 1);
            if case == 97 {
                while tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).is_some() {}
            }
        }
        for (entry, native) in [
            (
                0x89988,
                pacman_arrangement::ghost_state::begin_round_end as fn(&mut Machine, &Program, u32),
            ),
            (0x8cb12, pacman_arrangement::ghost_state::round_end),
            (0x8cbf6, pacman_arrangement::ghost_state::round_end_rise),
        ] {
            let mut registers = Registers::default();
            registers.a[5] = t;
            registers.a[6] = 0x400800;
            let result = oracle.simulate(&m, entry, registers);
            if std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some() {
                let mut board = ncv2_oracle::Board::new(&roms.maincpu);
                board.ram.copy_from_slice(m.ram.image());
                board.vdp = m.vdp.clone();
                board.eeprom.copy_from_slice(&m.eeprom[..]);
                board.trace_pcs = true;
                assert!(board.call(entry, registers).unwrap().faults.is_empty());
                record_movement_coverage(&mut board);
            }
            let mut reference = m.clone();
            apply_vdp_result(&mut reference, result);
            let mut ours = m.clone();
            native(&mut ours, &p, t);
            let diffs = machine_differences(&ours, &reference, 16);
            assert!(diffs.is_empty(), "entry {entry:x} case {case}: {diffs:#?}");
        }
    }
}

#[test]
fn ghost_movement_step_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x89ec_afde);
    for case in 0..128 {
        let mut m = random_machine(&mut rng, 0);
        let t = 0x400d80;
        m.ram.set_w(t + 20, (case % 12 * 4) as u16);
        m.ram.set_w(
            0x406f48,
            if case & 1 == 0 {
                m.ram.w(t + 20)
            } else {
                0xffff
            },
        );
        m.ram.set_w(0x406f94, (case % 2) as u16);
        m.ram.set_w(0x406fde, ((case / 2) % 2) as u16);
        m.ram.set_w(t + 58, [0, 1, 255, 496][case % 4]);
        m.ram.set_b(t + 54, ((case / 4) % 4) as u8);
        m.ram.set_b(t + 101, ((case / 16) % 2) as u8);
        m.ram.set_b(t + 85, [0, 8, 224, 24][(case / 2) % 4]);
        m.ram.set_w(t + 56, [0, 4, 8, 12][(case / 8) % 4]);
        m.ram.set_w(t + 60, [0, 1, 65535][case % 3]);
        m.ram.set_w(t + 62, [65535, 0, 1][case % 3]);
        let mut regs = Registers::default();
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        m.residue.d[3] = rng.bits() as u32;
        regs.d[3] = m.residue.d[3];
        board.ram.copy_from_slice(m.ram.image());
        let expected = board.run_until(0x89eca, regs, &[0x89fde]).unwrap();
        assert_eq!(expected.stopped_at, Some(0x89fde));
        assert!(expected.faults.is_empty());
        record_movement_coverage(&mut board);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        let coords = pacman_arrangement::ghost_state::movement_step(&mut m, &p, t);
        assert_eq!(coords, (expected.registers.d[4], expected.registers.d[5]));
        assert_eq!(
            m.residue.d[3], expected.registers.d[3],
            "movement D3 case {case}"
        );
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:#?}");
    }
}

#[test]
fn ghost_movement_state_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x89d5_eecc);
    for case in 0..96 {
        let mut m = random_machine(&mut rng, 0);
        let t = 0x400d80;
        m.ram.set_w(0x406ee2, 20);
        m.ram.set_l(0x406b62, 0xa73d2);
        m.ram.set_l(0x406e68, 0x400e00);
        m.ram.set_w(0x400e00 + 48, (case % 8) as u16);
        m.ram
            .set_w(t + 20, [0, 4, 8, 12, 16, 32, 36, 40, 44][case % 9]);
        m.ram.set_b(t + 54, ((case / 3) % 4) as u8);
        m.ram.set_b(t + 64, (case % 4) as u8);
        m.ram.set_b(t + 65, (case % 4) as u8);
        m.ram.set_w(t + 56, 0);
        m.ram.set_b(t + 85, [0, 224, 225][case % 3]);
        m.ram.set_w(t + 32, 120);
        m.ram.set_w(t + 36, (-120i16) as u16);
        m.ram.set_w(
            0x406f74,
            120u16.wrapping_add([0, 1, 2, 3, 20, 100][case % 6]),
        );
        m.ram.set_w(
            0x406f76,
            (-120i16 as u16).wrapping_add([0, 1, 2, 3, 20, 100][(case / 2) % 6]),
        );
        m.ram.set_w(t + 104, [0, 239, 240, 32767][case % 4]);
        m.ram.set_w(t + 106, [0, 2, 3, 32767][(case / 4) % 4]);
        m.ram.set_w(t + 92, [0, 1, 2, 32768][case % 4]);
        m.ram.set_b(t + 94, if case & 1 == 0 { 0 } else { 4 });
        m.ram.set_b(0x4008c3, 0xff);
        // Directed cases cover branches absent from the session and the matrix above.
        if case >= 80 {
            m.ram.set_w(0x406f78, if case & 1 == 0 { 0 } else { 65535 });
            m.ram.set_w(t + 20, 0);
            m.ram.set_b(t + 54, 2);
            m.ram.set_w(0x406f74, 120);
            m.ram.set_w(0x406f76, (-120i16) as u16);
            if case >= 84 {
                m.ram.set_w(0x406f74, 20);
                m.ram.set_w(0x406f76, 0);
                m.ram.set_w(t + 104, 240);
                m.ram.set_w(t + 106, 3);
            }
            if case >= 88 {
                m.ram.set_b(t + 54, 0);
                m.ram.set_w(0x406f96, 0);
                m.ram.set_b(0x4008c3, if case & 1 == 0 { 0xff } else { 0 });
            }
            if case >= 92 {
                m.ram.set_w(t + 20, 4);
                m.ram.set_w(0x406fdc, 65535);
                m.ram.set_w(0x400e00 + 48, 2);
            }
        }
        let mut regs = Registers::default();
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        m.ram.set_l(regs.sp, SENTINEL);
        board.ram.copy_from_slice(m.ram.image());
        board.vdp = m.vdp.clone();
        board.eeprom.copy_from_slice(&m.eeprom[..]);
        let expected = board.run_until(0x89d5e, regs, &[0x89eca]).unwrap();
        assert!(
            expected.faults.is_empty(),
            "case {case}: {:?}",
            expected.faults
        );
        record_movement_coverage(&mut board);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        let ended = pacman_arrangement::ghost_state::movement_state(&mut m, &p, t);
        assert_eq!(ended, expected.stopped_at.is_none());
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:#?}");
    }
}

#[test]
fn ghost_finish_transition_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x8b3f_a60c);
    for case in 0..128 {
        let mut m = random_machine(&mut rng, 0);
        let t = 0x400d80;
        m.ram.set_w(t + 56, [0, 4, 8, 16][case % 4]);
        m.ram.set_b(t + 64, ((case / 4) % 4) as u8);
        m.ram.set_w(t + 44, ((case / 16) % 3) as u16);
        let target = [0, 120, 123, 125][(case / 8) % 4];
        m.ram.set_w(t + 66, target);
        m.ram.set_w(t + 68, (-120i16) as u16);
        if case >= 120 {
            m.ram.set_w(t + 56, if case & 1 == 0 { 4 } else { 8 });
            m.ram.set_b(t + 64, if case & 2 == 0 { 0 } else { 3 });
            m.ram.set_w(t + 68, 0);
            m.ram.set_w(t + 66, 125);
            m.ram.set_w(t + 58, 600);
        }
        if case == 126 {
            m.ram.set_w(t + 66, 120);
        }
        let mut regs = Registers::default();
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        regs.d[4] = (123 << 16) | (rng.bits() as u32 & 65535);
        regs.d[5] = (([-122i16, -120, -118][case % 3] as u32) << 16) | (rng.bits() as u32 & 65535);
        board.ram.copy_from_slice(m.ram.image());
        let expected = board.run_until(0x8b3fa, regs, &[0x8b60c]).unwrap();
        assert_eq!(expected.stopped_at, Some(0x8b60c));
        assert!(expected.faults.is_empty());
        record_movement_coverage(&mut board);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        let coords =
            pacman_arrangement::ghost_state::finish_transition(&mut m, &p, t, regs.d[4], regs.d[5]);
        assert_eq!(
            coords,
            (expected.registers.d[4], expected.registers.d[5]),
            "case {case}"
        );
        assert_eq!(m.residue.d[1], expected.registers.d[1], "D1 case {case}");
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:#?}");
    }
}

#[test]
fn ghost_wall_clipping_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x8b60_c83a);
    for case in 0..100 {
        let mut m = random_machine(&mut rng, 0);
        let t = 0x400d80;
        m.ram.set_w(t + 56, if case % 6 == 0 { 4 } else { 0 });
        m.ram.set_b(t + 85, if case % 7 == 0 { 224 } else { 0 });
        let direction = (case % 4) as u32;
        m.ram.set_w(t + 60, p.w(0x89880 + direction * 2));
        m.ram.set_w(t + 62, p.w(0x89888 + direction * 2));
        for at in 0x407000..0x407500 {
            m.ram
                .set_b(at, [0, 8, 16, 24, 32, 64, 128, 224][rng.below(8) as usize]);
        }
        if (88..96).contains(&case) {
            for at in 0x407000..0x407500 {
                m.ram.set_b(at, 0);
            }
            let passable = (1..=255u32)
                .find(|v| p.b(0xb103c + v) != 0 && p.b(0xb103c + (v >> 3)) == 0)
                .unwrap() as u8;
            m.ram.set_w(t + 56, 0);
            m.ram.set_b(t + 85, 0);
            match case % 3 {
                0 => {
                    m.ram.set_w(t + 60, 65535);
                    m.ram.set_w(t + 62, 0);
                    m.ram.set_b(0x407012 + 497, passable);
                }
                1 => {
                    m.ram.set_w(t + 60, 0);
                    m.ram.set_w(t + 62, 65535);
                    m.ram.set_b(0x407012 + 495, passable);
                }
                _ => {
                    m.ram.set_w(t + 60, 0);
                    m.ram.set_w(t + 62, 1);
                    m.ram.set_b(0x407012 + 495, passable);
                }
            }
        }
        let mut regs = Registers::default();
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        regs.d[4] = ((if case >= 96 {
            250 + case as u32 - 96
        } else {
            120
        }) << 16)
            | (rng.bits() as u32 & 65535);
        regs.d[5] = ((-120i32 as u32) << 16) | (rng.bits() as u32 & 65535);
        if case >= 96 {
            m.ram.set_w(t + 56, 0);
            m.ram.set_b(t + 85, 0);
            m.ram.set_w(t + 60, 1);
            m.ram.set_w(t + 62, 0);
        }
        board.ram.copy_from_slice(m.ram.image());
        let expected = board.run_until(0x8b60c, regs, &[0x8b83a]).unwrap();
        assert_eq!(expected.stopped_at, Some(0x8b83a));
        assert!(expected.faults.is_empty());
        record_movement_coverage(&mut board);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        let coords =
            pacman_arrangement::ghost_state::clip_walls(&mut m, &p, t, regs.d[4], regs.d[5]);
        assert_eq!(
            coords,
            (expected.registers.d[4], expected.registers.d[5]),
            "case {case}"
        );
        assert_eq!(m.residue.d[1], expected.registers.d[1], "D1 case {case}");
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:#?}");
    }
}

#[test]
fn ghost_tile_transitions_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x8b83_ab1a);
    for case in 0..128 {
        let mut m = random_machine(&mut rng, 0);
        let t = 0x400d80;
        m.ram.set_w(t + 56, if case % 9 == 0 { 4 } else { 0 });
        m.ram.set_w(t + 44, ((case / 4) % 3) as u16);
        m.ram.set_w(t + 58, [0, 255, 496][case % 3]);
        m.ram.set_b(t + 64, (case % 4) as u8);
        m.ram.set_b(t + 65, ((case / 4) % 4) as u8);
        m.ram.set_b(t + 70, ((case / 2) % 8) as u8);
        m.ram.set_w(
            t + 60,
            if case % 7 == 0 {
                0
            } else {
                p.w(0x89880 + (case % 4) as u32 * 2)
            },
        );
        m.ram.set_w(
            t + 62,
            if case % 7 == 0 {
                0
            } else {
                p.w(0x89888 + (case % 4) as u32 * 2)
            },
        );
        let value = [0, 8, 16, 24, 32, 224, 17, 23][(case / 4) % 8];
        for at in 0x407012..0x4074d2 {
            m.ram.set_b(at, value);
        }
        let mut regs = Registers::default();
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        regs.d[4] = (120 << 16) | (rng.bits() as u32 & 65535);
        regs.d[5] = ((-120i32 as u32) << 16) | (rng.bits() as u32 & 65535);
        m.residue.d[3] = rng.bits() as u32;
        regs.d[3] = m.residue.d[3];
        board.ram.copy_from_slice(m.ram.image());
        let expected = board.run_until(0x8b83a, regs, &[0x8ba1a]).unwrap();
        assert_eq!(expected.stopped_at, Some(0x8ba1a));
        assert!(expected.faults.is_empty());
        record_movement_coverage(&mut board);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        pacman_arrangement::ghost_state::enter_tile(&mut m, &p, t, regs.d[4], regs.d[5]);
        assert_eq!(
            m.residue.d[3], expected.registers.d[3],
            "D3 tile case {case}"
        );
        assert_eq!(m.residue.d[4], expected.registers.d[4], "D4 case {case}");
        assert_eq!(m.residue.d[5], expected.registers.d[5], "D5 case {case}");
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:#?}");
    }
}

/// Append original instruction visits for the independently ported movement blocks.
fn record_movement_coverage(board: &mut ncv2_oracle::Board<'_>) {
    if let Some(path) = std::env::var_os("NCV2_MOVEMENT_COVERAGE") {
        use std::io::Write;
        let lines: String = board.visited.iter().map(|pc| format!("{pc:x}\n")).collect();
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap()
            .write_all(lines.as_bytes())
            .unwrap();
        board.visited.clear();
    }
}

#[test]
fn ghost_target_direction_blocks_match_original() {
    use pacman_arrangement::ghost_state::target_direction;
    let Some(roms) = roms() else { return };
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let stops = [0x8b0c8, 0x8b104, 0x8b144, 0x8b188, 0x8afca];
    for alternate in [None, Some(false), Some(true)] {
        for dy in [-32768i16, -129, -1, 0, 1, 129, 32767] {
            for dx in [-32768i16, -129, -1, 0, 1, 129, 32767] {
                for mask in 0..16 {
                    let mut regs = Registers::default();
                    regs.a[5] = 0x400d80;
                    regs.d[0] = u32::from(dy as u16);
                    regs.d[1] = u32::from(dx as u16);
                    regs.d[2] = mask;
                    regs.d[6] = u32::from(dy.wrapping_abs() as u16);
                    regs.d[7] = u32::from(dx.wrapping_abs() as u16);
                    board.ram[(0x406eef - 0x400000) as usize] = u8::from(alternate == Some(true));
                    let result = board
                        .run_until(
                            if alternate.is_some() {
                                0x8abf6
                            } else {
                                0x8aae4
                            },
                            regs,
                            &stops,
                        )
                        .unwrap();
                    assert!(result.faults.is_empty());
                    record_movement_coverage(&mut board);
                    let selected = match target_direction(mask as u16, dy, dx, alternate) {
                        Some(3) => 0x8b0c8,
                        Some(2) => 0x8b104,
                        Some(1) => 0x8b144,
                        Some(0) => 0x8b188,
                        None => 0x8afca,
                        _ => unreachable!(),
                    };
                    assert_eq!(
                        Some(selected),
                        result.stopped_at,
                        "{alternate:?} {dy} {dx} {mask:x}"
                    );
                }
            }
        }
    }
}

#[test]
fn ghost_turn_blocks_match_original() {
    use pacman_arrangement::ghost_state;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x8b0c8);
    let task = 0x400d80;
    for case in 0..128 {
        let mut m = random_machine(&mut rng, 0);
        let y = rng.bits() as u32 & 0xffffff;
        let x = 0u32.wrapping_sub(rng.bits() as u32 & 0x1ffffff);
        m.ram.set_b(task + 64, (case % 4) as u8);
        let direction = (case / 4 % 4) as u8;
        let entry = [0x8b0c8, 0x8b144, 0x8b104, 0x8b188][direction as usize];
        let mut regs = Registers::default();
        regs.a[5] = task;
        regs.d[4] = y;
        regs.d[5] = x;
        board.ram.copy_from_slice(m.ram.image());
        let result = board.run_until(entry, regs, &[0x8b2ec]).unwrap();
        assert!(result.faults.is_empty());
        record_movement_coverage(&mut board);
        assert_eq!(result.stopped_at, Some(0x8b2ec));
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        ghost_state::plan_turn(&mut m, task, direction, y, x);
        assert!(
            machine_differences(&m, &reference, 16).is_empty(),
            "plan {case}"
        );
        // Construct the downstream history state independently, including
        // repeated cells and signed byte saturation boundaries.
        m.ram.set_w(task + 60, p.w(0x89880 + (case % 4) as u32 * 2));
        m.ram.set_w(task + 62, p.w(0x89888 + (case % 4) as u32 * 2));
        m.ram.set_b(task + 99, [0, 1, 2, 3, 4, 125, 127][case % 7]);
        m.ram.set_b(task + 100, [0, 1, 255][case % 3]);
        m.ram.set_b(task + 102, (case % 2) as u8);
        if case % 2 == 0 {
            let cell = ((m.ram.b(task + 88) >> 1) & 15) | ((m.ram.b(task + 89) >> 1) << 4);
            m.ram.set_b(task + 108 + (case % 6) as u32, cell);
        }
        board.ram.copy_from_slice(m.ram.image());
        let result = board.run_until(0x8b2ec, regs, &[0x8b3d2]).unwrap();
        assert!(result.faults.is_empty());
        record_movement_coverage(&mut board);
        assert_eq!(result.stopped_at, Some(0x8b3d2));
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        ghost_state::remember_turn(&mut m, &p, task, true);
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "history {case}: {diffs:#?}");
    }
}

#[test]
fn ghost_pending_turn_blocks_match_original() {
    use pacman_arrangement::ghost_state;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x8b1dc);
    let t = 0x400d80;
    for case in 0..128 {
        let mut m = random_machine(&mut rng, 0);
        let vertical = case & 1 == 0;
        let direction = (case / 2 % 4) as u8;
        m.ram.set_b(t + 64, direction);
        m.ram.set_b(t + 65, (case / 8 % 4) as u8);
        m.ram.set_w(t + 60, if case & 4 == 0 { 1 } else { 65535 });
        m.ram.set_w(t + 62, if case & 4 == 0 { 1 } else { 65535 });
        let target = if vertical { 80 } else { 82 };
        let goal = if vertical { 120u16 } else { (-120i16) as u16 };
        m.ram.set_w(t + target, goal);
        let position = goal.wrapping_add([65535, 0, 1][case % 3]);
        let y =
            (u32::from(if vertical { position } else { 120 }) << 16) | (rng.below(65536) as u32);
        let x = (u32::from(if vertical { (-120i16) as u16 } else { position }) << 16)
            | (rng.below(65536) as u32);
        let old_vertical = direction & 1 != 0;
        let cell = if old_vertical {
            (y >> 19) as u8
        } else {
            (((x >> 16) as u16).wrapping_neg() >> 3) as u8
        };
        let entry = match (vertical, old_vertical) {
            (true, true) => 0x8b26a,
            (true, false) => 0x8b264,
            (false, true) => 0x8b1e2,
            (false, false) => 0x8b1dc,
        };
        let mut regs = Registers::default();
        regs.a[5] = t;
        regs.d[3] = u32::from(cell);
        regs.d[4] = y;
        regs.d[5] = x;
        board.ram.copy_from_slice(m.ram.image());
        let result = board.run_until(entry, regs, &[0x8b3d2]).unwrap();
        assert!(result.faults.is_empty());
        record_movement_coverage(&mut board);
        assert_eq!(result.stopped_at, Some(0x8b3d2));
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        let actual = ghost_state::complete_turn(&mut m, &p, t, y, x, vertical);
        assert_eq!(
            actual,
            (result.registers.d[4], result.registers.d[5]),
            "coordinates {case}"
        );
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "pending turn {case}: {diffs:#?}");
    }
}

#[test]
fn ghost_navigation_exit_blocks_match_original() {
    use pacman_arrangement::ghost_state;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x89fde);
    let t = 0x400d80;
    for case in 0..512 {
        let mut m = random_machine(&mut rng, 0);
        let y = ((rng.below(256) as u32) << 16) | (rng.below(65536) as u32);
        let x = 0u32.wrapping_sub(((rng.below(256) as u32) << 16) | (rng.below(65536) as u32));
        m.ram.set_l(t + 32, y);
        m.ram.set_l(t + 36, x);
        m.ram.set_b(t + 64, (case % 4) as u8);
        m.ram.set_b(t + 65, (case / 4 % 4) as u8);
        m.ram.set_b(t + 54, (case / 16 % 4) as u8);
        m.ram.set_w(t + 56, [0, 0, 0, 4, 8][case % 5]);
        m.ram.set_w(t + 80, 1024);
        m.ram.set_w(t + 82, 1024);
        m.ram.set_b(t + 70, rng.below(8) as u8);
        m.ram.set_b(t + 88, 255);
        m.ram.set_b(t + 89, 255);
        // Tile values are randomized independently, including empty cells,
        // elevation 0..7 and every table-selected map kind.
        for offset in 0..2048 {
            m.ram.set_b(0x407012 + offset, rng.byte());
        }
        let mut regs = Registers::default();
        regs.a[5] = t;
        regs.d[4] = y;
        regs.d[5] = x;
        m.residue.d[3] = rng.bits() as u32;
        regs.d[3] = m.residue.d[3];
        board.ram.copy_from_slice(m.ram.image());
        let result = board.run_until(0x89fde, regs, &[0x8a3e4, 0x8b3d2]).unwrap();
        assert!(result.faults.is_empty());
        record_movement_coverage(&mut board);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        let (actual_y, actual_x, exits) = ghost_state::navigation_exits(&mut m, &p, t, y, x);
        if result.stopped_at == Some(0x8a3e4) {
            assert_eq!(exits, Some(result.registers.d[2] as u16), "exits {case}");
            assert_eq!(
                (actual_y, actual_x),
                (result.registers.a[4], result.registers.a[3]),
                "positions {case}"
            );
        } else {
            assert_eq!(exits, None, "skipped {case}");
            assert_eq!(
                (actual_y, actual_x),
                (result.registers.d[4], result.registers.d[5])
            );
        }
        assert_eq!(
            m.residue.d[1] & 0xffff0000,
            result.registers.d[1] & 0xffff0000,
            "D1 upper case {case}"
        );
        assert_eq!(
            m.residue.d[7] & 0xffff0000,
            result.registers.d[7] & 0xffff0000,
            "D7 upper case {case}"
        );
        assert_eq!(
            m.residue.d[3], result.registers.d[3],
            "navigation D3 case {case}"
        );
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "navigation {case}: {diffs:#?}");
    }
}

#[test]
fn ghost_escape_direction_blocks_match_original() {
    use pacman_arrangement::ghost_state;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let t = 0x400d80;
    let mut rng = Rng(0x8ae10);
    let stops = [0x8b0c8, 0x8b104, 0x8b144, 0x8b188, 0x8afca, 0x8a63c];
    for case in 0..1056 {
        let mut m = random_machine(&mut rng, 0);
        m.ram.set_w(0x406eee, (case / 16 % 32) as u16);
        m.ram.set_w(t + 32, [103, 104, 144, 145][case / 512 % 4]);
        m.ram.set_b(t + 64, (case % 4) as u8);
        let dy = if case >= 1024 {
            if case < 1040 { 1 } else { -1 }
        } else {
            [-129i16, -1, 0, 1, 129][case / 32 % 5]
        };
        let dx = if case >= 1024 {
            1
        } else {
            [-129i16, -1, 0, 1, 129][case / 128 % 5]
        };
        if case >= 1024 {
            m.ram.set_w(0x406eee, if case < 1040 { 0 } else { 4 });
        }
        m.residue.d[3] = rng.bits() as u32;
        let mut regs = Registers::default();
        regs.d[3] = m.residue.d[3];
        regs.a[5] = t;
        regs.d[0] = u32::from(dy as u16);
        regs.d[1] = u32::from(dx as u16);
        regs.d[2] = (case % 16) as u32;
        regs.d[6] = u32::from(dy.wrapping_abs() as u16);
        regs.d[7] = u32::from(dx.wrapping_abs() as u16);
        board.ram.copy_from_slice(m.ram.image());
        let result = board.run_until(0x8ae10, regs, &stops).unwrap();
        assert!(result.faults.is_empty());
        record_movement_coverage(&mut board);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        let selection = ghost_state::escape_direction(&mut m, &p, t, regs.d[2] as u16, dy, dx);
        let expected = match result.stopped_at.unwrap() {
            0x8b0c8 => Some(3),
            0x8b104 => Some(2),
            0x8b144 => Some(1),
            0x8b188 => Some(0),
            _ => None,
        };
        assert_eq!(m.residue.d[3], result.registers.d[3], "D3 case {case}");
        assert_eq!(selection, expected, "escape {case}");
        assert!(
            machine_differences(&m, &reference, 16).is_empty(),
            "escape RAM {case}"
        );
    }
}

#[test]
fn ghost_reverse_and_exhaustion_blocks_match_original() {
    use pacman_arrangement::ghost_state;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let t = 0x400d80;
    let mut rng = Rng(0x8affe);
    for case in 0..64 {
        let mut m = random_machine(&mut rng, 0);
        m.ram.set_b(t + 64, (case % 4) as u8);
        m.ram.set_b(t + 54, (case / 4 % 4) as u8);
        let y = rng.bits() as u32 & 0xffffff;
        let x = 0u32.wrapping_sub(rng.bits() as u32 & 0x1ffffff);
        m.ram.set_l(t + 32, y);
        m.ram.set_l(t + 36, x);
        m.residue.d[3] = rng.bits() as u32;
        let mut regs = Registers::default();
        regs.d[3] = m.residue.d[3];
        regs.a[5] = t;
        regs.d[4] = y;
        regs.d[5] = x;
        board.ram.copy_from_slice(m.ram.image());
        let result = board.run_until(0x8affe, regs, &[0x89fde]).unwrap();
        assert!(result.faults.is_empty());
        record_movement_coverage(&mut board);
        assert_eq!(result.stopped_at, Some(0x89fde));
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        let actual = ghost_state::reverse_movement(&mut m, &p, t, y, x);
        assert_eq!(m.residue.d[3], result.registers.d[3], "D3 case {case}");
        assert_eq!(actual, (result.registers.d[4], result.registers.d[5]));
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "reverse {case}: {diffs:#?}");
        board.ram.copy_from_slice(m.ram.image());
        let result = board.run_until(0x8afca, regs, &[0x8affe, 0x8b3d2]).unwrap();
        assert!(result.faults.is_empty());
        record_movement_coverage(&mut board);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        assert_eq!(
            ghost_state::exhausted_exits(&mut m, &p, t),
            result.stopped_at == Some(0x8affe)
        );
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "exhaustion {case}: {diffs:#?}");
    }
}

#[test]
fn ghost_steering_target_blocks_match_original() {
    use pacman_arrangement::ghost_state::{self, SteeringTarget::*};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x8a3e4);
    let t = 0x400d80;
    for case in 0..384 {
        let mut m = random_machine(&mut rng, 0);
        let y = ([96u32, 97, 103, 104, 120, 144, 145, 146][rng.below(8) as usize] << 16)
            | rng.below(65536) as u32;
        let x = (([-136i16, -133, -132, -121, -120, -104, -103][rng.below(7) as usize] as u16
            as u32)
            << 16)
            | rng.below(65536) as u32;
        m.ram.set_w(
            0x406fdc,
            [-1201i16, -1200, -1199, -901, -900, -899, 0][case % 7] as u16,
        );
        m.ram.set_w(t + 58, [0, 1, 495, 496][case % 4]);
        m.ram.set_l(t + 32, y);
        m.ram.set_l(t + 36, x);
        m.ram.set_w(0x406f74, 120);
        m.ram.set_w(0x406f76, (-120i16) as u16);
        m.ram.set_b(t + 54, (case % 4) as u8);
        m.ram.set_b(t + 95, rng.below(4) as u8);
        m.ram.set_b(t + 100, [0, 1, 255][case % 3]);
        m.ram
            .set_w(t + 20, [0, 4, 8, 12, 16, 32, 36, 40, 44][case % 9]);
        m.ram.set_b(t + 94, if case & 1 == 0 { 0 } else { 4 });
        m.ram.set_l(0x406b62, 0xa73d2);
        m.ram.set_w(0x406f90, if case % 3 == 0 { 0 } else { 1 });
        m.ram.set_b(t + 99, rng.below(4) as u8);
        m.ram.set_b(t + 86, rng.below(3) as u8);
        m.ram.set_w(t + 56, [0, 0, 4, 8][rng.below(4) as usize]);
        m.ram.set_b(t + 85, [0, 8, 224][rng.below(3) as usize]);
        m.ram.set_b(0x406f89, rng.below(2) as u8);
        for slot in [0x406e78, 0x406e7c, 0x406e80, 0x406e84] {
            m.ram.set_l(slot, if rng.chance(50) { 0 } else { 0x400e80 });
        }
        m.residue.d[3] = rng.bits() as u32;
        let mut regs = Registers::default();
        regs.d[3] = m.residue.d[3];
        regs.a[5] = t;
        regs.a[3] = x;
        regs.a[4] = y;
        board.ram.copy_from_slice(m.ram.image());
        let result = board
            .run_until(
                0x8a3e4,
                regs,
                &[
                    0x8a63c, 0x8affe, 0x8a7a0, 0x8a552, 0x8aa3a, 0x8abf6, 0x8ae10,
                ],
            )
            .unwrap();
        assert!(result.faults.is_empty());
        record_movement_coverage(&mut board);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        let actual = ghost_state::steering_target(&mut m, &p, t, y, x);
        let expected = match result.stopped_at.unwrap() {
            0x8a63c => Frame,
            0x8affe => Reverse,
            0x8a7a0 => Ghost,
            0x8a552 => Player(result.registers.a[0]),
            0x8aa3a => Compare(result.registers.d[0] as i16, result.registers.d[1] as i16),
            0x8abf6 => Home(result.registers.d[0] as i16, result.registers.d[1] as i16),
            0x8ae10 => Escape(result.registers.d[0] as i16, result.registers.d[1] as i16),
            _ => unreachable!(),
        };
        assert_eq!(actual, expected, "target {case}");
        assert_eq!(m.residue.d[3], result.registers.d[3], "D3 target {case}");
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "target {case}: {diffs:#?}");
        // Distance timeout edges are independent of target acquisition.
        m.ram.set_w(t + 104, [0, 35, 36, 37, 239][case % 5]);
        m.ram
            .set_w(t + 106, [0, 2, 3, 32767][rng.below(4) as usize]);
        let dy = [-256i16, -8, -1, 0, 1, 8, 256][case % 7];
        let dx = [-256i16, -8, -1, 0, 1, 8, 256][case / 7 % 7];
        regs.d[0] = u32::from(dy as u16);
        regs.d[1] = u32::from(dx as u16);
        regs.d[6] = u32::from(dy.wrapping_abs() as u16);
        regs.d[7] = u32::from(dx.wrapping_abs() as u16);
        board.ram.copy_from_slice(m.ram.image());
        let result = board
            .run_until(0x8aa3a, regs, &[0x8aae4, 0x8affe, 0x8ae10])
            .unwrap();
        assert!(result.faults.is_empty());
        record_movement_coverage(&mut board);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        let expected = match result.stopped_at.unwrap() {
            0x8aae4 => Compare(dy, dx),
            0x8affe => Reverse,
            0x8ae10 => Escape(dy, dx),
            _ => unreachable!(),
        };
        assert_eq!(
            ghost_state::compare_target_distance(&mut m, t, dy, dx),
            expected,
            "distance {case}"
        );
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "distance {case}: {diffs:#?}");
    }
}

#[test]
fn ghost_player_goal_blocks_match_original() {
    use pacman_arrangement::ghost_state::{self, PlayerGoal};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x8a552);
    let t = 0x400d80;
    let player = 0x400e80;
    for case in 0..256 {
        let mut m = random_machine(&mut rng, 0);
        let kind = [0, 4, 8, 12, 32, 36, 40, 44][case % 8];
        m.ram.set_w(t + 20, kind);
        m.ram.set_b(t + 64, (case / 8 % 4) as u8);
        m.ram.set_b(player + 64, (case / 32 % 4) as u8);
        m.ram.set_l(0x406e90, 0x400f80);
        m.ram.set_w(0x406fc4, (case / 64 % 2) as u16);
        m.ram.set_w(t + 56, (case % 2) as u16 * 4);
        m.ram.set_w(0x406f94, (case % 2) as u16);
        let y = ((40 + rng.below(180) as u32) << 16) | rng.below(65536) as u32;
        let x = 0u32.wrapping_sub(((40 + rng.below(180) as u32) << 16) | rng.below(65536) as u32);
        m.ram.set_l(t + 32, y);
        m.ram.set_l(t + 36, x);
        m.ram.set_l(
            player + 32,
            y.wrapping_add_signed((rng.below(33) as i32 - 16) << 16),
        );
        m.ram.set_l(
            player + 36,
            x.wrapping_add_signed((rng.below(33) as i32 - 16) << 16),
        );
        m.residue.d[3] = rng.bits() as u32;
        let mut regs = Registers::default();
        regs.d[3] = m.residue.d[3];
        regs.a[0] = player;
        regs.a[5] = t;
        regs.d[4] = y;
        regs.d[5] = x;
        board.ram.copy_from_slice(m.ram.image());
        let entry = p.l(0x8a554 + u32::from(kind));
        let result = board.run_until(entry, regs, &[0x8aa3a, 0x8d392]).unwrap();
        assert!(result.faults.is_empty());
        record_movement_coverage(&mut board);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        let expected = if result.stopped_at == Some(0x8d392) {
            PlayerGoal::Dash
        } else {
            PlayerGoal::Compare(result.registers.d[0] as i16, result.registers.d[1] as i16)
        };
        assert_eq!(
            ghost_state::player_goal(&mut m, &p, t, player, y, x),
            expected,
            "player goal {case} kind {kind}"
        );
        assert_eq!(
            m.residue.d[3], result.registers.d[3],
            "D3 player goal {case}"
        );
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "player goal {case}: {diffs:#?}");
    }
}

#[test]
fn ghost_fifth_goal_blocks_match_original() {
    use pacman_arrangement::ghost_state;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x8a7a0);
    let t = 0x400d80;
    for case in 0..64 {
        let mut m = random_machine(&mut rng, 0);
        m.ram.set_w(0x406ee2, [0, 4, 8, 12][case % 4]);
        m.ram.set_b(t + 54, (case / 4 % 4) as u8);
        m.ram.set_w(
            0x406f9a,
            if case < 8 {
                [0, 0x1000, 0xf000, 0x1111][case % 4]
            } else {
                rng.bits() as u16
            },
        );
        for slot in 0..4 {
            let ghost = 0x400e80 + slot * 128;
            m.ram.set_l(p.l(0x8a790 + slot * 4), ghost);
            m.ram.set_w(
                ghost + 20,
                if case < 4 || case % 5 == slot as usize {
                    32
                } else {
                    (slot * 4) as u16
                },
            );
            m.ram.set_b(ghost + 64, rng.below(4) as u8);
        }
        let y = rng.bits() as u32;
        let x = rng.bits() as u32;
        m.residue.d[3] = rng.bits() as u32;
        let mut regs = Registers::default();
        regs.d[3] = m.residue.d[3];
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        regs.d[4] = y;
        regs.d[5] = x;
        board.ram.copy_from_slice(m.ram.image());
        let result = board.run_until(0x8a7a0, regs, &[0x8aa3a, 0x8a63c]).unwrap();
        assert!(result.faults.is_empty());
        record_movement_coverage(&mut board);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        let expected = if result.stopped_at == Some(0x8a63c) {
            None
        } else {
            Some((result.registers.d[0] as i16, result.registers.d[1] as i16))
        };
        assert_eq!(
            ghost_state::ghost_goal(&mut m, &p, t, y, x),
            expected,
            "fifth goal {case}"
        );
        assert_eq!(m.residue.d[3], result.registers.d[3], "D3 case {case}");
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "fifth goal {case}: {diffs:#?}");
    }
}

#[test]
fn ghost_special_entry_blocks_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::ghost_state;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let oracle = OracleTasks::new(&roms);
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x8d392);
    for entry in [0x8d392, 0x8dd38, 0x8e01e, 0x8d692] {
        for case in 0..32 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let player = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            m.ram.set_l(0x406b62, 0xa73d2);
            m.ram.set_w(t + 20, [0, 4, 8, 12, 16][case % 5]);
            m.ram.set_w(t + 44, 1);
            m.ram.set_b(
                t + 54,
                if entry == 0x8d692 {
                    (case % 6) as u8
                } else {
                    (case % 4) as u8
                },
            );
            m.ram.set_b(t + 95, (case / 4 % 4) as u8);
            m.ram.set_w(0x406ee2, [0, 4, 8, 12][case / 8 % 4]);
            m.ram.set_b(t + 64, (case % 4) as u8);
            m.ram.set_b(t + 65, (case % 4) as u8);
            m.ram.set_b(player + 64, (case % 4) as u8);
            m.ram.set_w(0x407a48, 0);
            m.ram.set_w(t + 32, 120);
            m.ram.set_w(t + 36, (-120i16) as u16);
            m.ram.set_w(t + 58, 256);
            for offset in 0..1024 {
                m.ram.set_b(0x4074d2 + offset, 0);
            }
            let mut regs = oracle.handler_registers(&m, entry, t);
            regs.a[0] = player;
            board.ram.copy_from_slice(m.ram.image());
            board.vdp = m.vdp.clone();
            board.eeprom.copy_from_slice(&m.eeprom[..]);
            let result = board.call(entry, regs).unwrap();
            assert!(result.faults.is_empty());
            record_movement_coverage(&mut board);
            let mut reference = m.clone();
            reference.ram.image_mut().copy_from_slice(&board.ram);
            reference.vdp = board.vdp.clone();
            match entry {
                0x8d392 => ghost_state::begin_dash(&mut m, &p, t),
                0x8dd38 => ghost_state::begin_vertical_special(&mut m, &p, t, player),
                0x8e01e => ghost_state::begin_horizontal_special(&mut m, &p, t),
                0x8d692 => ghost_state::special_frightened(&mut m, &p, t),
                _ => unreachable!(),
            }
            let diffs = machine_differences(&m, &reference, 16);
            assert!(
                diffs.is_empty(),
                "special {entry:x} case {case}: {diffs:#?}"
            );
        }
    }
}

#[test]
fn ghost_kind_action_blocks_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::ghost_state;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x89a30);
    for case in 0..320 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let other = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_w(t + 20, [16, 36, 40, 44, 0][case % 5]);
        m.ram.set_w(other + 20, 4);
        m.ram
            .set_w(other + 46, if case / 5 % 2 == 0 { 100 } else { 160 });
        m.ram.set_w(t + 26, t.wrapping_sub(other) as u16);
        m.ram.set_l(other + 28, 0x898cc);
        m.ram.set_b(other + 54, (case % 4) as u8);
        m.ram.set_b(t + 54, (case % 4) as u8);
        m.ram.set_b(t + 95, 0);
        m.ram.set_b(t + 94, 0);
        m.ram.set_w(t + 56, [0, 4, 8, 16, 20][case / 5 % 5]);
        m.ram.set_w(other + 56, 0);
        m.ram
            .set_w(t + 32, [121, 122, 124, 125, 126, 128][case / 25 % 6]);
        m.ram.set_w(t + 36, (-120i16) as u16);
        m.ram.set_w(t + 42, 8);
        m.ram.set_w(other + 42, 8);
        m.ram
            .set_w(other + 32, if case % 5 == 1 { 40 } else { m.ram.w(t + 32) });
        m.ram.set_w(other + 36, (-120i16) as u16);
        m.ram.set_b(other + 64, 1);
        m.ram.set_w(other + 60, 65535);
        m.ram.set_w(other + 62, 0);
        m.ram.set_w(other + 66, 0);
        m.ram.set_w(other + 68, 0);
        m.ram.set_w(other + 80, 1024);
        m.ram.set_w(other + 82, 1024);
        m.ram.set_w(t + 46, [64, 65, 68, 69, 100, 160][case % 6]);
        m.ram.set_w(t + 44, 1);
        m.ram.set_w(0x406ee2, 0);
        m.ram.set_w(0x406f94, 0);
        m.ram.set_w(0x406eee, 0);
        m.ram.set_w(0x406fc4, 0);
        m.ram.set_b(0x406f89, 1);
        m.ram.set_b(t + 85, [0, 8, 224, 240][case / 80 % 4]);
        m.ram.set_l(0x406b62, 0xa73d2);
        for slot in [0x406e78, 0x406e7c, 0x406e80, 0x406e84] {
            m.ram.set_l(slot, 0);
        }
        if case % 5 == 1 {
            m.ram.set_l(0x406e78, other);
        }
        for offset in 0..1024 {
            m.ram.set_b(
                0x4074d2 + offset,
                if case % 5 == 3 && case / 20 % 3 == 0 {
                    1
                } else {
                    0
                },
            );
            m.ram.set_b(0x407012 + offset, 1);
        }
        m.ram.set_w(
            0x407a48,
            if case % 5 == 3 {
                if case / 20 % 3 == 1 { 10 } else { 11 }
            } else {
                0
            },
        );
        m.ram
            .set_w(0x406fa6, [0, 1, -59i16 as u16, -60i16 as u16][case % 4]);
        m.ram.set_w(0x406fa8, 1);
        m.ram.set_b(0x407a4c, 128);
        m.residue.d[3] = rng.bits() as u32;
        let mut regs = Registers::default();
        regs.d[3] = m.residue.d[3];
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        m.ram.set_l(regs.sp, SENTINEL);
        board.ram.copy_from_slice(m.ram.image());
        board.vdp = m.vdp.clone();
        board.eeprom.copy_from_slice(&m.eeprom[..]);
        let result = board.run_until(0x89a30, regs, &[0x89d5e]).unwrap();
        assert!(
            result.faults.is_empty(),
            "kind faults {case}: {:?}",
            result.faults
        );
        record_movement_coverage(&mut board);
        let finished = result.stopped_at != Some(0x89d5e);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        reference.vdp = board.vdp.clone();
        assert_eq!(
            ghost_state::kind_action(&mut m, &p, t),
            finished,
            "kind finish {case}"
        );
        assert_eq!(m.residue.d[3], result.registers.d[3], "D3 kind case {case}");
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "kind {case}: {diffs:#?}");
    }
}

#[test]
fn ghost_placement_reservation_blocks_match_original() {
    use pacman_arrangement::ghost_state::{self, Placement};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x8d960);
    let t = 0x400d80;
    for case in 0..48 {
        let mut m = random_machine(&mut rng, 0);
        m.ram.set_w(t + 32, 120);
        m.ram.set_w(t + 36, (-120i16) as u16);
        m.ram.set_b(t + 64, (case % 4) as u8);
        for offset in 0..1024 {
            m.ram
                .set_b(0x4074d2 + offset, if case % 4 == 1 { 1 } else { 0 });
            m.ram
                .set_b(0x407012 + offset, if case % 4 == 2 { 8 } else { 1 });
        }
        for record in 0..250 {
            m.ram.set_b(0x407a4c + record * 6, 0);
        }
        if case % 4 != 3 {
            m.ram.set_b(0x407a4c + (case / 4 * 19) as u32 * 6, 128);
        }
        m.residue.d[3] = rng.bits() as u32;
        let mut regs = Registers::default();
        regs.d[3] = m.residue.d[3];
        regs.a[5] = t;
        board.ram.copy_from_slice(m.ram.image());
        let result = board
            .run_until(0x8d960, regs, &[0x8d9ec, 0x8dcd6, 0x8a990])
            .unwrap();
        assert!(result.faults.is_empty());
        record_movement_coverage(&mut board);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        let expected = match result.stopped_at.unwrap() {
            0x8d9ec => Placement::Reserved,
            0x8dcd6 => Placement::Rejected,
            0x8a990 => Placement::Full,
            _ => unreachable!(),
        };
        assert_eq!(
            ghost_state::reserve_placement(&mut m, &p, t),
            expected,
            "reservation {case}"
        );
        assert_eq!(
            m.residue.d[3], result.registers.d[3],
            "D3 reservation {case}"
        );
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "reservation {case}: {diffs:#?}");
        regs.d[4] = rng.bits() as u32;
        regs.d[5] = rng.bits() as u32;
        regs.d[2] = (case % 16) as u32;
        board.ram.copy_from_slice(m.ram.image());
        let result = board.run_until(0x8a63c, regs, &[0x8aa3a, 0x8afca]).unwrap();
        assert!(result.faults.is_empty());
        record_movement_coverage(&mut board);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        let expected = if result.stopped_at == Some(0x8afca) {
            None
        } else {
            Some((result.registers.d[0] as i16, result.registers.d[1] as i16))
        };
        assert_eq!(
            ghost_state::frame_goal(&mut m, t, regs.d[4], regs.d[5], regs.d[2] as u16),
            expected
        );
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "frame goal {case}: {diffs:#?}");
    }
}

#[test]
fn ghost_special_constructor_boundaries_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::ghost_state;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x8ccee);
    for entry in [0x8ccee, 0x8d9ec] {
        for case in 0..12 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let other = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            m.ram.set_l(0x406b62, 0xa73d2);
            m.ram.set_w(0x406ee2, [0, 8, 12][case % 3]);
            m.ram.set_w(0x407a48, 0);
            m.ram.set_w(t + 20, 44);
            m.ram.set_w(t + 46, [64, 68, 69][case / 3 % 3]);
            m.ram.set_b(t + 54, 0);
            m.ram.set_b(t + 95, if case >= 9 { 1 } else { 0 });
            m.ram.set_w(t + 44, 1);
            m.ram
                .set_w(t + 32, (120i16 + [-1, 0, 1][case / 3 % 3]) as u16);
            m.ram.set_w(t + 36, (-120i16) as u16);
            m.ram.set_w(other + 32, 120);
            m.ram.set_w(other + 36, (-120i16) as u16);
            for offset in 0..1024 {
                m.ram.set_b(0x4074d2 + offset, 0);
            }
            let mut regs = Registers::default();
            regs.a[5] = t;
            regs.a[4] = other;
            regs.d[1] = rng.bits() as u32;
            m.residue.d[1] = regs.d[1];
            m.ram
                .set_l(regs.sp, if entry == 0x8d9ec { 0x89c18 } else { SENTINEL });
            m.ram.set_l(regs.sp + 4, SENTINEL);
            board.ram.copy_from_slice(m.ram.image());
            board.vdp = m.vdp.clone();
            let result = board.run_until(entry, regs, &[]).unwrap();
            assert!(result.faults.is_empty());
            record_movement_coverage(&mut board);
            let mut reference = m.clone();
            reference.ram.image_mut().copy_from_slice(&board.ram);
            reference.vdp = board.vdp.clone();
            if entry == 0x8ccee {
                ghost_state::begin_combination(&mut m, &p, t, other);
            } else {
                ghost_state::begin_placement(&mut m, &p, t);
            }
            let diffs = machine_differences(&m, &reference, 16);
            assert!(
                diffs.is_empty(),
                "constructor {entry:x} case {case}: {diffs:#?}"
            );
            assert_eq!(
                m.residue.d[1], result.registers.d[1],
                "constructor D1 {entry:x} case {case}"
            );
        }
    }
}

#[test]
fn ghost_full_item_pool_fallback_matches_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::ghost_state;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_some();
    let mut rng = Rng(0x8d9d0);
    for direction in 0..4u32 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        for (address, value) in [
            (0x406ee2, 0),
            (0x406eee, 0),
            (0x406f94, 0),
            (0x406f90, 0),
            (0x406fde, 0),
            (0x406fdc, 0),
            (0x406fa6, 0),
            (0x406fa8, 1),
            (0x407a48, 11),
            (0x406f70, 80),
            (0x406f72, (-200i16) as u16),
        ] {
            m.ram.set_w(address, value);
        }
        m.ram.set_b(0x406f89, 1);
        m.ram.set_l(0x406e68, tasks::BLOCKS);
        m.ram.set_l(0x406b62, 0xa73d2);
        for slot in [0x406e78, 0x406e7c, 0x406e80, 0x406e84] {
            m.ram.set_l(slot, 0);
        }
        m.ram.set_w(t + 20, 44);
        m.ram.set_l(t + 28, 0x898cc);
        m.ram.set_w(t + 32, 120);
        m.ram.set_w(t + 36, (-120i16) as u16);
        m.ram.set_w(t + 44, 1);
        m.ram.set_w(t + 46, 100);
        m.ram.set_w(t + 58, 256);
        m.ram.set_b(t + 64, direction as u8);
        m.ram.set_b(t + 65, direction as u8);
        m.ram.set_w(t + 60, p.w(0x89880 + direction * 2));
        m.ram.set_w(t + 62, p.w(0x89888 + direction * 2));
        m.ram.set_w(t + 80, 1024);
        m.ram.set_w(t + 82, 1024);
        for offset in 0..1024 {
            m.ram.set_b(0x407012 + offset, 1);
            m.ram.set_b(0x4074d2 + offset, 0);
        }
        for record in 0..250 {
            m.ram.set_b(0x407a4c + record * 6, 0);
        }
        // Same RAM/VDP state, one inherited register bit flipped per run.
        // Cover frightened entry and the full placement-pool fallback.
        for frightened in [false, true] {
            let mut m = m.clone();
            m.ram.set_b(0x406eea, 1);
            m.ram.set_b(t + 95, u8::from(frightened));
            m.ram.set_b(t + 54, 3);
            m.ram.set_w(t + 56, 0);
            for entry in [0x898cc, 0x89890, 0x8989e] {
                let run = |d: [u32; 8]| {
                    let mut b = ncv2_oracle::Board::new(&roms.maincpu);
                    b.ram.copy_from_slice(m.ram.image());
                    b.vdp = m.vdp.clone();
                    let mut regs = Registers {
                        d,
                        ..Registers::default()
                    };
                    regs.d[0] = t;
                    regs.a[5] = t;
                    regs.a[6] = 0x400800;
                    regs.sp = 0x40ff00;
                    b.call(entry, regs).unwrap();
                    let mut result = m.clone();
                    result.ram.image_mut().copy_from_slice(&b.ram);
                    result.vdp = b.vdp;
                    result
                };
                let mut d = [0; 8];
                d[1] = 0x12345678;
                d[4] = [120, 0x7fff, 0xffff, 0x80ff][direction as usize] << 16;
                d[5] = u32::from((-120i16) as u16) << 16;
                let baseline = run(d);
                for reg in [1, 4, 5, 7] {
                    let mut observed = 0u32;
                    for bit in 0..32 {
                        let mut changed = d;
                        changed[reg] ^= 1 << bit;
                        if !machine_differences(&baseline, &run(changed), 1).is_empty() {
                            observed |= 1 << bit;
                        }
                    }
                    let mask = ghost_state::HANDLERS
                        .iter()
                        .find(|native| native.address == entry)
                        .unwrap()
                        .inherited
                        .d[reg];
                    assert_eq!(
                        observed & !mask,
                        0,
                        "{entry:x} D{reg} direction {direction}"
                    );
                    if frightened && reg == 1 {
                        assert_eq!(observed, 0xff, "{entry:x}: frightened entry consumes D1.b");
                    }
                }
            }
        }
        let mut regs = Registers::default();
        regs.a[5] = t;
        regs.d[0] = t;
        regs.d[1] = rng.bits() as u32;
        regs.d[4] = (120 << 16) | rng.below(65536) as u32;
        regs.d[5] = (((-120i16) as u16 as u32) << 16) | rng.below(65536) as u32;
        m.residue.d = regs.d;
        board.ram.copy_from_slice(m.ram.image());
        board.vdp = m.vdp.clone();
        let result = board.run_until(0x89a30, regs, &[0x89d5e]).unwrap();
        assert_eq!(result.stopped_at, Some(0x89d5e));
        assert!(result.faults.is_empty());
        record_movement_coverage(&mut board);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&board.ram);
        reference.vdp = board.vdp.clone();
        assert!(!ghost_state::kind_action(&mut m, &p, t));
        let diffs = machine_differences(&m, &reference, 16);
        assert!(
            diffs.is_empty(),
            "full item pool direction {direction}: {diffs:#?}"
        );
    }
}

#[test]
fn round_item_creation_matches_original() {
    let Some(roms) = roms() else {
        return;
    };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb1c90);
    for case in 0..160 {
        for entry in [0xb1c90, 0xa6682] {
            let mut m = random_machine(&mut rng, 0);
            ncv2_core::system::tasks::init(&mut m.ram);
            let t = ncv2_core::system::tasks::BLOCKS;
            m.ram.set_w(0x406ee4, 1 + rng.below(24) as u16);
            m.ram.set_w(
                0x406f36,
                [16, 24, 32, 36, 40, 44, 48][rng.below(7) as usize],
            );
            m.ram.set_w(0x406f38, if rng.chance(50) { 0 } else { 16 });
            m.ram.set_w(0x406f9e, rng.below(4) as u16);
            m.ram.set_w(0x406fe2, rng.below(16) as u16);
            m.ram.set_l(0x406b62, 0xa73d2);
            m.ram.set_l(0x406ea4, 0xa666c);
            let mut regs = Registers::default();
            regs.a[5] = t;
            regs.a[6] = 0x400800;
            if case < 64 && entry == 0xb1c90 {
                m.ram.set_w(0x406f36, 48);
                m.ram.set_w(0x406eee, 2 * (case % 16) as u16);
                m.ram.set_w(0x406ee4, 6 + (case / 32) as u16);
                m.ram.set_w(0x406f9e, (case / 16 % 2) as u16 * 2);
            }
            round_check_residue_and_trace(&roms, &m, entry, t);
            let result = oracle.simulate(&m, entry, regs);
            let mut reference = m.clone();
            apply_vdp_result(&mut reference, result);
            if entry == 0xb1c90 {
                pacman_arrangement::round_items::item(&mut m, &p, t);
            } else {
                pacman_arrangement::round_items::bonus(&mut m, &p, t);
            }
            let diffs = machine_differences(&m, &reference, 16);
            assert!(diffs.is_empty(), "{entry:x} case {case}: {diffs:#?}");
        }
    }
}

#[test]
fn round_digits_match_original() {
    let Some(roms) = roms() else {
        return;
    };
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x9079e);
    for _ in 0..32 {
        let mut m = random_machine(&mut rng, 0);
        let mut regs = Registers::default();
        regs.d[0] = rng.bits() as u32;
        regs.a[0] = VDP_BASE + 10;
        regs.a[1] = VDP_BASE + 8;
        regs.a[2] = VDP_BASE;
        let result = oracle.simulate(&m, 0x9079e, regs);
        let mut reference = m.clone();
        apply_vdp_result(&mut reference, result);
        pacman_arrangement::round_items::digits(&mut m, regs.d[0]);
        assert!(machine_differences(&m, &reference, 16).is_empty());
    }
}

#[test]
fn round_tick_uncommon_paths_match_original() {
    let Some(roms) = roms() else {
        return;
    };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x97350);
    for case in 0..240 {
        let mut m = random_machine(&mut rng, 0);
        m.residue.d[1] = rng.bits() as u32;
        m.residue.d[3] = rng.bits() as u32;
        ncv2_core::system::tasks::init(&mut m.ram);
        let t = ncv2_core::system::tasks::BLOCKS;
        m.ram.set_w(0x406ee2, if case % 8 == 0 { 8 } else { 0 });
        for a in [0x406e70, 0x406e74] {
            m.ram.set_l(a, 0x401000);
        }
        m.ram.set_l(0x406b62, 0xa73d2);
        m.ram.set_l(0x406ea4, 0xa666c);
        m.ram.set_w(0x406ec0, 0);
        m.ram.set_w(0x406ec2, 48);
        m.ram.set_w(
            0x406f90,
            [0, 1, 7, 17, 145, 153, 200][rng.below(7) as usize],
        );
        m.ram.set_w(0x406f92, 240);
        m.ram.set_w(t + 48, rng.below(500) as u16);
        m.ram.set_w(t + 50, [0, 0x8000, 349][rng.below(3) as usize]);
        m.ram.set_w(t + 56, [0, 1, 65535][rng.below(3) as usize]);
        m.ram.set_w(0x406f42, [0, 1, 8][rng.below(3) as usize]);
        m.ram.set_w(0x406f3c, 0);
        m.ram.set_w(0x406f34, 0);
        m.ram
            .set_w(0x406f36, [0, 32, 36, 48][rng.below(4) as usize]);
        m.ram.set_w(0x406f38, 0);
        m.ram.set_w(0x406f3e, 0);
        m.ram.set_w(0x406fe2, rng.below(16) as u16);
        m.ram
            .set_l(0x406e88, if case % 2 == 0 { 0 } else { 0x402000 });
        m.ram.set_l(0x402000 + 116, 0);
        m.ram
            .set_w(0x402000 + 44, if case % 3 == 0 { 0 } else { 1 });
        m.ram.set_b(0x402000 + 54, (case % 3) as u8);
        m.ram.set_w(0x406f82, 4 * rng.below(5) as u16);
        m.ram.set_l(0x406f8c, 0x99a94);
        for i in 0..5 {
            m.ram.set_l(0x406e90 + 4 * i, 0x401100 + 128 * i);
        }
        m.ram.set_l(t + 12, t);
        m.ram.set_l(t + 28, 0x97350);
        for i in 0..2 {
            m.ram.set_l(
                0x406e78 + 4 * i,
                if rng.chance(50) {
                    0
                } else {
                    0x401400 + 128 * i
                },
            );
        }
        m.ram.set_w(0x407a48, if case % 3 == 0 { 0 } else { 20 });
        m.ram.set_l(0x406e74, 0x401080);
        m.ram.set_w(0x406f40, if case % 2 == 0 { 0 } else { 1 });
        m.ram.set_w(0x406f94, [0, 1, 100, 500][case % 4]);
        if case % 3 == 0 {
            m.ram.set_w(0x406f3c, 65534);
            m.ram.set_w(0x406f3e, 65534);
        }
        if case % 2 == 0 {
            m.ram.set_w(0x406fe4, 40);
            m.ram.set_w(0x406fe6, 40);
            m.ram.set_w(0x406ff2, 0);
        }
        if case % 9 == 0 {
            m.ram.set_w(t + 48, 65535);
        }
        m.ram.set_w(0x406ef0, 65535);
        m.ram.set_w(t + 58, if case % 6 == 0 { 0 } else { 10 });
        if case % 6 == 3 {
            m.ram.set_w(t + 48, 500);
        }
        for i in 0..2 {
            let player = m.ram.l(0x406e78 + 4 * i);
            if player != 0 {
                m.ram.set_w(player + 56, if case % 6 == 0 { 0 } else { 1 });
            }
        }
        if case % 4 == 0 {
            m.ram.set_b(0x406f7e, 0);
            m.ram.set_b(0x406f7f, 1);
            m.ram.set_b(0x406f99, 0x80);
        }
        if case % 15 == 0 {
            m.ram.set_b(0x402000 + 54, 1);
            m.ram.set_w(0x402000 + 44, 0);
            m.ram.set_w(0x406f94, 100);
            m.ram.set_w(0x406f90, 50);
        }
        if case % 17 == 0 {
            m.ram.set_w(0x406f90, 0);
            m.ram.set_w(0x406f8a, 0);
            m.ram.set_w(0x406f96, 0);
        }
        round_check_residue_and_trace(&roms, &m, 0x97350, t);
        let diffs = compare_routine(&roms, &m, 0x97350, t, |m| {
            pacman_arrangement::round_tick::tick(m, &p, t)
        });
        assert!(diffs.is_empty(), "case {case}: {diffs:#?}");
    }
}

#[test]
fn round_animation_uncommon_paths_match_original() {
    let Some(roms) = roms() else {
        return;
    };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x968e8);
    for case in 0..96 {
        let mut m = random_machine(&mut rng, 0);
        for reg in [1, 4, 5] {
            m.residue.d[reg] = rng.bits() as u32;
        }
        ncv2_core::system::tasks::init(&mut m.ram);
        let _tail =
            ncv2_core::system::tasks::spawn(&mut m.ram, ncv2_core::system::tasks::BLOCKS, 2)
                .unwrap();
        let t = ncv2_core::system::tasks::spawn(&mut m.ram, ncv2_core::system::tasks::BLOCKS, 2)
            .unwrap();
        let config = p.l(p.l(0x9f3b4 + 4 * (1 + rng.below(22) as u32)) + 4);
        m.ram.set_l(0x406ea8, config);
        m.ram.set_w(
            0x406ee2,
            [0, 8, 12][(case % 12 == 0) as usize + (case % 13 == 0) as usize],
        );
        m.ram.set_w(t + 46, 1 + (case % 7) as u16);
        m.ram.set_w(t + 48, 4);
        m.ram.set_w(t + 50, (case % 4) as u16);
        m.ram.set_w(t + 52, 4);
        for i in 0..7 {
            m.ram.set_w(t + 54 + 2 * i, rng.below(3) as u16);
            m.ram.set_b(t + 68 + i, (case % 2) as u8);
        }
        for (i, stream) in [
            0x96d0e, 0x96e3a, 0x96f0e, 0x96f4a, 0x96d0e, 0x96d0e, 0x96d0e,
        ]
        .into_iter()
        .enumerate()
        {
            m.ram.set_l(t + 82 + 4 * i as u32, stream);
        }
        for i in 0..250 {
            let a = 0x407a4c + 6 * i;
            m.ram
                .set_b(a, [0, 31, 32, 64, 65, 96, 128][rng.below(7) as usize]);
            let group = rng.below(7) as usize;
            m.ram
                .set_b(a + 1, ((group as u8) << 5) | rng.below(4) as u8);
            let stream = [
                0x96d0e, 0x96e3a, 0x96f0e, 0x96f4a, 0x96d0e, 0x96d0e, 0x96d0e,
            ][group];
            let end = (0..255).find(|i| p.b(stream + i) == 255).unwrap() as u8;
            m.ram.set_b(a + 3, if rng.chance(20) { end } else { 0 });
        }
        round_check_residue_and_trace(&roms, &m, 0x968e8, t);
        let diffs = compare_routine(&roms, &m, 0x968e8, t, |m| {
            pacman_arrangement::round_animation::tick(m, &p, t)
        });
        assert!(diffs.is_empty(), "case {case}: {diffs:#?}");
    }
}

#[test]
fn round_animation_initialization_matches_original() {
    let Some(roms) = roms() else {
        return;
    };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x96786);
    for case in 0..32 {
        let mut m = random_machine(&mut rng, 0);
        for reg in [1, 3, 4, 5] {
            m.residue.d[reg] = rng.bits() as u32;
        }
        ncv2_core::system::tasks::init(&mut m.ram);
        let t = ncv2_core::system::tasks::BLOCKS;
        let config = p.l(p.l(0x9f3b4 + 4 * (1 + case % 22)) + 4);
        m.ram.set_l(0x406ea8, config);
        m.ram.set_w(0x406ee2, if case % 3 == 0 { 8 } else { 0 });
        if case % 2 == 0 {
            for i in 0..250 {
                let a = 0x407a4c + 6 * i;
                m.ram.set_b(a, 0);
                m.ram.set_b(a + 1, (rng.below(7) as u8) << 5);
                m.ram.set_l(a + 2, rng.bits() as u32);
            }
        } else {
            for a in (0x407a4c..0x408028).step_by(2) {
                m.ram.set_w(a, 0x8000);
            }
        }
        round_check_residue_and_trace(&roms, &m, 0x96786, t);
        let diffs = compare_routine(&roms, &m, 0x96786, t, |m| {
            pacman_arrangement::round_animation::init(m, &p, t)
        });
        assert!(diffs.is_empty(), "case {case}: {diffs:#?}");
    }
}

// Check forwarded D1 and animation D3/D4/D5 as well as machine state. Optional instruction evidence
// leaves the oracle/testkit harness and its comparisons unchanged.
fn round_check_residue_and_trace(roms: &ncv2_rom::RomSet, m: &Machine, entry: u32, t: u32) {
    let path = std::env::var("NCV2_ROUTINE_COVERAGE").ok();
    use std::io::Write;
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.ram.copy_from_slice(m.ram.image());
    board.vdp = m.vdp.clone();
    board.eeprom.copy_from_slice(&m.eeprom[..]);
    board.trace_pcs = path.is_some();
    let mut r = Registers {
        d: m.residue.d,
        ..Registers::default()
    };
    r.d[0] = t;
    r.a[5] = t;
    r.a[6] = 0x400800;
    r.sp = 0x40ff00;
    let outcome = board.call(entry, r).unwrap();
    if let Some(handler) = match entry {
        0x97350 => Some(pacman_arrangement::round_tick::tick as pacman_arrangement::Handler),
        0x968e8 => Some(pacman_arrangement::round_animation::tick as pacman_arrangement::Handler),
        0x96786 => Some(pacman_arrangement::round_animation::init as pacman_arrangement::Handler),
        _ => None,
    } {
        let mut native = m.clone();
        handler(&mut native, &Program::new(roms).unwrap(), t);
        use ncv2_core::system::PartialTasks;
        let mask = pacman_arrangement::Game::new(roms).unwrap().read_anywhere();
        let wrong = native
            .residue
            .differing(&ncv2_testkit::residue_of(&outcome.registers), &mask);
        assert!(wrong.is_empty(), "{entry:x}: outgoing residue {wrong:x?}");
        for reg in if entry == 0x97350 {
            &[1, 3][..]
        } else {
            &[1, 3, 4, 5][..]
        } {
            assert_eq!(
                native.residue.d[*reg], outcome.registers.d[*reg],
                "{entry:x}: forwarded D{reg}"
            );
        }
    }
    let Some(path) = path else {
        return;
    };
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    for pc in board.visited {
        writeln!(file, "{pc:x}").unwrap();
    }
}

#[test]
fn palette_selected_count_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    for mask in [15, 0x8089, 0xffff] {
        for count in [0, 1, 2, 3] {
            for flags in [0, 4, 8, 12] {
                let mut m = Machine::default();
                m.ram.image_mut().fill(0x55);
                let mut regs = Registers::default();
                regs.d[0] = 5;
                regs.d[1] = mask;
                regs.d[2] = (flags << 16) | count;
                let original = OracleTasks::new(&roms).simulate(&m, 0x843da, regs);
                let mut reference = m.clone();
                reference.ram.image_mut().copy_from_slice(&original.ram);
                reference.vdp = original.vdp;
                pacman_arrangement::round_video::palettes(&mut m, &p, 5, mask as u16, regs.d[2]);
                let diffs = machine_differences(&m, &reference, 16);
                assert!(
                    diffs.is_empty(),
                    "mask {mask:x} count {count} flags {flags}: {diffs:?}"
                );
            }
        }
    }
}

#[test]
fn intermission_display_unseen_paths_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    use pacman_arrangement::{Game, intermission};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = Game::new(&roms).unwrap().read_anywhere();
    let mut rng = Rng(0x8697_8123);
    let mut oracle = OracleTasks::new(&roms);
    for case in 0..192 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        m.ram.set_l(t + 28, 0x86978);
        m.ram.set_b(global(37), if case % 2 == 0 { 16 } else { 0 });
        m.ram.set_b(global(39), 16);
        m.ram.set_w(global(182), (case % 3 == 0) as u16);
        m.ram.set_w(0x406fdc, [0, 1, 0x8000, 0xffff][case % 4]);
        m.ram.set_w(t + 74, [0, 1, 2, 0x8000][case % 4]);
        m.ram.set_w(t + 76, rng.below(20) as u16);
        m.ram.set_b(0x406b00, [4, 0, 128, 255][case % 4]);
        m.ram.set_w(global(206), [0, 1, 9, 10, 65535][case % 5]);
        m.ram.set_b(global(202), rng.below(5) as u8);
        m.ram.set_b(global(203), [1, 2, 255][case % 3]);
        m.ram.set_l(global(214), if case % 4 == 0 { 1 } else { 0 });
        m.ram.set_l(global(218), if case % 7 == 0 { 1 } else { 0 });
        m.ram.set_w(0x406e66, rng.below(64) as u16);
        m.ram.set_w(0x406eec, (case % 5 == 0) as u16);
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.d[0] = t;
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        let expected = oracle.simulate(&m, 0x86978, regs);
        let mut native = m.clone();
        intermission::display(&mut native, &p, t);
        let wrong = native
            .residue
            .differing(&ncv2_testkit::residue_of(&expected.registers), &mask);
        assert!(wrong.is_empty(), "case {case} residue: {wrong:x?}");
        let mut reference = m.clone();
        apply_vdp_result(&mut reference, expected);
        let diffs = machine_differences(&native, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:#?}");
        if let Ok(path) = std::env::var("NCV2_ROUTINE_COVERAGE") {
            use std::io::Write;
            let mut b = ncv2_oracle::Board::new(&roms.maincpu);
            b.ram.copy_from_slice(m.ram.image());
            b.vdp = m.vdp.clone();
            b.eeprom.copy_from_slice(&m.eeprom[..]);
            b.trace_pcs = true;
            regs.sp = 0x40ff00;
            b.call(0x86978, regs).unwrap();
            let mut f = std::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(path)
                .unwrap();
            for pc in b.visited {
                writeln!(f, "{pc:x}").unwrap();
            }
        }
    }
}

/// Alternate scene setup and button-skip paths absent from the recorded session.
#[test]
fn instructions_scene_alternate_and_skip_paths_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else {
        return;
    };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x3e396);
    for case in 0..128 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        tasks::spawn(&mut m.ram, parent, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, parent, 2).unwrap();
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        for address in 0x409300..0x40e000 {
            m.ram.set_b(address, (address as u8).wrapping_mul(37) | 1);
        }
        m.ram.set_w(t + 54, (case % 6) as u16);
        m.ram.set_w(t + 62, 1);
        m.ram.set_w(t + 74, 0);
        m.ram.set_w(global(214), u16::from(case % 4 == 1));
        m.ram.set_w(global(216), u16::from(case % 4 >= 2));
        m.ram.set_b(global(37), if case % 4 == 1 { 16 } else { 0 });
        m.ram.set_b(global(39), if case % 4 == 2 { 16 } else { 0 });
        instructions_compare(&roms, &p, &mut m, t, 0x3e396, &mask);
    }
}

fn instructions_compare(
    roms: &ncv2_rom::RomSet,
    p: &Program,
    m: &mut Machine,
    t: u32,
    entry: u32,
    mask: &ncv2_core::system::Residue,
) {
    use ncv2_core::system::PartialTasks;
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.ram.copy_from_slice(m.ram.image());
    board.vdp = m.vdp.clone();
    board.eeprom.copy_from_slice(&m.eeprom[..]);
    board.acks = ncv2_testkit::SUB_ACKS.to_vec();
    board.trace_pcs = true;
    let mut regs = Registers {
        d: m.residue.d,
        ..Registers::default()
    };
    regs.d[0] = t;
    regs.a[5] = t;
    regs.a[6] = 0x400800;
    regs.sp = ncv2_oracle::DEFAULT_SP;
    let outcome = board.call(entry, regs).unwrap();
    assert!(
        outcome.faults.is_empty(),
        "{entry:x} state {} task {t:x}: {:?}",
        m.ram.w(t + 54),
        outcome.faults
    );
    if let Some(path) = std::env::var_os("NCV2_ROUTINE_COVERAGE") {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        for pc in board.visited.iter() {
            writeln!(file, "{pc:x}").unwrap();
        }
    }
    let mut game = pacman_arrangement::Game::new(roms).unwrap();
    assert!(game.try_run(m, entry, t));
    let reference = ncv2_testkit::machine_from_board(&board);
    let diffs = machine_differences(m, &reference, 16);
    assert!(diffs.is_empty(), "{entry:x}: {diffs:#?}");
    let wrong = m
        .residue
        .differing(&ncv2_testkit::residue_of(&outcome.registers), mask);
    assert!(wrong.is_empty(), "{entry:x}: residue {wrong:x?}");
    let _ = p;
}

/// Plane A is the other branch of the scene's register-preserving rectangle helper.
#[test]
fn instructions_rectangle_plane_a_matches_original() {
    use ncv2_core::system::PartialTasks;
    let Some(roms) = roms() else {
        return;
    };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x3fcfe);
    for _ in 0..32 {
        let mut m = random_machine(&mut rng, 0);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.d[0] = 0;
        regs.d[1] &= 0xffff0000;
        regs.d[2] = (regs.d[2] & 0xffff0000) | 28;
        regs.d[3] = (regs.d[3] & 0xffff0000) | 36;
        regs.d[4] &= 0xffff0000;
        regs.d[5] &= 0xffff0000;
        regs.a[0] = 0x3fd54;
        regs.sp = ncv2_oracle::DEFAULT_SP;
        m.residue.d = regs.d;
        let mut board = ncv2_oracle::Board::new(&roms.maincpu);
        board.ram.copy_from_slice(m.ram.image());
        board.vdp = m.vdp.clone();
        board.trace_pcs = true;
        let result = board.call(0x3fcfe, regs).unwrap();
        assert!(result.faults.is_empty());
        if let Some(path) = std::env::var_os("NCV2_ROUTINE_COVERAGE") {
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .unwrap();
            for pc in board.visited.iter() {
                writeln!(file, "{pc:x}").unwrap();
            }
        }
        let mut reference = m.clone();
        pacman_arrangement::instructions::draw_background(&mut m, &p, false);
        reference.ram.image_mut().copy_from_slice(&board.ram);
        reference.vdp = board.vdp;
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "{diffs:?}");
        assert!(
            m.residue
                .differing(&ncv2_testkit::residue_of(&result.registers), &mask)
                .is_empty()
        );
    }
}

/// The recorded scene misses alternate palette ordering and the alternate edge colour.
#[test]
fn instructions_alternate_palette_and_glyph_paths_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else {
        return;
    };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x3fb8a);
    for entry in [0x3fb8a, 0x3fc8e] {
        for case in 0..64 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            m.ram.set_w(t + 54, u16::from(entry == 0x3fb8a));
            m.ram.set_w(t + 58, 0);
            m.ram.set_w(parent + 62, 1);
            m.ram.set_w(tasks::BLOCKS + 62, 1);
            m.ram.set_w(t + 70, (case % 12) as u16);
            m.ram.set_w(parent + 70, 10 + (case % 2) as u16);
            m.ram.set_w(0x4004fc, 0);
            m.ram.set_w(0x4004fe, (case % 2) as u16);
            instructions_compare(&roms, &p, &mut m, t, entry, &mask);
        }
    }
}

#[test]
fn intermission_completion_unseen_paths_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x87052);
    for case in 0..64 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        m.ram.set_l(t + 28, 0x87052);
        m.ram
            .set_w(0x406ee4, [0, 10, 11, 21, 22, 23, 65535][case % 7]);
        m.ram.set_w(t + 124, (case % 2) as u16);
        m.ram.set_w(global(182), (case % 3 == 0) as u16);
        check_intermission_effect(
            &roms,
            &p,
            &m,
            t,
            0x87052,
            pacman_arrangement::intermission_effects::finish,
        );
    }
}

fn check_intermission_effect(
    roms: &ncv2_rom::RomSet,
    p: &Program,
    m: &Machine,
    t: u32,
    entry: u32,
    handler: pacman_arrangement::Handler,
) {
    use ncv2_core::system::PartialTasks;
    let regs = Registers {
        d: m.residue.d,
        a: [0, 0, 0, 0, 0, t, 0x400800],
        ..Registers::default()
    };
    let original = OracleTasks::new(roms).simulate(m, entry, regs);
    let mut native = m.clone();
    handler(&mut native, p, t);
    let mask = pacman_arrangement::Game::new(roms).unwrap().read_anywhere();
    if matches!(entry, 0x8546c | 0xa673a) {
        assert_eq!(
            native.residue.d[3], original.registers.d[3],
            "D3 at {entry:x}"
        );
    }
    let wrong = native
        .residue
        .differing(&ncv2_testkit::residue_of(&original.registers), &mask);
    assert!(wrong.is_empty(), "{entry:x} residue {wrong:x?}");
    let mut reference = m.clone();
    apply_vdp_result(&mut reference, original);
    let differences = machine_differences(&native, &reference, 16);
    assert!(differences.is_empty(), "{entry:x}: {differences:#?}");
    if let Ok(path) = std::env::var("NCV2_ROUTINE_COVERAGE") {
        use std::io::Write;
        let mut b = ncv2_oracle::Board::new(&roms.maincpu);
        b.ram.copy_from_slice(m.ram.image());
        b.vdp = m.vdp.clone();
        b.eeprom.copy_from_slice(&m.eeprom[..]);
        b.trace_pcs = true;
        b.call(entry, regs).unwrap();
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
            .unwrap();
        for pc in b.visited {
            writeln!(f, "{pc:x}").unwrap();
        }
    }
}

#[test]
fn intermission_spin_boundaries_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::intermission_effects::{spin, spin_init};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x87976);
    for case in 0..96 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        m.ram.set_w(t + 58, [0, 8, 65528, 256, 512][case % 5]);
        m.ram.set_w(t + 66, [0, 100, 65535][case % 3]);
        m.ram.set_l(t + 32, rng.bits() as u32);
        m.ram.set_w(t + 74, (case % 2) as u16);
        m.ram.set_b(t + 78, [0, 1, 2][case % 3]);
        m.ram.set_b(t + 79, [1, 2, 255][case % 3]);
        m.ram.set_w(t + 120, if case % 2 == 0 { 1 } else { 65535 });
        m.ram.set_w(t + 122, 16 * rng.below(16) as u16);
        m.ram.set_w(t + 124, [0, 3, 4, 5, 11][case % 5]);
        m.ram.set_w(global(1202), [0, 8191, 8192, 65535][case % 4]);
        for (entry, handler) in [
            (0x87976, spin_init as pacman_arrangement::Handler),
            (0x87996, spin),
        ] {
            check_intermission_effect(&roms, &p, &m, t, entry, handler);
        }
    }
}

#[test]
fn intermission_wipe_unseen_paths_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x87a12);
    for case in 0..64 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        m.ram
            .set_w(t + 74, [0, 28, 29, 40, 363, 364, 65535, 32767][case % 8]);
        m.ram.set_b(t + 78, [0, 1, 2, 128][case % 4]);
        m.ram.set_b(t + 79, 2);
        m.ram.set_w(t + 120, 16);
        m.ram.set_w(t + 122, rng.below(4) as u16);
        check_intermission_effect(
            &roms,
            &p,
            &m,
            t,
            0x87a12,
            pacman_arrangement::intermission_effects::wipe,
        );
        m.ram.set_w(t + 120, rng.below(8) as u16);
        m.ram
            .set_w(t + 74, [0, 28, 29, 40, 223, 224, 65535, 32767][case % 8]);
        check_intermission_effect(
            &roms,
            &p,
            &m,
            t,
            0x87a98,
            pacman_arrangement::intermission_effects::patterned_wipe,
        );
    }
}

#[test]
fn intermission_blink_boundaries_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x87b32);
    for case in 0..48 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        m.ram
            .set_w(t + 60, [0, 1, 65535, 32768, 32767, 256][case % 6]);
        m.ram.set_l(t + 32, rng.bits() as u32);
        m.ram.set_w(t + 66, [0, 1, 32767, 32768][case % 4]);
        check_intermission_effect(
            &roms,
            &p,
            &m,
            t,
            0x87b32,
            pacman_arrangement::intermission_effects::blink,
        );
    }
}

/// Register-group experiment for 0x8d104's palette-copy path.
#[test]
fn combined_ghost_inherited_register_groups() {
    let Some(roms) = roms() else { return };
    let mut m = Machine::default();
    let t = 0x401000;
    m.ram.set_w(t + 74, 135); // low nibble 7 selects level 128
    m.ram.set_w(t + 50, 2);
    m.ram.set_l(0x406ec8, 0x406863);
    for i in 0..900 {
        m.ram.set_b(0x406800 + i, (i % 64) as u8);
    }
    let mut regs = Registers::default();
    regs.d[0] = t;
    regs.a[5] = t;
    regs.a[6] = 0x400800;
    let mut oracle = OracleTasks::new(&roms);
    let baseline = oracle.simulate(&m, 0x8d104, regs);
    for group in 0..15 {
        let mut changed = regs;
        if group < 8 {
            changed.d[group] ^= u32::MAX;
        } else {
            changed.a[group - 8] ^= u32::MAX;
        }
        if group == 13 || group == 14 {
            continue;
        } // A5/A6 are explicit arguments
        let actual = oracle.simulate(&m, 0x8d104, changed);
        assert_eq!(
            actual.ram[..ncv2_testkit::STACK.start] != baseline.ram[..ncv2_testkit::STACK.start],
            group == 1,
            "register group {group}"
        );
    }
    for bit in 0..32 {
        let mut changed = regs;
        changed.d[1] ^= 1 << bit;
        let actual = oracle.simulate(&m, 0x8d104, changed);
        assert_eq!(
            actual.ram[..ncv2_testkit::STACK.start] != baseline.ram[..ncv2_testkit::STACK.start],
            bit == 31,
            "D1 bit {bit}"
        );
    }
}

/// Freeze/exit, rotation-wrap and merge variants absent from the game replay.
#[test]
fn combined_ghost_unseen_paths_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x8cd1a);
    for entry in [0x8cd1a, 0x8cdf2, 0x8ce58, 0x8cf5e, 0x8cfbe, 0x8d104] {
        for case in 0..96 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let _tail = tasks::spawn(&mut m.ram, parent, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            m.ram.set_l(t + 28, entry);
            m.ram.set_w(t + 26, (t - parent) as u16);
            m.ram.set_l(0x406e88, t);
            m.ram.set_l(0x406e8c, t);
            m.ram.set_l(t + 116, 0);
            m.ram.set_l(0x406b62, 0xa73d2);
            m.ram.set_w(0x406ee2, [0, 0, 8, 12][case % 4]);
            m.ram.set_b(0x406e67, (case % 2) as u8);
            m.ram.set_w(t + 32, 80);
            m.ram.set_w(t + 66, [79, 80, 81][case % 3]);
            m.ram
                .set_w(t + 36, if case % 8 == 3 { 0xfe00 } else { 100 });
            m.ram.set_w(t + 38, 0);
            m.ram.set_w(t + 68, [60, 100, 120][case % 3]);
            m.ram.set_w(t + 58, [0, 64, 128, 496, 0xffff][case % 5]);
            m.ram
                .set_w(t + 46, [0, 4, 5, 11, 128, 131, 196, 234][case % 8]);
            m.ram.set_w(t + 50, 2);
            m.ram.set_w(parent + 50, 3);
            m.ram.set_b(t + 78, if case % 3 == 0 { 3 } else { 0 });
            if entry >= 0x8cf5e {
                m.ram.set_w(t + 20, 32 + 4 * (case % 4) as u16);
                m.ram.set_b(t + 54, if case % 3 == 0 { 1 } else { 0 });
                m.ram.set_b(t + 95, if case % 2 == 0 { 1 } else { 0 });
                m.ram.set_b(t + 64, (case % 4) as u8);
                m.ram.set_w(t + 110, (case % 12) as u16);
                m.ram.set_w(
                    t + 74,
                    [255, 247, 239, 231, 227, 223, 219, 135, 131, 128, 127][case % 11],
                );
                m.ram.set_b(t + 78, [0, 1, 2, 127, 128, 255][case % 6]);
                m.ram.set_b(t + 79, (case % 2) as u8);
                m.ram.set_w(t + 100, 3);
                m.ram.set_w(t + 102, 80);
                m.ram.set_w(t + 104, 100);
                m.ram.set_l(t + 112, 0x898cc);
                m.ram.set_l(t + 120, 0x8d230 + 3 * (case % 7) as u32);
                m.ram.set_l(0x406ec8, 0x406893);
                m.ram.set_l(0x406ecc, 0x406863);
                m.ram.set_l(0x406ed0, 0x40681b);
                m.ram.set_w(0x406ed4, 4);
                m.ram.set_w(0x406f62, rng.below(20) as u16);
                for i in 0..4 {
                    m.ram.set_w(0x406f56 + 4 * i, 128 + 16 * i as u16);
                }
                if entry == 0x8cfbe && case == 6 {
                    m.ram.set_l(t + 120, 0x8d236);
                    m.ram.set_b(t + 78, 1);
                    m.ram.set_b(t + 79, 0);
                    while tasks::spawn(&mut m.ram, parent, 2).is_some() {}
                }
            }
            if entry == 0x8d104 && case < 2 {
                m.ram.set_w(t + 74, 131);
                m.ram.set_b(t + 78, 0);
                m.ram.set_w(t + 46, if case == 0 { 0 } else { 11 });
                m.ram.set_b(t + 64, if case == 0 { 0 } else { 3 });
                m.ram.set_w(t + 110, 5);
                m.ram.set_w(t + 58, 480);
                m.ram.set_w(0x406f62, 32 + rng.below(16) as u16);
            }
            instructions_compare(&roms, &p, &mut m, t, entry, &mask);
        }
    }
}

/// Countdown wrapping and non-expiry are absent from the short attract setup.
#[test]
fn attract_countdown_boundaries_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else {
        return;
    };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x85914);
    for entry in [0x85914, 0x85a6c] {
        for timer in [0, 3, 32768, 65535] {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            m.ram.set_w(t + 40, timer);
            m.ram.set_l(t + 28, entry);
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            instructions_compare(&roms, &p, &mut m, t, entry, &mask);
        }
    }
}

/// Signed rankings, ties and stage suffix branches are absent from the session.
#[test]
fn end_game_rankings_match_original() {
    use ncv2_core::system::PartialTasks;
    let Some(roms) = roms() else {
        return;
    };

    let mut rng = Rng(0xb1884);
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    for case in 0..128 {
        let mut m = random_machine(&mut rng, 0);
        for source in [310, 552, 566] {
            for i in 0..8 {
                m.ram.set_b(global(source) + i, rng.below(10) as u8);
            }
        }
        for (player, stage) in [0, 1, 2, 3, 22, 23, 24, 65535]
            .into_iter()
            .cycle()
            .skip(case)
            .take(2)
            .enumerate()
        {
            m.ram.set_l(
                0x406efe + player as u32 * 6,
                if case % 8 == 0 { 0 } else { rng.bits() as u32 },
            );
            m.ram.set_w(0x406f02 + player as u32 * 6, stage);
        }
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        let mut board = ncv2_oracle::Board::new(&roms.maincpu);
        board.ram.copy_from_slice(m.ram.image());
        board.vdp = m.vdp.clone();
        board.eeprom.copy_from_slice(&m.eeprom[..]);
        board.acks = ncv2_testkit::SUB_ACKS.to_vec();
        board.trace_pcs = true;
        let original = board.call(0xb1884, regs).unwrap();
        assert!(original.faults.is_empty());
        if let Some(path) = std::env::var_os("NCV2_ROUTINE_COVERAGE") {
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .unwrap();
            for pc in &board.visited {
                writeln!(file, "{pc:x}").unwrap();
            }
        }
        let expected = ncv2_testkit::residue_of(&original.registers);
        let reference = ncv2_testkit::machine_from_board(&board);
        root::rank_scores(&mut m);
        assert!(
            machine_differences(&m, &reference, 16).is_empty(),
            "case {case}"
        );
        assert!(
            m.residue.differing(&expected, &mask).is_empty(),
            "case {case}: residue"
        );
    }
}

/// Demo mode bypasses title actors; a full pool exercises silent and diagnostic failures.
#[test]
fn attract_start_alternate_paths_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else {
        return;
    };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x85a8e);
    for free in 0..=22 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        for _ in 0..125 - free {
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        }
        m.ram.set_l(t + 28, 0x85a8e);
        m.ram.set_w(global(182), u16::from(free == 22));
        m.ram.set_b(global(37), 0);
        m.ram.set_b(global(39), 0);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        instructions_compare(&roms, &p, &mut m, t, 0x85a8e, &mask);
    }
}

/// Root delays, descendant removal and a pending name-entry child.
#[test]
fn end_game_alternate_paths_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else {
        return;
    };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x8543e);
    for entry in [0x8543e, 0x8546c] {
        for case in 0..32 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let children = if entry == 0x8543e { case % 4 } else { 0 };
            for _ in 0..children {
                tasks::spawn(&mut m.ram, t, 2).unwrap();
            }
            m.ram.set_l(t + 28, entry);
            m.ram.set_l(t + 32, 0x8536c);
            m.ram.set_w(t + 40, [0, 1, 2, 65535][case as usize % 4]);
            m.ram.set_w(t + 120, if case % 2 == 0 { 0 } else { 1 });
            m.ram
                .set_l(0x406efe, if case % 2 == 0 { 0 } else { 0x12345678 });
            m.ram.set_l(0x406f04, 0);
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            instructions_compare(&roms, &p, &mut m, t, entry, &mask);
        }
    }
}

/// Continue choices for either player and timer boundaries absent from the replay.
#[test]
fn continue_choices_and_timer_residue_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x0009_4200_cafe);
    for case in 0..128 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let owner = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, owner, 2).unwrap();
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        if case % 11 == 0 {
            m.residue.d[7] = 0x12345678;
        }
        m.ram.set_l(t + 120, 0x406b7b);
        m.ram.set_l(t + 124, 0x409015);
        m.ram.set_b(t + 46, (case % 2) as u8);
        m.ram.set_w(t + 96, (case % 16) as u16);
        m.ram.set_l(0x406ff4, 0);
        let ghost = tasks::spawn(&mut m.ram, owner, 3).unwrap();
        m.ram.set_l(0x406e88, ghost);
        m.ram.set_l(ghost + 116, 0);
        m.ram.set_w(ghost + 58, [0, 256, 512][case % 3]);
        if case % 8 == 1 {
            let _follower = tasks::spawn(&mut m.ram, t, 2).unwrap();
            let old = tasks::spawn(&mut m.ram, t, 2).unwrap();
            m.ram.set_l(0x406ff4, old);
        }
        m.ram.set_w(0x406eec, [1, 256, 257][case % 3]);
        for offset in [214, 216, 218, 220] {
            m.ram.set_w(global(offset), 0);
        }
        if case % 4 != 0 {
            m.ram.set_w(global([214, 218, 220][case % 3]), 1);
        }
        m.ram.set_b(global(37), if case % 5 == 0 { 1 } else { 0 });
        m.ram.set_b(global(39), 0);
        m.ram.set_w(t + 88, [0, 1, 8, 9][case % 4]);
        m.ram.set_w(t + 90, [0, 1, 2, 80, 32768][case % 5]);
        for (local, offset) in [(100, 206), (102, 208)] {
            m.ram.set_w(
                t + local,
                m.ram.w(global(offset)).wrapping_add((case % 7 == 0) as u16),
            );
        }
        instructions_compare(&roms, &p, &mut m, t, 0x94200, &mask);
    }
}

/// Fade boundaries, including the final statistics event and both player records.
#[test]
fn continue_fade_unseen_paths_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x94a6a);
    for entry in [0x94a6a, 0x94bd4, 0x94f70] {
        for case in 0..64 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let _follower = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            m.ram.set_l(t + 120, 0x406b7b);
            m.ram.set_l(t + 124, 0x409015);
            m.ram.set_l(t + 48, 0x406800);
            m.ram.set_b(t + 46, (case % 2) as u8);
            m.ram.set_w(t + 74, [0, 1, 2, 67, 32768][case % 5]);
            m.ram
                .set_w(t + 88, [0, 4, 5, 128, 132, 259, 260, 415][case % 8]);
            m.ram.set_w(t + 96, (case % 16) as u16);
            m.ram.set_l(global(1224), 0x408100);
            if entry == 0x94f70 {
                m.ram.set_w(t + 74, [0, 1, 256][case % 3]);
                m.ram.set_w(t + 76, [0, 1, 124, 127, 128][case % 5]);
                m.ram.set_w(t + 42, 4);
                m.ram.set_w(t + 44, 128);
            }
            instructions_compare(&roms, &p, &mut m, t, entry, &mask);
        }
    }
}

/// Exhausted allocation leaves A5 at the parent in the original timeout helper.
#[test]
fn continue_timeout_exhaustion_matches_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let mut m = Machine::default();
    tasks::init(&mut m.ram);
    let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
    let t = tasks::spawn(&mut m.ram, parent, 2).unwrap();
    while tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).is_some() {}
    m.ram.set_l(parent + 28, 0x8536c);
    m.ram.set_l(t + 120, 0x406b7b);
    m.ram.set_l(t + 124, 0x409015);
    m.ram.set_w(t + 90, 1);
    let mut b = ncv2_oracle::Board::new(&roms.maincpu);
    b.ram.copy_from_slice(m.ram.image());
    b.trace_pcs = true;
    let mut regs = Registers::default();
    regs.a[5] = t;
    regs.a[6] = 0x400800;
    let outcome = b.call(0x94200, regs).unwrap();
    assert!(!outcome.faults.is_empty());
    if let Some(path) = std::env::var_os("NCV2_ROUTINE_COVERAGE") {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        for pc in &b.visited {
            writeln!(file, "{pc:x}").unwrap();
        }
    }
    let p = Program::new(&roms).unwrap();
    pacman_arrangement::player_continue::update(&mut m, &p, t);
    use ncv2_core::system::PartialTasks;
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let wrong = m
        .residue
        .differing(&ncv2_testkit::residue_of(&outcome.registers), &mask);
    assert!(wrong.is_empty(), "fault residue: {wrong:x?}");
    let reference = ncv2_testkit::machine_from_board(&b);
    let diffs = machine_differences(&m, &reference, 16);
    assert!(diffs.is_empty(), "{diffs:#?}");
    assert_eq!(
        m.halt,
        Some(ncv2_core::system::Halt::CpuFault { address: 0x94a74 })
    );
}

/// Motion clamp, animation wrap, parent exit flag and negative countdown digit.
#[test]
fn continue_sprite_unseen_paths_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x94c5e);
    for entry in [0x94c5e, 0x94c8c, 0x94d0a, 0x94d2c, 0x94d5a] {
        for case in 0..64 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let _follower = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            m.ram
                .set_l(t + 36, ([-400i32, -100, 0, 100][case % 4] << 16) as u32);
            m.ram.set_w(t + 58, [0, 1, 32, 1280][case % 4]);
            m.ram.set_w(t + 62, 32);
            m.ram.set_w(t + 68, (-100i16) as u16);
            m.ram.set_w(t + 74, [0, 1, 2, 4, 32768][case % 5]);
            m.ram.set_w(t + 76, 2 * (case % 23) as u16);
            m.ram.set_w(parent + 88, [0, 9, 65535][case % 3]);
            m.ram.set_w(parent + 98, (case % 3 == 0) as u16);
            m.ram.set_w(0x406ee2, if case % 2 == 0 { 8 } else { 12 });
            instructions_compare(&roms, &p, &mut m, t, entry, &mask);
        }
    }
}

/// Appearance initialization for both players, with and without the initial delay.
#[test]
fn player_appearance_unseen_paths_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x9533c);
    for case in 0..64 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let _follower = tasks::spawn(&mut m.ram, parent, 3).unwrap();
        let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        m.ram.set_b(t + 54, (case % 2) as u8);
        m.ram.set_b(0x406eea, (case % 3 != 0) as u8);
        m.ram.set_w(0x406eec, if case % 4 < 2 { 257 } else { 1 });
        m.ram.set_w(parent + 48, (case % 5 != 0) as u16);
        m.ram.set_w(t + 46, if case % 2 == 0 { 60 } else { 52 });
        m.ram.set_l(0x406b62, 0x882b0);
        if case == 62 {
            while tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).is_some() {}
        }
        instructions_compare(&roms, &p, &mut m, t, 0x9533c, &mask);
    }
}

#[test]
fn scene_transition_unseen_paths_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x86e76);
    for case in 0..24 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        m.ram.set_l(t + 28, 0x86e76);
        m.ram.set_l(t + 32, 0x86978);
        m.ram.set_w(t + 40, if case % 4 == 0 { 2 } else { 1 });
        m.ram.set_w(global(182), (case % 3 == 0) as u16);
        m.ram.set_b(global(580), (case / 3 % 2) as u8);
        m.ram.set_w(0x406ee4, [0, 1, 22, 2][case % 4]);
        m.ram.set_w(t + 124, 1);
        if [13, 22].contains(&case) {
            while tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).is_some() {}
        }
        check_intermission_effect(
            &roms,
            &p,
            &m,
            t,
            0x86ea0,
            pacman_arrangement::intermission_effects::reset_scene_children,
        );
        check_intermission_effect(
            &roms,
            &p,
            &m,
            t,
            0x86e76,
            pacman_arrangement::intermission_effects::reset_scene,
        );
    }
}

#[test]
fn bonus_object_unseen_paths_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xa673a);
    for case in 0..96 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let _follower = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let controller = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, controller, 3).unwrap();
        let ghost = tasks::spawn(&mut m.ram, controller, 3).unwrap();
        let player = tasks::spawn(&mut m.ram, controller, 3).unwrap();
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        m.ram.set_w(0x406ee2, if case % 8 == 0 { 20 } else { 0 });
        m.ram.set_w(global(182), (case % 2) as u16);
        m.ram.set_w(0x406eec, if case % 4 == 1 { 257 } else { 0 });
        m.ram
            .set_b(global(195), if (case / 6) % 2 == 0 { 4 } else { 0 });
        m.ram.set_l(0x406e88, if case % 7 == 0 { 0 } else { ghost });
        m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | (case % 117) as u32;
        m.ram.set_l(ghost + 116, 0);
        let y = rng.below(200) as u16;
        let x = rng.below(200) as u16;
        m.ram.set_w(t + 32, y);
        m.ram.set_w(t + 36, x);
        m.ram.set_w(t + 74, [0, 1, 2, 120, 121, 600][case % 6]);
        m.ram.set_w(t + 76, [0, 1, 2, 57, 116][case % 5]);
        m.ram.set_l(t + 120, if case % 2 == 0 { ghost } else { 0 });
        for object in [ghost, player] {
            let delta = [0i16, -4, -3, 3, 4, 100][(case + usize::from(object == player)) % 6];
            m.ram.set_w(object + 32, y.wrapping_add_signed(delta));
            m.ram.set_w(object + 36, x.wrapping_add_signed(delta));
        }
        m.ram.set_b(player + 54, ((case / 6) % 2) as u8);
        m.ram
            .set_l(0x406e78, if case % 3 == 0 { player } else { 0 });
        m.ram
            .set_l(0x406e7c, if case % 3 == 1 { player } else { 0 });
        m.ram.set_l(controller + 50, 0x100);
        m.ram.set_l(controller + 58, 0x100000);
        m.ram.set_l(controller + 64, 0x100000);
        m.ram.set_l(
            0x406fee,
            [0x100, 0x500, 0x1000, 0x1600, 0x3200, 0x5000, 0x10000][case % 7],
        );
        check_intermission_effect(
            &roms,
            &p,
            &m,
            t,
            0xa673a,
            pacman_arrangement::bonus_object::tick,
        );
    }
}

#[test]
fn scene_sprite_exhaustion_matches_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x9861a);
    for free in 0..8 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        while m.ram.w(global(856)) < 127 - free {
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        }
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        m.ram.set_l(t + 28, 0x9861a);
        check_intermission_effect(
            &roms,
            &p,
            &m,
            t,
            0x9861a,
            pacman_arrangement::scene_sprites::create,
        );
    }
}

#[test]
fn bonus_glyph_fault_paths_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0xa68aa);
    for points in [
        0, 0x100, 0x1000, 0x1600, 0x3200, 0x5000, 0x7600, 0x10000, 0x100000,
    ] {
        for free in 0..4 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            while m.ram.w(global(856)) < 127 - free {
                tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            }
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            if points == 0x100000 {
                m.residue.d[1] |= 0xff00;
            }
            m.ram.set_l(t + 28, 0xa673a);
            let mut regs = Registers {
                d: m.residue.d,
                ..Registers::default()
            };
            regs.d[0] = points;
            regs.a[5] = t;
            regs.a[6] = 0x400800;
            m.ram.set_l(regs.sp, SENTINEL);
            let mut board = ncv2_oracle::Board::new(&roms.maincpu);
            board.ram.copy_from_slice(m.ram.image());
            board.vdp = m.vdp.clone();
            board.eeprom.copy_from_slice(&m.eeprom[..]);
            board.trace_pcs = true;
            let out = board.run_until(0xa68aa, regs, &[0x8426a, 0xa6dc0]).unwrap();
            pacman_arrangement::bonus_object::glyphs(&mut m, &p, t, points);
            let diffs = machine_differences(&m, &ncv2_testkit::machine_from_board(&board), 16);
            assert!(diffs.is_empty(), "points {points:x} free {free}: {diffs:?}");
            let wrong = m
                .residue
                .differing(&ncv2_testkit::residue_of(&out.registers), &mask);
            assert!(
                wrong.is_empty(),
                "points {points:x} free {free}: residue {wrong:x?}"
            );
            let expected_halt = out.stopped_at.map(|pc| match pc {
                0xa6dc0 => ncv2_core::system::Halt::DiagnosticLoop { address: pc },
                0x8426a => ncv2_core::system::Halt::CpuFault { address: pc },
                _ => unreachable!(),
            });
            assert_eq!(m.halt, expected_halt);
            if let Some(path) = std::env::var_os("NCV2_ROUTINE_COVERAGE") {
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

#[test]
fn player_rejoin_wait_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x94ebe);
    for case in 0..48 {
        let mut m = random_machine(&mut rng, 0);
        let t = 0x401000;
        let player = (case % 2) as u8;
        m.ram.set_b(t + 46, player);
        m.ram
            .set_w(t + 88, [0, 1, 2, 120, 0x8000, 0xffff][case / 2 % 6]);
        m.ram.set_w(
            ncv2_core::system::global(218) + u32::from(player) * 2,
            (case / 12 % 2) as u16,
        );
        let mut registers = Registers::default();
        registers.a[5] = t;
        registers.a[6] = 0x400800;
        for d in &mut registers.d {
            *d = rng.bits() as u32;
        }
        let expected = oracle.simulate(&m, 0x94ebe, registers);
        m.residue.d = registers.d;
        pacman_arrangement::player_continue::wait_rejoin(&mut m, &p, t);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "rejoin case {case}: {diffs:?}");
        for index in [1, 4, 5, 7] {
            assert_eq!(
                m.residue.d[index], expected.registers.d[index],
                "rejoin case {case} D{index}"
            );
        }
    }
}

#[test]
fn ghost_exit_move_combined_frightened_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let t = 0x401000;
    for kind in [32, 36, 40, 44] {
        for frame in 0..12 {
            let mut m = Machine::default();
            m.ram.set_w(t + 20, kind);
            m.ram.set_w(t + 44, 2);
            m.ram.set_w(t + 46, 0x40 + frame);
            m.ram.set_b(t + 95, 1);
            m.ram.set_w(0x406f90, 120);
            m.ram.set_l(0x406b62, 0xa73d2);
            m.ram.set_w(t + 36, (-100i16) as u16);
            m.ram.set_w(0x406f76, (-120i16) as u16);
            m.ram.set_w(0x406f78, (-16i16) as u16);
            m.ram.set_b(t + 91, 2);
            let diffs = compare_round(&roms, &m, 0x88fd2, t, |m| {
                pacman_arrangement::ghost_entry::exit_move(m, &p, t);
            });
            assert!(diffs.is_empty(), "kind {kind} frame {frame}: {diffs:?}");
        }
    }
}

#[test]
fn ghost_exit_turn_combined_frightened_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let t = 0x401000;
    for kind in [32, 36, 40, 44] {
        for frame in 0..12 {
            let mut m = Machine::default();
            m.ram.set_w(t + 20, kind);
            m.ram.set_w(t + 44, 2);
            m.ram.set_w(t + 46, 0xa0 + frame);
            m.ram.set_b(t + 95, 1);
            m.ram.set_b(t + 78, 1);
            m.ram.set_w(0x406f90, 120);
            m.ram.set_l(0x406b62, 0xa73d2);
            m.ram.set_w(t + 36, (-100i16) as u16);
            m.ram.set_w(0x406f76, (-120i16) as u16);
            m.ram.set_w(0x406f78, (-16i16) as u16);
            m.ram.set_b(t + 91, 2);
            let diffs = compare_round(&roms, &m, 0x88ed8, t, |m| {
                pacman_arrangement::ghost_entry::exit_turn(m, &p, t);
            });
            assert!(diffs.is_empty(), "kind {kind} frame {frame}: {diffs:?}");
        }
    }
}

#[test]
fn ghost_movement_dash_residue_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    for direction in [1, 3] {
        let mut m = Machine::default();
        let t = 0x401000;
        let player = 0x401100;
        for at in 0x407012..0x4074d2 {
            m.ram.set_b(at, 1);
        }
        m.ram.set_l(t + 28, 0x898cc);
        m.ram.set_w(t + 20, 32);
        m.ram.set_l(t + 32, (95 << 16) | 0x9600);
        m.ram.set_l(t + 36, (-216i32 as u32) << 16);
        m.ram.set_w(t + 44, 2);
        m.ram.set_w(t + 58, 310);
        m.ram.set_w(t + 64, direction * 257);
        m.ram.set_w(t + 80, 1024);
        m.ram.set_w(t + 82, 1024);
        m.ram.set_b(0x406f89, 1);
        m.ram.set_w(0x406eee, 1);
        m.ram.set_l(0x406e78, player);
        m.ram.set_w(player + 32, 160);
        m.ram.set_w(player + 36, (-240i16) as u16);
        m.residue.d[4] = 0x72000000;
        let mut oracle = OracleTasks::new(&roms);
        oracle.registers.d = m.residue.d;
        let mut reference = m.clone();
        oracle.run_handler(&mut reference, 0x898cc, t);
        pacman_arrangement::ghost_state::movement(&mut m, &p, t);
        assert_eq!(reference.ram.l(t + 28), 0x8d3bc, "dash path");
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "direction {direction}: {diffs:?}");
        for i in [1, 4, 5] {
            assert_eq!(m.residue.d[i], oracle.registers.d[i], "D{i}");
        }
    }
}

#[test]
fn player_movement_early_exit_and_power_speed_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    for slope in [false, true] {
        let t = 0x401000;
        let mut m = Machine::default();
        for at in 0x407012..0x4074d2 {
            m.ram.set_b(at, 33);
        }
        m.ram.set_l(t + 28, 0x90b4e);
        m.ram.set_l(t + 32, (81 << 16) | 0x2100);
        m.ram.set_l(t + 36, (-272i32 as u32) << 16);
        m.ram.set_b(t + 55, 1);
        m.ram.set_w(t + 58, 275);
        m.ram.set_w(t + 60, 65535);
        m.ram.set_w(t + 64, 257);
        m.ram.set_b(t + 70, 1);
        m.ram.set_w(t + 80, 1024);
        m.ram.set_w(t + 82, 1024);
        m.ram.set_w(0x406f4c, 280);
        m.ram.set_w(0x406f4e, 320);
        m.ram.set_w(0x406f52, 8);
        m.ram.set_w(0x406f54, 496);
        m.ram.set_w(0x406f90, if slope { 0 } else { 120 });
        if slope {
            m.ram.set_b(0x407012 + 1097, 25);
        }
        m.residue.d[1] = 0x72000034;
        let mut oracle = OracleTasks::new(&roms);
        oracle.registers.d = m.residue.d;
        let mut reference = m.clone();
        oracle.run_handler(&mut reference, 0x90b4e, t);
        pacman_arrangement::player_movement::movement(&mut m, &p, t);
        if slope {
            assert_eq!(reference.ram.l(t + 28), 0x91b90, "early slope exit");
        }
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "slope {slope}: {diffs:?}");
        assert_eq!(m.residue.d[1], oracle.registers.d[1], "slope {slope}: D1");
    }
}

#[test]
fn map_animation_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::map_animation;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x9f192);
    for (entry, run) in [
        (0x9f182, map_animation::wait as pacman_arrangement::Handler),
        (0x9f192, map_animation::animate),
        (0x9f218, map_animation::expire),
    ] {
        for case in 0..160 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            m.ram.set_l(t + 66, 0x408100);
            m.ram.set_b(0x408100, if case % 7 == 0 { 0 } else { 0x10 });
            m.ram.set_w(0x406ee2, [0, 8, 12, 1][case % 4]);
            m.ram
                .set_w(t + 36, [-305i16, -299, -310, -320, 0][case % 5] as u16);
            m.ram.set_w(
                t + 74,
                if entry == 0x9f218 {
                    [0, 169, 170, 209, 210, 32767][case % 6]
                } else {
                    (case % 17) as u16
                },
            );
            m.ram.set_w(
                t + 76,
                if entry == 0x9f218 {
                    (case % 17) as u16
                } else {
                    [0, 1, 2, 32768, 65535][case % 5]
                },
            );
            m.ram.set_b(t + 78, [0, 1, 2, 4, 128, 255][case % 6]);
            let diffs = compare_region_port(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "{entry:x} case {case}: {diffs:?}");
        }
    }
}

// These ports forward D1 to the palette and ghost readers. Check nonzero
// inherited upper words as well as the RAM comparison and coverage trace.
fn compare_region_port(
    roms: &ncv2_rom::RomSet,
    machine: &Machine,
    entry: u32,
    task: u32,
    native: impl Fn(&mut Machine),
) -> Vec<String> {
    let diffs = compare_round(roms, machine, entry, task, &native);
    let mut m = machine.clone();
    m.residue.d[1] = 0x8bad_f00d;
    m.residue.d[3] = 0xa5c3_7e91;
    let mut registers = Registers {
        d: m.residue.d,
        ..Registers::default()
    };
    registers.a[5] = task;
    registers.a[6] = 0x400800;
    registers.d[0] = task;
    let expected = OracleTasks::new(roms).simulate(&m, entry, registers);
    native(&mut m);
    use ncv2_core::system::PartialTasks;
    let mask = pacman_arrangement::Game::new(roms).unwrap().read_anywhere();
    let wrong = m
        .residue
        .differing(&ncv2_testkit::residue_of(&expected.registers), &mask);
    assert!(wrong.is_empty(), "residue at {entry:x}: {wrong:x?}");
    diffs
}

#[test]
fn round_palette_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::round_palette;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xa714e);
    for (entry, run) in [
        (
            0xa7100,
            round_palette::init_interpolation as pacman_arrangement::Handler,
        ),
        (0xa714e, round_palette::interpolate),
        (0xa7296, round_palette::init_rotation),
        (0xa72e8, round_palette::rotate),
    ] {
        for case in 0..96 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            m.ram.set_l(0x406b62, 0xa73d2);
            m.ram.set_w(0x406ee2, [0, 7, 8, 12][case % 4]);
            m.ram
                .set_l(t + 120, if entry == 0xa714e { 41743 } else { 0x406869 });
            m.ram
                .set_l(t + 124, if entry == 0xa714e { 41791 } else { 0x406b02 });
            m.ram.set_l(t + 42, 41743);
            m.ram.set_l(t + 48, 0x406803);
            m.ram.set_w(t + 52, 2);
            m.ram.set_w(t + 74, [0, 120, 128, 136, 122, 138][case % 6]);
            m.ram.set_w(
                t + 76,
                if entry == 0xa714e {
                    [11, 14, 15][case % 3]
                } else {
                    [122, 123, 128, 137, 138][case % 5]
                },
            );
            if entry == 0xa72e8 {
                m.ram.set_w(t + 42, if case % 2 == 0 { 1 } else { 65535 });
            }
            m.ram.set_b(t + 78, [0, 1, 2, 128][case % 4]);
            m.ram.set_b(t + 79, 8);
            let diffs = compare_region_port(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "{entry:x} case {case}: {diffs:?}");
        }
    }
}

#[test]
fn ending_motion_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::ending_motion;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x98564);
    for (entry, run) in [
        (
            0x983e6,
            ending_motion::approach as pacman_arrangement::Handler,
        ),
        (0x98466, ending_motion::bob),
        (0x98488, ending_motion::wait),
        (0x984b0, ending_motion::gather),
        (0x98536, ending_motion::launch),
        (0x98564, ending_motion::fly),
    ] {
        for case in 0..128 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            m.ram.set_w(t + 58, [256, 512, 1024][case % 3]);
            m.ram.set_w(t + 60, [5, 65531, 0][case % 3]);
            m.ram.set_w(t + 80, [0, 32, 64, 65504][case % 4]);
            m.ram.set_w(t + 82, [0, 32, 64, 65504][(case / 4) % 4]);
            m.ram.set_w(t + 66, 128);
            m.ram.set_w(t + 68, (-200i16) as u16);
            m.ram
                .set_w(t + 32, 128u16.wrapping_add_signed((case % 21) as i16 - 10));
            m.ram
                .set_w(t + 36, (-200i16 + (case / 21) as i16 - 3) as u16);
            m.ram.set_w(t + 74, [0, 1, 8, 32768, 65535][case % 5]);
            if entry == 0x98564 {
                m.ram
                    .set_w(t + 36, [-359i16, -360, -361, -200][case % 4] as u16);
            }
            m.ram.set_w(t + 120, (case % 11) as u16);
            m.ram
                .set_w(tasks::BLOCKS + 76, if case % 3 == 0 { 11 } else { 10 });
            let diffs = compare_region_port(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "{entry:x} case {case}: {diffs:?}");
        }
    }
}

#[test]
fn effect_animation_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::effect_animation;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x93d98);
    for (entry, run) in [
        (
            0x93d98,
            effect_animation::particle as pacman_arrangement::Handler,
        ),
        (0x95a46, effect_animation::trail),
        (0x95c24, effect_animation::burst),
    ] {
        for case in 0..128 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            m.ram.set_w(
                t + 74,
                if entry == 0x93d98 {
                    (case % 10) as u16
                } else {
                    ((case % 10) * 2) as u16
                },
            );
            m.ram.set_w(t + 58, [0, 1, 32767, 32768, 65535][case % 5]);
            m.ram.set_w(t + 60, [0, 1, 65535][case % 3]);
            m.ram.set_w(t + 62, [0, 1, 65535][(case / 3) % 3]);
            m.ram.set_l(t + 120, 0x95c66 + (case % 6) as u32 * 6);
            m.ram.set_b(t + 78, [0, 1, 2, 128, 255][case % 5]);
            m.ram.set_w(global(1202), (rng.below(256) as u16) & !1);
            m.ram.set_w(0x406e66, rng.below(256) as u16);
            let diffs = compare_region_port(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "{entry:x} case {case}: {diffs:?}");
        }
    }
}

#[test]
fn player_transition_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::player_transition;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x95d1a);
    for (entry, run) in [
        (
            0x95d1a,
            player_transition::begin_y as pacman_arrangement::Handler,
        ),
        (0x95d44, player_transition::animate_y),
        (0x95dd6, player_transition::begin_x),
        (0x95e00, player_transition::animate_x),
    ] {
        for case in 0..96 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            m.ram.set_l(0x406b62, 0xa73d2);
            m.ram.set_b(t + 54, (case % 2) as u8);
            m.ram.set_w(t + 96, [0, 1, 6, 60, 200, 32768][case % 6]);
            m.ram.set_b(t + 64, (case / 2 % 4) as u8);
            m.ram.set_b(t + 78, [0, 1, 2, 128][case % 4]);
            m.ram.set_l(
                t + 120,
                if case % 2 == 0 {
                    0x95ce2
                } else {
                    (0..32)
                        .map(|i| 0x95ce2 + i * 4)
                        .find(|&at| p.b(at) == 0)
                        .unwrap()
                },
            );
            let diffs = compare_region_port(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "{entry:x} case {case}: {diffs:?}");
        }
    }
}

#[test]
fn ending_cleanup_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::ending_cleanup;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x98370);
    for (entry, run) in [
        (0x98370, ending_cleanup::wait as pacman_arrangement::Handler),
        (0x983b2, ending_cleanup::fade),
        (0x983da, ending_cleanup::retire),
        (0x9871c, ending_cleanup::save_first),
        (0x98738, ending_cleanup::save_second),
    ] {
        for case in 0..32 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            if case % 2 == 0 {
                tasks::spawn(&mut m.ram, t, 3).unwrap();
            }
            m.ram.set_w(0x406f30, if case % 3 == 0 { 1 } else { 0 });
            m.ram.set_l(t + 42, 0x408200);
            m.ram.set_w(t + 74, [0, 1, 10, 32768][case % 4]);
            m.ram.set_w(t + 76, if case % 2 == 0 { 11 } else { 10 });
            m.ram.set_b(0x406b02, [0, 1, 4, 5, 255][case % 5]);
            let diffs = compare_region_port(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "{entry:x} case {case}: {diffs:?}");
        }
    }
}

#[test]
fn shared_direction_services_match_original() {
    use ncv2_core::system::angles;
    let Some(roms) = roms() else { return };
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x2c50);
    for case in 0..192 {
        let m = random_machine(&mut rng, 0);
        let mut regs = Registers::default();
        let (y, x) = if case < 64 {
            (
                [0, 1, 32767, 32768, 65535, 256, 65280, 128][case % 8],
                [0, 1, 32767, 32768, 65535, 256, 65280, 128][case / 8],
            )
        } else {
            (rng.bits() as u16, rng.bits() as u16)
        };
        regs.d[1] = u32::from(y);
        regs.d[2] = u32::from(x);
        trace_region_call(&roms, &m, 0x2c50, regs);
        let original = oracle.simulate(&m, 0x2c50, regs);
        let angle = angles::angle(&roms.maincpu, y, x);
        assert_eq!(angle, original.registers.d[0] as u16, "angle {y:x}/{x:x}");
        let angle = if case < 16 {
            (case as u16) * 4096
        } else {
            rng.bits() as u16
        };
        regs.d[0] = u32::from(angle);
        trace_region_call(&roms, &m, 0x2bee, regs);
        let original = oracle.simulate(&m, 0x2bee, regs);
        assert_eq!(
            angles::direction(&roms.maincpu, angle),
            (
                original.registers.d[1] as u16,
                original.registers.d[2] as u16
            ),
            "direction {angle:x}"
        );
    }
}

#[test]
fn ending_spawn_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::ending_motion;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x981b6);
    for (entry, run) in [
        (0x9815c, ending_motion::begin as pacman_arrangement::Handler),
        (0x981b6, ending_motion::create_pair),
    ] {
        for case in 0..112 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            m.ram.set_l(t + 28, entry);
            m.ram.set_l(0x406b62, 0xa73d2);
            m.ram.set_w(0x406f30, 0);
            m.ram.set_w(t + 74, [0, 1, 2, 32768][case % 4]);
            m.ram.set_w(t + 76, (case % 7) as u16);
            m.ram.set_w(t + 120, 36 + (case % 7) as u16 * 16);
            m.ram.set_w(t + 124, 132 + (case % 7) as u16 * 16);
            m.ram
                .set_w(tasks::vars::LIVE, tasks::MAX_LIVE - (case % 4) as u16);
            let diffs = compare_region_port(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "{entry:x} case {case}: {diffs:?}");
        }
    }
}

fn trace_region_call(roms: &ncv2_rom::RomSet, m: &Machine, entry: u32, regs: Registers) {
    if std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_none() {
        return;
    }
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.ram.copy_from_slice(m.ram.image());
    board.trace_pcs = true;
    let result = board.call(entry, regs).unwrap();
    assert!(result.faults.is_empty());
    if let Some(path) = std::env::var_os("NCV2_ROUTINE_COVERAGE") {
        use std::io::Write;
        let lines: String = board.visited.iter().map(|pc| format!("{pc:x}\n")).collect();
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap()
            .write_all(lines.as_bytes())
            .unwrap();
    }
}

#[test]
fn mirror_animation_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::mirror_animation;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x96718);
    for (entry, run) in [
        (
            0x9662a,
            mirror_animation::disappear as pacman_arrangement::Handler,
        ),
        (0x96718, mirror_animation::overlay),
    ] {
        for case in 0..80 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            m.ram.set_w(0x406e66, case as u16);
            m.ram.set_b(tasks::BLOCKS + 54, (case % 2) as u8);
            m.ram.set_w(tasks::BLOCKS + 120, (case % 16) as u16);
            m.ram.set_l(0x406e80, if case % 3 == 0 { 0 } else { t });
            m.ram.set_l(0x406e84, if case % 3 == 1 { 0 } else { t });
            m.ram.set_l(
                t + 120,
                if case % 3 == 0 {
                    (0..32)
                        .map(|i| 0x966bc + i * 5)
                        .find(|&at| p.b(at) == 255)
                        .unwrap()
                } else {
                    0x966bc + (case % 8) as u32 * 5
                },
            );
            m.ram.set_b(t + 78, [0, 1, 2, 128][case % 4]);
            let diffs = compare_region_port(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "{entry:x} case {case}: {diffs:?}");
        }
    }
}

#[test]
fn mirror_collection_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::mirror_animation;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x96036);
    for (entry, run) in [
        (
            0x95fe6,
            mirror_animation::begin as pacman_arrangement::Handler,
        ),
        (0x96036, mirror_animation::update),
    ] {
        for case in 0..448 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let controller = tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let parent = tasks::spawn(&mut m.ram, controller, 3).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            let r = &mut m.ram;
            r.set_l(t + 28, entry);
            r.set_b(t + 54, (case % 2) as u8);
            r.set_l(0x406b62, 0xa73d2);
            r.set_w(parent + 32, 128);
            r.set_w(
                parent + 36,
                if case % 11 == 0 && entry == 0x96036 {
                    65530
                } else {
                    65436
                },
            );
            r.set_w(parent + 92, if case % 13 == 0 { 0 } else { 12 });
            r.set_b(parent + 55, 1);
            r.set_b(parent + 54, (case % 2) as u8);
            r.set_b(parent + 70, 0);
            r.set_w(parent + 46, [49, 79, 80, 172, 174, 200][case % 6]);
            r.set_w(parent + 48, [0, 1, 32768][case % 3]);
            r.set_w(parent + 42, 8);
            r.set_w(t + 120, [0, 1, 179, 180, 419, 420][case % 6]);
            r.set_w(t + 116, 100);
            r.set_b(t + 85, [0, 1, 32, 33][case % 4]);
            r.set_w(0x406ee2, [0, 4, 8][case % 3]);
            r.set_w(0x406e66, case as u16);
            r.set_w(0x406eec, if case % 2 == 0 { 257 } else { 0 });
            r.set_w(global(182), 0);
            r.set_l(0x406e88, 0);
            r.set_w(0x406f94, u16::from(case % 7 == 0));
            r.set_w(0x406ec2, 0);
            r.set_w(0x406f90, 0);
            r.set_w(0x406f92, 120);
            r.set_l(controller + 50, 0);
            r.set_l(controller + 58, 0);
            r.set_l(controller + 64, 0x09999999);
            r.set_w(controller + 84, 0);
            r.set_l(0x406eb0, 0x408300);
            for i in 0..256 {
                r.set_b(0x408300 + i, (i % 32) as u8);
            }
            let tile = (100 & 2016) | (!100 & 31);
            r.set_b(0x4074d2 + tile, if case % 8 == 0 { 0 } else { 1 });
            r.set_w(0x407a4c, ((case % 7) as u16) << 5);
            r.set_l(0x407a4e, 0x10003000);
            r.set_b(0x407a4f, (case % 32) as u8);
            if case % 17 == 0 {
                r.set_w(tasks::vars::LIVE, tasks::MAX_LIVE);
            }
            if case >= 192 {
                let r = &mut m.ram;
                r.set_w(0x406ee2, 0);
                r.set_w(parent + 92, 12);
                r.set_w(parent + 36, 65436);
                r.set_w(t + 120, 600);
                r.set_b(t + 85, [0, 1, 32, 33][case / 7 % 4]);
                r.set_b(parent + 85, r.b(t + 85));
                r.set_w(0x406f90, (case % 2) as u16);
                r.set_w(0x406eec, if case / 28 % 2 == 0 { 257 } else { 0 });
                r.set_b(global(195), [0, 1, 4, 5][case / 11 % 4]);
                r.set_b(0x4074d2 + tile, 1);
                let lookup = u32::from(r.b(0x407a4f));
                r.set_b(0x408300 + lookup, [22, 23, 27, 28, 31][case / 7 % 5]);
                r.set_l(0x406e88, 0x408500);
                for i in 0..4u32 {
                    let ghost = 0x408500 + i * 128;
                    r.set_b(ghost + 54, [0, 1, 2, 3][i as usize]);
                    r.set_b(ghost + 55, if case % 2 == 0 { 255 } else { 0 });
                    r.set_w(ghost + 20, if case % 3 == 0 { 32 } else { 0 });
                    r.set_l(ghost + 116, if i == 3 { 0 } else { ghost + 128 });
                }
            }
            let diffs = compare_region_port(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "{entry:x} case {case}: {diffs:?}");
        }
    }
}

#[test]
fn round_score_display_paths_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x906aa);
    for case in 0..64 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
        if case % 2 == 0 {
            tasks::spawn(&mut m.ram, t, 3).unwrap();
        }
        m.ram.set_b(t + 46, (case % 2) as u8);
        m.ram.set_l(t + 50, [0, 1, 0x10000, 0x12345678][case % 4]);
        m.ram.set_w(0x406ee2, [0, 4, 20][case % 3]);
        m.ram.set_w(global(182), u16::from(case % 5 == 0));
        m.ram.set_w(0x406e66, (case / 2) as u16);
        let diffs = compare_region_port(&roms, &m, 0x906aa, t, |m| {
            pacman_arrangement::player_score::round_display(m, &p, t)
        });
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
    }
}

#[test]
fn round_finish_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::round_finish;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x9341e);
    for (entry, run) in [
        (
            0x9341e,
            round_finish::advance as pacman_arrangement::Handler,
        ),
        (0x9356c, round_finish::wait),
        (0x909e6, round_finish::stationary),
    ] {
        for case in 0..128 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            m.ram.set_l(t + 28, entry);
            m.ram.set_b(parent + 46, (case % 2) as u8);
            m.ram.set_w(parent + 78, (case % 8) as u16);
            m.ram.set_w(0x406ee2, [0, 4, 16, 65535][case % 4]);
            m.ram.set_l(0x406ea4, if case % 3 == 0 { 1 } else { 0 });
            m.ram.set_w(global(182), u16::from(case % 5 == 0));
            m.ram.set_l(0x406b62, 0xa73d2);
            m.ram.set_w(t + 96, [0, 1, 8, 100][case % 4]);
            m.ram.set_b(t + 54, (case % 2) as u8);
            m.ram.set_l(t + 36, (-100i32 << 16) as u32);
            m.ram.set_l(
                t + 120,
                [0, (-300i32 << 16) as u32, (-2i32 << 16) as u32][case % 3],
            );
            m.ram.set_w(t + 58, [64, 65535, 65500][case % 3]);
            m.ram.set_w(t + 74, (case % 10) as u16);
            m.ram.set_w(t + 76, [0, 1, 8][case % 3]);
            m.ram.set_b(t + 78, [0, 1, 2, 128][case % 4]);
            m.ram.set_b(t + 79, [0, 1, 2, 128][(case / 4) % 4]);
            m.ram.set_w(t + 46, [49, 63, 80, 96][case % 4]);
            m.ram.set_b(t + 65, (case % 4) as u8);
            m.ram.set_b(t + 71, [0, 4, 5, 128, 129, 132][case % 6]);
            if case % 7 == 0 {
                m.ram.set_w(tasks::vars::LIVE, tasks::MAX_LIVE);
            }
            let diffs = compare_region_port(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "{entry:x} case {case}: {diffs:?}");
        }
    }
}

#[test]
fn restart_banner_paths_match_original() {
    use ncv2_core::system::{stats, tasks};
    use pacman_arrangement::player_restart;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x943d2);
    for (entry, run) in [
        (
            0x943d2,
            player_restart::begin as pacman_arrangement::Handler,
        ),
        (0x9450c, player_restart::restart),
    ] {
        for case in 0..80 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            stats::reset_queue(&mut m.ram);
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            for _ in 0..case % 3 {
                tasks::spawn(&mut m.ram, t, 3).unwrap();
            }
            m.ram.set_l(t + 28, entry);
            m.ram.set_b(t + 46, (case % 2) as u8);
            m.ram.set_w(t + 76, (case % 3) as u16);
            m.ram.set_l(0x406ede, 0x408300);
            m.ram.set_l(0x406ea4, 0x408100);
            m.ram.set_l(0x406b62, 0xa73d2);
            m.ram.set_w(global(182), u16::from(case % 5 == 0));
            m.ram.set_w(0x406ee8, (case % 8) as u16);
            m.ram.set_b(0x406eec, (case % 3) as u8);
            m.ram.set_b(0x406eed, (case / 3 % 3) as u8);
            if case % 11 == 0 {
                m.ram.set_w(tasks::vars::LIVE, tasks::MAX_LIVE);
            }
            let diffs = compare_region_port(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "{entry:x} case {case}: {diffs:?}");
        }
    }
}

#[test]
fn ending_controller_paths_match_original() {
    use ncv2_core::system::tasks;
    use pacman_arrangement::ending_controller;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x97bd0);
    for (entry, run) in [
        (
            0x97bae,
            ending_controller::wait as pacman_arrangement::Handler,
        ),
        (0x97bd0, ending_controller::fade),
        (0x97ce0, ending_controller::credits),
    ] {
        for case in 0..128 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let root = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let first = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            let second = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            if case % 2 == 0 {
                tasks::spawn(&mut m.ram, t, 3).unwrap();
            }
            m.ram.set_l(t + 28, entry);
            m.ram.set_l(t + 42, if case % 5 == 0 { 0 } else { first });
            m.ram
                .set_w(t + 40, [0, 1, 2, 72, 128, 140, 199, 200, 32768][case % 9]);
            m.ram.set_l(0x406e6c, root);
            m.ram.set_l(0x406e70, first);
            m.ram.set_l(0x406e74, second);
            m.ram.set_l(0x406b62, 0xa73d2);
            m.ram.set_w(0x406ee4, [1, 22, 23, 24][case % 4]);
            m.ram.set_w(0x406eec, if case % 3 == 0 { 257 } else { 1 });
            m.ram.set_w(0x406f32, (case % 2) as u16);
            m.ram.set_w(0x406e7a, (case % 2) as u16);
            m.ram.set_w(0x406e7e, ((case / 2) % 2) as u16);
            m.ram
                .set_b(global(37), if case % 4 == 0 { 0x10 } else { 0 });
            m.ram
                .set_b(global(39), if case % 7 == 0 { 0x80 } else { 0 });
            m.ram.set_w(0x408078, if case % 2 == 0 { 22883 } else { 0 });
            if case >= 112 && entry == 0x97bd0 {
                m.ram.set_w(t + 40, 1);
                m.ram.set_w(0x406ee4, 23);
                m.ram.set_w(0x406eec, 1);
                m.ram.set_w(
                    tasks::vars::LIVE,
                    tasks::MAX_LIVE - u16::from(case % 2 == 0),
                );
            }
            let diffs = compare_region_port(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(diffs.is_empty(), "{entry:x} case {case}: {diffs:?}");
        }
    }
}

#[test]
fn scene_flight_paths_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x90012);
    for case in 0..64 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_w(t + 32, [183, 184, 185, 186, 32768][case % 5]);
        m.ram.set_w(t + 44, (case % 3) as u16);
        m.ram.set_b(t + 64, (case % 4) as u8);
        m.ram.set_b(t + 79, case as u8);
        m.ram.set_b(t + 90, [0, 1, 2, 128][case % 4]);
        m.ram.set_b(t + 91, (case % 4) as u8);
        let diffs = compare_region_port(&roms, &m, 0x90012, t, |m| {
            pacman_arrangement::effect_animation::scene_fly(m, &p, t)
        });
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
    }
}

#[test]
fn alternate_instruction_effects_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x3f49c);
    for entry in [
        0x3f49c, 0x3f51c, 0x3f59c, 0x3f5fa, 0x3f63e, 0x3f8c6, 0x3f94c,
    ] {
        for case in 0..96 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            tasks::spawn(&mut m.ram, parent, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            for field in [32, 36, 40, 42] {
                m.ram.set_w(parent + field, rng.bits() as u16);
            }
            m.ram.set_w(parent + 72, (case % 2) as u16);
            m.ram.set_w(parent + 80, (case / 2 % 2) as u16);
            m.ram.set_w(parent + 82, (case / 2 % 2) as u16);
            let states = if entry == 0x3f94c {
                4
            } else if entry == 0x3f8c6 {
                3
            } else {
                2
            };
            m.ram.set_w(t + 54, (case % states) as u16);
            m.ram.set_w(t + 58, (case % 3) as u16);
            m.ram.set_w(
                t + 60,
                if entry == 0x3f5fa {
                    (case % 2) as u16
                } else if entry == 0x3f94c {
                    ((case / 4) % 4 * 8) as u16
                } else {
                    rng.bits() as u16
                },
            );
            m.ram.set_w(t + 68, (case % 2) as u16);
            if entry == 0x3f8c6 && case % 6 == 5 {
                tasks::spawn(&mut m.ram, t, 3).unwrap();
            }
            instructions_compare(&roms, &p, &mut m, t, entry, &mask);
        }
    }
}

#[test]
fn alternate_instruction_actors_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x3e960);
    for (entry, states) in [
        (0x3e960, 6),
        (0x3eaa8, 10),
        (0x3edc2, 7),
        (0x3f040, 8),
        (0x3f0ae, 8),
        (0x3f11c, 8),
        (0x3f18a, 8),
    ] {
        for case in 0..256 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            tasks::spawn(&mut m.ram, parent, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            let state = case % states;
            m.ram.set_w(t + 54, state as u16);
            m.ram.set_w(t + 62, 1);
            m.ram.set_w(t + 66, ((case / 8) % 4) as u16);
            for field in [32, 36] {
                m.ram.set_l(
                    t + field,
                    ((rng.below(560) as u32).wrapping_sub(100) << 16) | (rng.bits() as u16) as u32,
                );
            }
            for field in [40, 42] {
                m.ram.set_w(t + field, rng.below(12) as u16);
            }
            m.ram.set_w(t + 64, [(304), (512), (1248)][case % 3]);
            m.ram.set_w(t + 58, (case % 3) as u16);
            m.ram
                .set_w(t + 46, [96, 99, 100, 107, 160, 163, 164][case % 7]);
            let clock = if entry == 0x3eaa8 {
                match state {
                    5 => (case / 10) % 2,
                    7 => (case / 10) % 18,
                    _ => case % 16,
                }
            } else if entry == 0x3edc2 && state == 6 {
                16384
            } else {
                case % 16
            };
            m.ram.set_w(t + 60, clock as u16);
            for field in [74, 78, 80, 82, 84] {
                m.ram.set_w(parent + field, ((case / 8) % 2) as u16);
            }
            m.ram.set_w(parent + 76, rng.below(400) as u16);
            instructions_compare(&roms, &p, &mut m, t, entry, &mask);
        }
    }
}

#[test]
fn name_entry_leaf_handlers_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x4055c);
    for entry in [0x40cfc, 0x41178, 0x41302, 0x40da0] {
        for case in 0..128 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            tasks::spawn(&mut m.ram, parent, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 2).unwrap();
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            m.ram
                .set_w(t + 54, (case % if entry == 0x40da0 { 3 } else { 2 }) as u16);
            m.ram.set_w(t + 58, (case % 4) as u16);
            m.ram.set_w(
                t + 60,
                if entry == 0x40da0 {
                    ((case / 3) % 3) as u16
                } else {
                    (case % 16) as u16
                },
            );
            for (field, value) in [
                (62, 17),
                (64, 23),
                (66, 11),
                (68, 16),
                (70, (case / 3 % 2) as u16),
                (72, 2),
                (74, (case / 3 % 40) as u16),
                (76, [0, 1, 1800][case / 3 % 3]),
            ] {
                m.ram.set_w(t + field, value);
            }
            if entry == 0x40cfc {
                m.ram.set_w(t + 62, [0, 128, 256, 16384][case / 2 % 4]);
            }
            for i in 0..3 {
                m.ram.set_b(t + 78 + i, rng.below(40) as u8);
            }
            m.ram
                .set_w(parent + 78, if case % 7 == 0 { 65535 } else { 300 });
            m.ram.set_l(0x407008, 0x406a00);
            m.ram.set_l(0x40700c, 0x406a10);
            m.ram.set_b(global(36), (case % 4) as u8);
            m.ram.set_b(global(38), ((case / 4) % 4) as u8);
            m.ram.set_b(global(37), if case % 5 == 0 { 16 } else { 0 });
            m.ram.set_b(global(39), if case % 7 == 0 { 16 } else { 0 });
            instructions_compare(&roms, &p, &mut m, t, entry, &mask);
        }
    }
}

#[test]
fn name_entry_controller_matches_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x4055c);
    for state in 0..7 {
        for case in 0..12 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            tasks::spawn(&mut m.ram, parent, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 2).unwrap();
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            for (f, v) in [
                (54, state),
                (58, (case % 2) as u16),
                (62, 0),
                (64, 1),
                (66, 2),
                (68, 0),
                (70, 1),
                (72, (case % 2) as u16),
                (74, 393),
                (76, (case % 2) as u16),
                (78, 300),
            ] {
                m.ram.set_w(t + f, v);
            }
            let ranks = [(1, 0), (0, 2), (3, 0), (1, 2), (3, 1), (2, 3)][case % 6];
            m.ram.set_w(0x407004, ranks.0);
            m.ram.set_w(0x407006, ranks.1);
            for at in [310, 318, 321, 552, 560, 563, 566, 574, 577] {
                for i in 0..8 {
                    m.ram.set_b(global(at + i), b'A' + rng.below(26) as u8);
                }
            }
            m.ram.set_w(global(178), 256);
            m.ram.set_w(global(180), 0);
            instructions_compare(&roms, &p, &mut m, t, 0x4055c, &mask);
        }
    }
}

#[test]
fn low_region_exhausted_task_pool_matches_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x40cfc);
    for (entry, state) in [
        (0x3f49c, 0),
        (0x3f51c, 0),
        (0x3f8c6, 0),
        (0x3f040, 0),
        (0x3f0ae, 0),
        (0x3f11c, 0),
        (0x3f18a, 0),
        (0x3edc2, 0),
        (0x3eaa8, 0),
        (0x3e960, 1),
        (0x3e960, 3),
        (0x40da0, 0),
        (0x4055c, 1),
        (0x4055c, 2),
        (0x4055c, 3),
        (0x4055c, 5),
    ] {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        tasks::spawn(&mut m.ram, parent, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, parent, 2).unwrap();
        while tasks::spawn(&mut m.ram, parent, 2).is_some() {}
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        m.ram.set_w(t + 54, state);
        m.ram.set_w(t + 62, 1);
        m.ram.set_w(t + 74, 393);
        m.ram.set_w(0x407004, 1);
        m.ram.set_w(0x407006, 2);
        instructions_compare(&roms, &p, &mut m, t, entry, &mask);
    }
}

#[test]
fn low_region_animation_boundaries_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x3ed74);
    for (entry, state, clock) in [
        (0x3eaa8, 9, 0),
        (0x3edc2, 2, 0),
        (0x3f040, 7, 0),
        (0x3f94c, 2, 30),
        (0x3f94c, 3, 48),
        (0x41302, 1, 0),
        (0x40da0, 1, 0),
        (0x40da0, 1, 1),
        (0x3e960, 4, 0),
        (0x4055c, 4, 0),
        (0x4055c, 5, 0),
    ] {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        tasks::spawn(&mut m.ram, parent, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, parent, 2).unwrap();
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        for (f, v) in [
            (54, state),
            (58, 0),
            (60, clock),
            (32, 65400),
            (36, 140),
            (46, 163),
            (62, 1),
            (64, 512),
            (66, 11),
            (68, 16),
            (70, 0),
            (72, 0),
            (74, if clock == 0 { 39 } else { 0 }),
            (76, 100),
        ] {
            m.ram.set_w(t + f, v);
        }
        m.ram.set_b(global(36), if clock == 0 { 1 } else { 2 });
        m.ram.set_b(global(37), 0);
        m.ram.set_w(0x4004fc, 0);
        m.ram.set_w(0x4004fe, 0);
        instructions_compare(&roms, &p, &mut m, t, entry, &mask);
    }
}

#[test]
fn shared_affine_transform_matches_original() {
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x2d42);
    for case in 0..128 {
        let mut m = random_machine(&mut rng, 0);
        for (field, value) in [
            (174, rng.bits() as u16),
            (176, rng.bits() as u16),
            (178, [0, 1, 128, 256, 32767, 65535][case % 6]),
            (180, rng.bits() as u16),
        ] {
            m.ram.set_w(global(field), value);
        }
        let diffs = compare_routine(&roms, &m, 0x2d42, 0x400d80, |m| {
            ncv2_core::system::angles::transform(m, &roms.maincpu)
        });
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
    }
}

#[test]
fn alternate_actor_boundaries_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0x3ed74);
    for (entry, state, clock) in [
        (0x3eaa8, 9, 0),
        (0x3edc2, 2, 0),
        (0x3f040, 7, 0),
        (0x3e960, 4, 0),
    ] {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        tasks::spawn(&mut m.ram, parent, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, parent, 2).unwrap();
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        for (f, v) in [
            (54, state),
            (58, 0),
            (60, clock),
            (32, if entry == 0x3edc2 { 180 } else { 65400 }),
            (36, 140),
            (46, 163),
            (62, 1),
            (64, 512),
            (66, 11),
            (68, 16),
            (70, 0),
            (72, 0),
            (74, if clock == 0 { 39 } else { 0 }),
            (76, 100),
        ] {
            m.ram.set_w(t + f, v);
        }
        m.ram.set_b(global(36), if clock == 0 { 1 } else { 2 });
        m.ram.set_b(global(37), 0);
        m.ram.set_w(0x4004fc, 0);
        m.ram.set_w(0x4004fe, 0);
        instructions_compare(&roms, &p, &mut m, t, entry, &mask);
    }
}

#[test]
fn ghost_fading_particle_matches_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x8cac8);
    for delay in [0, 1, 2, 127, 128, 129, 255] {
        for life in [0, 1, 2, 50, 51, 32768, 32769, 65535] {
            for drift in [0, 1, 2, 32768, 32769] {
                let mut m = random_machine(&mut rng, 0);
                tasks::init(&mut m.ram);
                tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
                let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
                m.ram.set_w(t + 124, rng.bits() as u16);
                m.ram.set_w(t + 120, rng.bits() as u16);
                m.ram.set_l(t + 36, rng.bits() as u32);
                m.ram.set_b(t + 78, delay);
                m.ram.set_w(t + 74, life);
                m.ram.set_w(t + 76, drift);
                let mut regs = Registers::default();
                regs.a[5] = t;
                regs.a[6] = 0x400800;
                record_region8_coverage(&roms, &m, 0x8cac8, regs);
                let result = oracle.simulate(&m, 0x8cac8, regs);
                let mut reference = m.clone();
                apply_vdp_result(&mut reference, result);
                pacman_arrangement::ghost_state::fading_particle(&mut m, &p, t);
                let diffs = machine_differences(&m, &reference, 16);
                assert!(
                    diffs.is_empty(),
                    "delay {delay} life {life} drift {drift}: {diffs:#?}"
                );
            }
        }
    }
}

#[test]
fn ghost_revival_records_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x89536);
    for kind in [0, 4, 8, 12, 16, 32, 36, 40, 44] {
        let stream = if kind <= 16 {
            0x89652
        } else {
            p.l(0x8959e + u32::from(kind - 32))
        };
        let mut index = 0;
        loop {
            for mode in 0..5 {
                let mut m = random_machine(&mut rng, 0);
                tasks::init(&mut m.ram);
                tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
                let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
                m.ram.set_w(t + 20, kind);
                m.ram.set_w(t + 120, index);
                m.ram
                    .set_w(t + 44, ((mode + usize::from(kind / 4)) % 3) as u16);
                m.ram.set_b(t + 78, if mode == 4 { 2 } else { 1 });
                m.ram.set_w(0x406ee2, [0, 8, 12, 0, 0][mode]);
                m.ram.set_w(0x406f94, u16::from(mode == 3));
                let mut regs = Registers::default();
                regs.a[5] = t;
                regs.a[6] = 0x400800;
                record_region8_coverage(&roms, &m, 0x89536, regs);
                let result = oracle.simulate(&m, 0x89536, regs);
                let mut reference = m.clone();
                apply_vdp_result(&mut reference, result);
                pacman_arrangement::ghost_state::revival_animation(&mut m, &p, t);
                let diffs = machine_differences(&m, &reference, 16);
                assert!(
                    diffs.is_empty(),
                    "kind {kind} index {index} mode {mode}: {diffs:#?}"
                );
            }
            if p.b(stream + u32::from(index)) == 127 {
                break;
            }
            index += 5;
            assert!(index < 1024, "unterminated revival stream");
        }
    }
}

#[test]
fn ghost_revival_slide_matches_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x893f6);
    for case in 0..72 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram
            .set_w(t + 20, [0, 4, 8, 12, 16, 32, 36, 40, 44][case % 9]);
        m.ram.set_w(t + 120, [0, 1, 2][case % 3]);
        m.ram.set_w(t + 122, if case % 2 == 0 { 1 } else { 65535 });
        m.ram.set_w(0x406f94, (case / 9 % 2) as u16);
        m.ram.set_w(0x406ee2, [0, 8, 12][case / 18 % 3]);
        m.ram.set_l(0x406b62, 0xa73d2);
        m.ram.set_w(t + 44, (case / 3 % 3) as u16);
        m.ram.set_b(t + 54, 0);
        m.ram.set_b(t + 64, (case % 4) as u8);
        m.ram.set_b(t + 65, m.ram.b(t + 64));
        m.ram.set_w(t + 56, 0);
        m.ram.set_b(t + 101, 0);
        m.ram.set_b(t + 90, 1);
        m.ram.set_b(t + 91, 0);
        m.ram.set_w(0x406fde, 0);
        m.ram.set_l(0x406e88, 0);
        m.ram.set_l(0x406ff4, 0);
        for at in 0x4074d2..0x4079b0 {
            m.ram.set_b(at, 0);
        }
        m.ram.set_w(0x407a48, 0);
        for slot in [0x406e78, 0x406e7c, 0x406e80, 0x406e84] {
            m.ram.set_l(slot, 0);
        }
        let mut regs = Registers::default();
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        record_region8_coverage(&roms, &m, 0x893f6, regs);
        let result = oracle.simulate(&m, 0x893f6, regs);
        let mut reference = m.clone();
        apply_vdp_result(&mut reference, result);
        pacman_arrangement::ghost_state::revival_slide(&mut m, &p, t);
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "slide case {case}: {diffs:#?}");
    }
}

fn record_region8_coverage(roms: &ncv2_rom::RomSet, m: &Machine, entry: u32, regs: Registers) {
    if std::env::var_os("NCV2_MOVEMENT_COVERAGE").is_none() {
        return;
    }
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.ram.copy_from_slice(m.ram.image());
    board.vdp = m.vdp.clone();
    board.eeprom.copy_from_slice(&m.eeprom[..]);
    board.acks = ncv2_testkit::SUB_ACKS.to_vec();
    board.trace_pcs = true;
    let result = board.call(entry, regs).unwrap();
    if !result.faults.is_empty() {
        eprintln!(
            "last PCs: {:x?}",
            &board.visited[board.visited.len().saturating_sub(20)..]
        );
    }
    assert!(
        result.faults.is_empty(),
        "entry {entry:x} kind {} timer {} phase {}: {:?}",
        m.ram.w(regs.a[5] + 20),
        m.ram.w(regs.a[5] + 120),
        m.ram.w(0x406ee2),
        result.faults
    );
    record_movement_coverage(&mut board);
}

#[test]
fn ending_trajectory_stages_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x8fac4);
    for handler in pacman_arrangement::ending_trajectories::HANDLERS
        .iter()
        .filter(|h| h.address >= 0x8fac4)
    {
        for case in 0..160 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            // Probe both sides of every vertical and horizontal gate, with
            // fractions that carry across the integer boundary.
            let y = [
                38, 40, 46, 48, 54, 56, 62, 64, 70, 72, 86, 88, 102, 104, 118, 120, 125, 128, 160,
                176, 184, 192, 200, 208,
            ][case % 24];
            m.ram.set_l(t + 32, (y << 16) | (rng.bits() as u32 & 65535));
            m.ram.set_l(
                t + 124,
                (([-26i32, -24, -14, -12, -1, 14, 16, 18][case % 8] as u32) << 16)
                    | (rng.bits() as u32 & 65535),
            );
            m.ram.set_l(t + 120, if case % 2 == 0 { 98304 } else { 0 });
            m.ram.set_w(t + 44, (case % 3) as u16);
            m.ram.set_w(t + 64, [0, 257, 514, 771][case / 8 % 4]);
            m.ram.set_b(t + 79, rng.byte());
            m.ram.set_b(t + 90, [0, 1, 2, 128][case / 4 % 4]);
            m.ram.set_b(t + 91, rng.byte());
            m.ram
                .set_w(global(1202), if case / 8 % 2 == 0 { 0 } else { 12 });
            let mut regs = Registers::default();
            regs.a[5] = t;
            regs.a[6] = 0x400800;
            record_region8_coverage(&roms, &m, handler.address, regs);
            let result = oracle.simulate(&m, handler.address, regs);
            let mut reference = m.clone();
            apply_vdp_result(&mut reference, result);
            (handler.run)(&mut m, &p, t);
            let diffs = machine_differences(&m, &reference, 16);
            assert!(
                diffs.is_empty(),
                "entry {:x} case {case}: {diffs:#?}",
                handler.address
            );
        }
    }
}

#[test]
fn ending_effect_and_exit_stages_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x8f864);
    for handler in pacman_arrangement::ending_trajectories::HANDLERS
        .iter()
        .filter(|h| h.address < 0x8fac4)
    {
        for case in 0..72 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let owner = tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let parent = tasks::spawn(&mut m.ram, owner, 1).unwrap();
            tasks::spawn(&mut m.ram, parent, 1).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            if case % 2 != 0 {
                tasks::spawn(&mut m.ram, owner, 1).unwrap();
                tasks::spawn(&mut m.ram, owner, 1).unwrap();
            }
            m.ram.set_w(parent + 32, rng.bits() as u16);
            m.ram.set_w(parent + 36, rng.bits() as u16);
            m.ram.set_w(t + 20, 0);
            m.ram.set_l(
                t + 36,
                (([-48i32, -47, -46][case % 3] as u32) << 16) | 32768,
            );
            m.ram
                .set_w(t + 42, [-57i16, -56, -40, -33][case % 4] as u16);
            m.ram.set_w(t + 44, 1);
            m.ram.set_w(t + 46, 133);
            m.ram
                .set_w(t + 58, if case % 2 == 0 { 160 } else { (-160i16) as u16 });
            m.ram.set_w(t + 64, 0);
            m.ram.set_w(t + 68, [-40i16, -56][case % 2] as u16);
            m.ram.set_w(t + 74, [0, 1, 2][case % 3]);
            m.ram.set_w(t + 76, [0, 1, 2][case / 3 % 3]);
            m.ram.set_b(t + 78, (case % 2) as u8);
            m.ram.set_b(t + 90, 0);
            m.ram.set_b(t + 91, 4);
            m.ram.set_w(t + 124, (-33i16) as u16);
            m.ram.set_l(
                t + 120,
                (([-57i32, -56, -40, -33][case % 4] as u32) << 16) | 32768,
            );
            m.ram.set_w(0x406ee2, 20);
            m.ram.set_w(0x406f94, 0);
            m.ram.set_w(0x406fde, 0);
            m.ram.set_l(0x406b62, 0xa73d2);
            let mut regs = Registers::default();
            regs.a[5] = t;
            regs.a[6] = 0x400800;
            record_region8_coverage(&roms, &m, handler.address, regs);
            let result = oracle.simulate(&m, handler.address, regs);
            let mut reference = m.clone();
            apply_vdp_result(&mut reference, result);
            (handler.run)(&mut m, &p, t);
            let diffs = machine_differences(&m, &reference, 16);
            assert!(
                diffs.is_empty(),
                "entry {:x} case {case}: {diffs:#?}",
                handler.address
            );
        }
    }
}

#[test]
fn ghost_mirror_and_cycling_particles_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x8e314);
    for case in 0..96 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
        let source = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_l(t + 124, source);
        m.ram.set_w(source + 32, (case + 80) as u16);
        m.ram.set_l(source + 36, (-120i32 as u32) << 16);
        m.ram.set_w(source + 44, (case % 3) as u16);
        m.ram.set_w(source + 46, 96 + (case % 16) as u16);
        m.ram.set_b(source + 54, [0, 1, 2, 3][case % 4]);
        m.ram
            .set_b(source + 56, if case % 2 == 0 { 255 } else { 0 });
        m.ram
            .set_w(t + 36, [-313i16, -312, -311, -120][case % 4] as u16);
        m.ram.set_w(0x406f94, [0, 1, 65535][case / 4 % 3]);
        m.ram.set_w(0x406ee2, [0, 4, 8, 12][case / 12 % 4]);
        m.ram.set_w(0x407a48, 0);
        m.ram.set_l(0x406b62, 0xa73d2);
        m.ram.set_w(t + 74, [0, 1, 2, 3, 32768, 65535][case % 6]);
        m.ram.set_w(t + 76, (case % 8) as u16);
        m.ram.set_w(0x406fc2, (case / 6 % 2) as u16);
        for at in 0x4074d2..0x4079b0 {
            m.ram.set_b(at, 0);
        }
        for (entry, native) in [
            (
                0x8e314,
                pacman_arrangement::ghost_state::mirror_sprite as fn(&mut Machine, &Program, u32),
            ),
            (0x8defc, pacman_arrangement::ghost_state::cycling_particle),
        ] {
            let mut regs = Registers::default();
            regs.a[5] = t;
            regs.a[6] = 0x400800;
            record_region8_coverage(&roms, &m, entry, regs);
            let result = oracle.simulate(&m, entry, regs);
            let mut reference = m.clone();
            apply_vdp_result(&mut reference, result);
            let mut ours = m.clone();
            native(&mut ours, &p, t);
            let diffs = machine_differences(&ours, &reference, 16);
            assert!(diffs.is_empty(), "entry {entry:x} case {case}: {diffs:#?}");
        }
    }
    let mut stream = 0x8e438;
    loop {
        for (phase, delay) in [(0, 0), (0, 1), (0, 2), (8, 0), (12, 0)] {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            m.ram.set_l(t + 120, stream);
            m.ram.set_b(t + 78, delay);
            m.ram.set_w(0x406ee2, phase);
            let mut regs = Registers::default();
            regs.a[5] = t;
            regs.a[6] = 0x400800;
            record_region8_coverage(&roms, &m, 0x8e3e8, regs);
            let result = oracle.simulate(&m, 0x8e3e8, regs);
            let mut reference = m.clone();
            apply_vdp_result(&mut reference, result);
            pacman_arrangement::ghost_state::mirror_dissolve(&mut m, &p, t);
            let diffs = machine_differences(&m, &reference, 16);
            assert!(
                diffs.is_empty(),
                "stream {stream:x} phase {phase} delay {delay}: {diffs:#?}"
            );
        }
        if p.b(stream) == 0 {
            break;
        }
        stream += 5;
        assert!(stream < 0x8e4ce);
    }
}

#[test]
fn ghost_disappearance_and_trails_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x8d6ee);
    for case in 0..144 {
        let mut base = random_machine(&mut rng, 0);
        tasks::init(&mut base.ram);
        let owner = tasks::spawn(&mut base.ram, tasks::BLOCKS, 1).unwrap();
        tasks::spawn(&mut base.ram, owner, 1).unwrap();
        let t = tasks::spawn(&mut base.ram, owner, 3).unwrap();
        base.ram.set_w(tasks::BLOCKS + 32, 120);
        base.ram
            .set_l(owner + 28, if case % 2 == 0 { 0x8ca06 } else { 0 });
        base.ram
            .set_w(owner + 56, if case / 2 % 2 == 0 { 20 } else { 0 });
        base.ram.set_l(t + 32, (120 << 16) | 32768);
        base.ram.set_l(
            t + 36,
            (([-326i32, -312, -120, -16, -8][case % 5] as u32) << 16) | 32768,
        );
        base.ram.set_w(t + 42, [0, 7, 8, 16][case % 4]);
        base.ram.set_b(t + 49, [0, 239, 240, 254, 255][case % 5]);
        base.ram.set_w(t + 58, 80);
        base.ram.set_w(t + 60, [0, 1, 65535][case % 3]);
        base.ram.set_b(t + 64, (case % 4) as u8);
        base.ram.set_w(t + 74, [0, 1, 2, 14, 15, 16][case % 6]);
        base.ram.set_w(t + 76, (case % 5) as u16);
        base.ram.set_b(t + 78, [0, 1, 2, 128][case % 4]);
        base.ram.set_b(t + 79, rng.byte());
        base.ram.set_w(t + 120, [0, 87, 120, 200][case / 4 % 4]);
        base.ram.set_w(t + 124, [0, 208, 216, 65535][case / 2 % 4]);
        base.ram.set_w(0x406ee2, [0, 8, 12][case / 16 % 3]);
        base.ram
            .set_w(global(1202), [0, 3, 32768, 65535][case / 3 % 4]);
        base.ram.set_l(0x406e88, t);
        base.ram.set_l(0x406e8c, t);
        base.ram.set_l(t + 116, 0);
        for at in 0x407012..0x407a12 {
            base.ram.set_b(at, (case % 2) as u8);
        }
        for (entry, native) in [
            (
                0x8c7be,
                pacman_arrangement::ghost_state::disappearance as fn(&mut Machine, &Program, u32),
            ),
            (0x8c9c6, pacman_arrangement::ghost_state::rotating_child),
            (0x8d6ee, pacman_arrangement::ghost_state::trail_emit),
            (0x8d796, pacman_arrangement::ghost_state::trail_wait),
            (0x8d7a4, pacman_arrangement::ghost_state::trail_move),
        ] {
            let mut m = base.clone();
            if entry == 0x8d796 && case % 2 != 0 {
                tasks::spawn(&mut m.ram, t, 1).unwrap();
            }
            if entry == 0x8d6ee && case == 143 {
                m.ram.set_w(owner + 56, 20);
                m.ram.set_w(t + 74, 1);
                while tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).is_some() {}
            }
            let mut regs = Registers::default();
            regs.a[5] = t;
            regs.a[6] = 0x400800;
            record_region8_coverage(&roms, &m, entry, regs);
            let result = oracle.simulate(&m, entry, regs);
            let mut reference = m.clone();
            apply_vdp_result(&mut reference, result);
            native(&mut m, &p, t);
            let diffs = machine_differences(&m, &reference, 16);
            assert!(diffs.is_empty(), "entry {entry:x} case {case}: {diffs:#?}");
        }
    }
}

#[test]
fn ghost_copied_player_effects_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x8de74);
    let passable = (1..32).find(|kind| p.b(0x89b9e + kind) != 0).unwrap() as u8 * 8;
    let mut streams = Vec::new();
    for first in [0x8df3c, 0x8dfad] {
        let mut at = first;
        loop {
            streams.push(at);
            if p.b(at) == 0 {
                break;
            }
            at += 3;
            assert!(at < first + 512);
        }
    }
    for (case, stream) in streams.into_iter().enumerate() {
        for phase in [0, 8, 12] {
            let mut base = random_machine(&mut rng, 0);
            tasks::init(&mut base.ram);
            let owner = tasks::spawn(&mut base.ram, tasks::BLOCKS, 1).unwrap();
            let player = tasks::spawn(&mut base.ram, owner, 3).unwrap();
            let t = tasks::spawn(&mut base.ram, owner, 3).unwrap();
            base.ram.set_w(t + 20, 0);
            base.ram.set_l(t + 120, player);
            base.ram.set_l(t + 124, stream);
            base.ram.set_w(
                t + 32,
                [80, 120, 170][(case
                    + match phase {
                        0 => 0,
                        8 => 1,
                        _ => 2,
                    })
                    % 3],
            );
            base.ram
                .set_w(t + 36, [-370i16, -364, -120][case % 3] as u16);
            base.ram.set_w(t + 46, [244, 245, 246][case % 3]);
            base.ram.set_b(t + 78, [0, 1, 2][case % 3]);
            base.ram.set_w(t + 74, [0, 1, 2, 3][case % 4]);
            base.ram.set_w(t + 76, (case % 8) as u16);
            base.ram
                .set_w(owner + 56, if case % 7 == 0 { 16 } else { 0 });
            base.ram.set_w(player + 32, 120);
            base.ram.set_w(player + 36, (-120i16) as u16);
            base.ram
                .set_w(player + 56, if case % 5 == 0 { 1 } else { 0 });
            base.ram
                .set_w(player + 60, if case % 2 == 0 { 1 } else { 65535 });
            base.ram.set_b(player + 64, [0, 1, 3, 4][case % 4]);
            base.ram.set_w(0x406ee2, phase);
            base.ram.set_w(0x406fc2, (case % 2) as u16);
            base.ram.set_w(0x407a48, 0);
            base.ram.set_l(0x406b62, 0xa73d2);
            for at in 0x407012..0x4074d2 {
                base.ram.set_b(at, if case % 3 == 0 { 0 } else { passable });
            }
            for at in 0x4074d2..0x408000 {
                base.ram.set_b(at, 0);
            }
            for (entry, native) in [
                (
                    0x8de4a,
                    pacman_arrangement::ghost_state::copied_animation
                        as fn(&mut Machine, &Program, u32),
                ),
                (0x8de74, pacman_arrangement::ghost_state::copied_particle),
                (
                    0x8e568,
                    pacman_arrangement::ghost_state::disappearance_frames,
                ),
            ] {
                let mut m = base.clone();
                let mut regs = Registers::default();
                m.residue.d[3] = rng.bits() as u32;
                regs.d[3] = m.residue.d[3];
                regs.a[5] = t;
                regs.a[6] = 0x400800;
                record_region8_coverage(&roms, &m, entry, regs);
                let result = oracle.simulate(&m, entry, regs);
                let expected_d3 = result.registers.d[3];
                let mut reference = m.clone();
                apply_vdp_result(&mut reference, result);
                native(&mut m, &p, t);
                assert_eq!(m.residue.d[3], expected_d3, "{entry:x}: D3 case {case}");
                let diffs = machine_differences(&m, &reference, 16);
                assert!(
                    diffs.is_empty(),
                    "entry {entry:x} stream {stream:x} phase {phase}: {diffs:#?}"
                );
            }
        }
    }
}

#[test]
fn ghost_dash_and_recovery_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x8d3bc);
    let mut cases = Vec::new();
    for (entry, first) in [
        (0x8d3bc, 0x8d878),
        (0x8d3bc, 0x8d8a4),
        (0x8d604, 0x8d8d0),
        (0x8d604, 0x8d914),
    ] {
        let mut at = first;
        loop {
            cases.push((entry, at));
            if p.b(at) == 0 {
                break;
            }
            at += 4;
            assert!(at < first + 512);
        }
    }
    for index in 0..400 {
        let (entry, stream) = if index >= 384 {
            *cases
                .iter()
                .find(|(entry, at)| *entry == 0x8d3bc && p.b(*at) == 0)
                .unwrap()
        } else if index < cases.len() * 4 {
            cases[index / 4]
        } else if index % 2 == 0 {
            (0x8d4ea, 0)
        } else {
            (0x8ca06, 0)
        };
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_w(
            t + 20,
            if entry == 0x8ca06 && index % 3 == 0 {
                16
            } else {
                0
            },
        );
        m.ram.set_l(
            t + 32,
            ([20u32, 70, 120, 186, 236][index % 5] << 16) | 0x98cc,
        );
        m.ram.set_l(t + 36, ((-120i32 as u32) << 16) | 8);
        m.ram.set_w(t + 44, 1);
        m.ram.set_w(t + 46, [0x80, 0x8b, 0x85][index % 3]);
        m.ram.set_b(
            t + 54,
            if entry == 0x8ca06 {
                2
            } else {
                (index % 6) as u8
            },
        );
        m.ram.set_w(t + 58, 80);
        m.ram.set_w(t + 60, [0, 1, 65535][index % 3]);
        m.ram.set_b(t + 64, (index % 4) as u8);
        m.ram.set_b(t + 78, [0, 1, 2, 4][index % 4]);
        m.ram
            .set_b(t + 79, [0, 10, 11, 127, 128, 255][index / 2 % 6]);
        m.ram.set_b(
            t + 95,
            if entry == 0x8ca06 {
                2
            } else {
                u8::from(index % 7 == 0)
            },
        );
        m.ram.set_b(t + 103, [0, 1, 3, 4][index / 6 % 4]);
        m.ram.set_l(t + 120, stream);
        m.ram.set_w(t + 124, [168, 216, 65535][index % 3]);
        if entry == 0x8d4ea {
            m.ram.set_w(t + 120, [80, 87, 992][index / 3 % 3]);
        }
        if entry == 0x8ca06 {
            m.ram.set_b(t + 120, [0, 1, 255][index / 3 % 3]);
        }
        m.ram.set_l(0x406b62, 0xa73d2);
        m.ram.set_w(
            0x406ee2,
            if entry == 0x8ca06 {
                20
            } else {
                [0, 8, 12, 0][index / 4 % 4]
            },
        );
        m.ram
            .set_w(0x406eee, if index / 2 % 2 == 0 { 0 } else { 65535 });
        m.ram.set_w(0x407a48, 0);
        for at in 0x407012..0x4074d2 {
            m.ram.set_b(at, [0, 1, 64][index % 3]);
        }
        for at in 0x4074d2..0x408000 {
            m.ram.set_b(at, 0);
        }
        if entry == 0x8d4ea && index % 3 == 2 {
            m.ram.set_w(t + 36, (-32i16) as u16);
        }
        if entry == 0x8d3bc && p.b(stream) == 0 {
            m.ram.set_w(0x406ee2, 0);
            m.ram.set_b(t + 95, 0);
            m.ram.set_b(t + 78, 0);
        }
        if index >= 384 {
            while m.ram.w(tasks::vars::LIVE) < 127 - (index % 3) as u16 {
                tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            }
        }
        let native = match entry {
            0x8d3bc => pacman_arrangement::ghost_state::dash_prepare,
            0x8d4ea => pacman_arrangement::ghost_state::dash_move,
            0x8d604 => pacman_arrangement::ghost_state::dash_impact,
            0x8ca06 => pacman_arrangement::ghost_state::recovery_rotation,
            _ => unreachable!(),
        };
        let mut regs = Registers::default();
        m.residue.d[3] = rng.bits() as u32;
        regs.d[3] = m.residue.d[3];
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        record_region8_coverage(&roms, &m, entry, regs);
        let result = oracle.simulate(&m, entry, regs);
        let expected_d3 = result.registers.d[3];
        let mut reference = m.clone();
        apply_vdp_result(&mut reference, result);
        native(&mut m, &p, t);
        assert_eq!(m.residue.d[3], expected_d3, "{entry:x}: D3 index {index}");
        let diffs = machine_differences(&m, &reference, 16);
        assert!(
            diffs.is_empty(),
            "entry {entry:x} index {index} stream {stream:x}: {diffs:#?}"
        );
    }
}

#[test]
fn ghost_recovery_vanish_exhaustion_matches_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else {
        return;
    };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x8e55c);
    let mut m = random_machine(&mut rng, 0);
    tasks::init(&mut m.ram);
    tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
    let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
    while tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).is_some() {}
    m.ram.set_w(t + 20, 16);
    m.ram.set_w(t + 46, 133);
    m.ram.set_b(t + 78, 1);
    m.ram.set_b(t + 87, 4);
    m.ram.set_b(t + 103, 1);
    m.ram.set_b(t + 120, 0);
    m.ram.set_w(0x406eee, 65535);
    m.ram.set_w(0x406ee2, 0);
    m.ram.set_w(0x406f94, 0);
    m.ram.set_b(0x406f4a, 0);
    m.ram.set_l(0x406fcc, 0);
    let mut regs = Registers::default();
    regs.a[5] = t;
    regs.a[6] = 0x400800;
    record_region8_coverage(&roms, &m, 0x8ca06, regs);
    let original = OracleTasks::new(&roms).simulate(&m, 0x8ca06, regs);
    let mut reference = m.clone();
    apply_vdp_result(&mut reference, original);
    pacman_arrangement::ghost_state::recovery_rotation(&mut m, &p, t);
    let diffs = machine_differences(&m, &reference, 16);
    assert!(diffs.is_empty(), "recovery vanish overflow: {diffs:#?}");
}

#[test]
fn ghost_placement_continuations_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x8da66);
    let mut records = Vec::new();
    for first in [0x8dd15, 0x8dd29] {
        let mut at = first;
        loop {
            records.push(at);
            if p.b(at) == 0 {
                break;
            }
            at += 2;
            assert!(at < first + 128);
        }
    }
    for case in 0..200 {
        let mut base = random_machine(&mut rng, 0);
        tasks::init(&mut base.ram);
        tasks::spawn(&mut base.ram, tasks::BLOCKS, 1).unwrap();
        let t = tasks::spawn(&mut base.ram, tasks::BLOCKS, 3).unwrap();
        base.ram.set_w(t + 20, 0);
        base.ram.set_l(t + 32, 120 << 16);
        base.ram.set_l(t + 36, (-120i32 as u32) << 16);
        base.ram.set_w(t + 44, 1);
        base.ram
            .set_w(t + 46, 0x80 | [0, 3, 4, 5, 11, 15][case % 6]);
        base.ram.set_w(t + 58, 80);
        base.ram.set_b(t + 78, (case / 3 % 3) as u8);
        base.ram.set_b(t + 95, u8::from(case % 13 == 0));
        base.ram.set_l(t + 120, records[case % records.len()]);
        base.ram.set_w(t + 124, [0, 4, 15][case % 3]);
        base.ram.set_w(t + 74, (case % 5) as u16);
        base.ram.set_w(t + 76, [0, 1, 2, 32768][case % 4]);
        base.ram.set_w(0x406ee2, [0, 4, 8, 12][case / 12 % 4]);
        base.ram.set_l(0x406b62, 0xa73d2);
        base.ram.set_w(0x407a48, 0);
        for at in [0x406e78, 0x406e7c, 0x406e80, 0x406e84] {
            base.ram.set_l(at, 0);
        }
        for at in 0x4074d2..0x4079b0 {
            base.ram.set_b(at, 0);
        }
        base.ram.set_l(0x406fb4, 0x4074d2);
        base.ram.set_l(0x406fb8, 0x407a4c);
        base.ram.set_w(0x406fb0, (case % 250 + 1) as u16);
        base.ram.set_w(0x406fb2, 64);
        base.ram.set_b(0x406fac, 15);
        base.ram.set_w(0x406fae, 120);
        base.ram.set_b(0x406fa2, 14);
        base.ram.set_w(0x406fa4, (case % 4) as u16);
        base.ram.set_w(0x406fa8, (case / 4 % 5) as u16);
        for (entry, native) in [
            (
                0x8da06,
                pacman_arrangement::ghost_state::placement_align as fn(&mut Machine, &Program, u32),
            ),
            (0x8da66, pacman_arrangement::ghost_state::placement_animate),
            (0x8dc20, pacman_arrangement::ghost_state::placement_recover),
            (0x8dc76, pacman_arrangement::ghost_state::placement_restore),
            (0x8dcd8, pacman_arrangement::ghost_state::placement_sprite),
            (
                0x8dd02,
                pacman_arrangement::ghost_state::placement_sprite_wait,
            ),
        ] {
            let mut m = base.clone();
            if entry == 0x8da66 && case >= 192 {
                let terminal = *records.iter().find(|at| p.b(**at) == 0).unwrap();
                m.ram.set_l(t + 120, terminal);
                m.ram.set_w(0x406ee2, 0);
                m.ram.set_b(t + 78, 0);
                m.ram.set_b(t + 95, 0);
                m.ram.set_w(0x406fa4, 2);
                m.ram.set_w(0x406fa8, 3);
                if case % 2 == 0 {
                    while tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).is_some() {}
                }
            }
            let mut regs = Registers::default();
            regs.a[5] = t;
            regs.a[6] = 0x400800;
            record_region8_coverage(&roms, &m, entry, regs);
            let result = oracle.simulate(&m, entry, regs);
            let mut reference = m.clone();
            apply_vdp_result(&mut reference, result);
            native(&mut m, &p, t);
            let diffs = machine_differences(&m, &reference, 16);
            assert!(diffs.is_empty(), "entry {entry:x} case {case}: {diffs:#?}");
        }
    }
}

#[test]
fn ghost_horizontal_effects_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x8e040);
    let mut records = Vec::new();
    let mut at = 0x8e2da;
    loop {
        records.push(at);
        if p.b(at) == 0 {
            break;
        }
        at += 3;
        assert!(at < 0x8e314);
    }
    let mut particle_frames = Vec::new();
    let mut at = 0x8e2be;
    loop {
        particle_frames.push(at - 0x8e2be);
        if p.b(at) == 0 {
            break;
        }
        at += 2;
        assert!(at < 0x8e2da);
    }
    for case in 0..196 {
        let mut base = random_machine(&mut rng, 0);
        tasks::init(&mut base.ram);
        tasks::spawn(&mut base.ram, tasks::BLOCKS, 1).unwrap();
        let t = tasks::spawn(&mut base.ram, tasks::BLOCKS, 3).unwrap();
        base.ram.set_w(t + 20, 0);
        base.ram.set_l(t + 32, 124 << 16);
        base.ram.set_l(t + 36, (-120i32 as u32) << 16);
        base.ram.set_w(t + 44, 1);
        base.ram.set_w(t + 46, 133);
        base.ram.set_w(t + 58, 80);
        base.ram.set_w(t + 74, [0, 1, 2, 16][case / 4 % 4]);
        base.ram.set_b(t + 64, (case % 4) as u8);
        base.ram.set_b(t + 65, ((case + 1) % 4) as u8);
        base.ram.set_b(t + 76, [0, 1, 2][case % 3]);
        base.ram.set_b(t + 78, [0, 1, 2][case / 3 % 3]);
        base.ram.set_b(t + 95, u8::from(case % 11 == 0));
        base.ram.set_l(t + 124, records[case % records.len()]);
        base.ram.set_w(0x406ee2, [0, 4, 8, 12][case / 12 % 4]);
        base.ram.set_l(0x406b62, 0xa73d2);
        base.ram.set_w(0x407a48, 0);
        for at in [0x406e78, 0x406e7c, 0x406e80, 0x406e84] {
            base.ram.set_l(at, 0);
        }
        for at in 0x4074d2..0x4079b0 {
            base.ram.set_b(at, 0);
        }
        for (entry, native) in [
            (
                0x8e040,
                pacman_arrangement::ghost_state::horizontal_prepare
                    as fn(&mut Machine, &Program, u32),
            ),
            (0x8e1d4, pacman_arrangement::ghost_state::horizontal_rise),
            (0x8e23c, pacman_arrangement::ghost_state::mirror_enter),
            (
                0x8e276,
                pacman_arrangement::ghost_state::horizontal_particle,
            ),
        ] {
            let mut m = base.clone();
            if entry == 0x8e276 {
                m.ram
                    .set_w(t + 74, particle_frames[case % particle_frames.len()] as u16);
            }
            if entry == 0x8e040 && case >= 192 {
                let terminal = *records.iter().find(|at| p.b(**at) == 0).unwrap();
                m.ram.set_l(t + 124, terminal);
                m.ram.set_w(0x406ee2, 0);
                m.ram.set_b(t + 78, 0);
                m.ram.set_b(t + 95, 0);
                while m.ram.w(tasks::vars::LIVE) < 127 - (case % 2) as u16 {
                    tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
                }
            }
            let mut regs = Registers::default();
            regs.a[5] = t;
            regs.a[6] = 0x400800;
            record_region8_coverage(&roms, &m, entry, regs);
            let result = oracle.simulate(&m, entry, regs);
            let mut reference = m.clone();
            apply_vdp_result(&mut reference, result);
            native(&mut m, &p, t);
            let diffs = machine_differences(&m, &reference, 16);
            assert!(diffs.is_empty(), "entry {entry:x} case {case}: {diffs:#?}");
        }
    }
}

#[test]
fn ending_controller_branches_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x8ede2);
    for handler in pacman_arrangement::ending::HANDLERS {
        for case in 0..96 {
            let mut m = random_machine(&mut rng, 0);
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            if case % 3 != 0 {
                tasks::spawn(&mut m.ram, t, 1).unwrap();
            }
            if case % 3 == 2 {
                tasks::spawn(&mut m.ram, t, 1).unwrap();
            }
            m.ram.set_l(t + 28, handler.address);
            m.ram.set_l(t + 32, 124 << 16);
            m.ram.set_l(
                t + 36,
                (([-408i32, -282, -281, -8][case % 4] as u32) << 16) | 32768,
            );
            m.ram.set_w(t + 40, [1, 2, 30, 32, 34][case % 5]);
            m.ram.set_w(t + 44, 1);
            m.ram.set_w(t + 58, [32, 444, 448][case % 3]);
            m.ram.set_w(t + 74, [65535, 0, 1, 2, 30, 128][case % 6]);
            m.ram.set_w(t + 76, (case % 6) as u16);
            m.ram.set_b(t + 78, [0, 1, 2, 128][case / 3 % 4]);
            m.ram.set_b(t + 79, 5);
            m.ram.set_l(
                t + 120,
                [0, 0x1c1c1c1c, 0x7c7c7c7c, 0x80808080, 0x04040404][case % 5],
            );
            m.ram.set_w(global(64), [0, 1, 16, 40, 80][case / 3 % 5]);
            m.ram.set_w(
                global(1202),
                [0x6000, 0x7000, 0x8c00, 0x9000][case % 4] | ((case / 4 % 8) * 2) as u16,
            );
            m.ram.set_w(0x406e66, (case % 4) as u16);
            m.ram.set_w(0x406ee4, 22);
            m.ram.set_l(0x406b62, 0xa73d2);
            m.ram.set_b(0x406eec, (case % 2) as u8);
            m.ram.set_b(0x406eed, (case / 2 % 2) as u8);
            m.ram
                .set_b(global(37), if case / 4 % 2 == 0 { 0 } else { 16 });
            m.ram
                .set_b(global(39), if case / 8 % 2 == 0 { 0 } else { 16 });
            if handler.address == 0x8f57e {
                m.ram.set_l(t + 120, 0xd84c);
                m.ram.set_l(t + 124, 0x904c);
                m.ram.set_w(t + 74, [0, 126, 128, 130][case % 4]);
            }
            if matches!(handler.address, 0x8f420 | 0x8f5d6) {
                m.ram.set_w(t + 74, [65535, 0, 1, 2][case % 4]);
            }
            if handler.address == 0x8faa0 {
                m.ram.set_w(t + 20, 16);
                m.ram
                    .set_l(t + 120, p.l(0x8f9bc + (case % 6) as u32 * 8 + 4));
                m.ram.set_b(t + 90, 0);
            }
            if handler.address == 0x8f26a {
                m.ram.set_b(t + 78, [0, 7, 15, 255][case % 4]);
            }
            if handler.address == 0x8f73c && case % 2 == 0 {
                m.ram.set_l(0x4004fc, 0);
            }
            // The six setup allocations and the intermediate scene effects
            // also have real allocation-failure exits.
            if case >= 88 && matches!(handler.address, 0x8ede2 | 0x8f420 | 0x8f636 | 0x8f9ec) {
                let leave = (case - 88) as u16;
                while m.ram.w(tasks::vars::LIVE) < 127 - leave {
                    tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
                }
                m.ram.set_b(t + 78, 0);
                if handler.address == 0x8f420 {
                    m.ram.set_w(t + 74, 65535);
                }
                if handler.address == 0x8f636 {
                    m.ram.set_w(t + 74, 1);
                }
            }
            let mut regs = Registers {
                d: m.residue.d,
                ..Registers::default()
            };
            regs.a[5] = t;
            regs.a[6] = 0x400800;
            if handler.address == 0x8ede2 && m.ram.w(tasks::vars::LIVE) == 127 {
                let mut board = ncv2_oracle::Board::new(&roms.maincpu);
                board.ram.copy_from_slice(m.ram.image());
                board.vdp = m.vdp.clone();
                board.eeprom.copy_from_slice(&m.eeprom[..]);
                board.acks = ncv2_testkit::SUB_ACKS.to_vec();
                board.trace_pcs = true;
                let result = board.run_until(handler.address, regs, &[0x8426a]).unwrap();
                assert_eq!(result.stopped_at, Some(0x8426a));
                assert!(result.faults.is_empty());
                (handler.run)(&mut m, &p, t);
                let diffs = machine_differences(&m, &ncv2_testkit::machine_from_board(&board), 16);
                assert!(diffs.is_empty(), "ending full pool: {diffs:#?}");
                assert_eq!(
                    m.halt,
                    Some(ncv2_core::system::Halt::CpuFault { address: 0x8426a })
                );
                record_movement_coverage(&mut board);
                continue;
            }
            record_region8_coverage(&roms, &m, handler.address, regs);
            let result = oracle.simulate(&m, handler.address, regs);
            let residue = ncv2_testkit::residue_of(&result.registers);
            let mut reference = m.clone();
            apply_vdp_result(&mut reference, result);
            (handler.run)(&mut m, &p, t);
            let wrong = m.residue.differing(&residue, &mask);
            assert!(
                wrong.is_empty(),
                "entry {:x} case {case} residue: {wrong:x?}; native {:x?}, original {:x?}",
                handler.address,
                m.residue.d,
                residue.d
            );
            let diffs = machine_differences(&m, &reference, 16);
            assert!(
                diffs.is_empty(),
                "entry {:x} case {case}: {diffs:#?}",
                handler.address
            );
        }
    }
}

/// The selector has direct 0x8bb38 slots as well as family constructors.
/// A turning ghost does not use the inherited sprite-table register A4.
#[test]
fn ghost_direct_selector_turn_matches_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x8bb38);
    let mut oracle = OracleTasks::new(&roms);
    let mut covered = std::collections::BTreeSet::new();
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = true;
    for kind in [20, 24, 28, 48, 52, 56, 60] {
        for (state, turning, clock, sprite, target, minimum) in [
            (0, 1, 0, 0x006b, 0, 0),
            (1, 1, 1, 0x006b, 0, 0),
            (3, 255, 1, 0x0060, 11, 2),
            (4, 1, 1, 0x0063, 4, 0),
        ] {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap(); // Live successor for original unlink.
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            for slot in [0x406e78, 0x406e7c, 0x406e80, 0x406e84, 0x406e88, 0x406e8c] {
                m.ram.set_l(slot, 0);
            }
            m.ram.set_w(0x406ee2, 20);
            m.ram.set_w(0x406fde, 0);
            m.ram.set_w(0x406fe0, 0);
            m.ram.set_w(0x406f94, 0);
            m.ram.set_b(0x406e67, clock);
            m.ram.set_w(t + 20, kind);
            m.ram.set_b(t + 54, state);
            m.ram.set_b(t + 101, turning);
            m.ram.set_b(t + 24, target);
            m.ram.set_b(t + 25, minimum);
            m.ram.set_w(t + 46, sprite);
            m.ram.set_w(t + 32, 120);
            m.ram.set_w(t + 36, (-80i16) as u16);
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            m.residue.a[4] = 0xdeadbeef; // Must not be dereferenced on this path.
            oracle.registers.d = m.residue.d;
            oracle.registers.a[4] = m.residue.a[4];
            let mut expected = m.clone();
            let registers = oracle.handler_registers(&m, 0x8ba1a, t);
            board.ram.copy_from_slice(m.ram.image());
            board.vdp = m.vdp.clone();
            board.eeprom.copy_from_slice(&m.eeprom[..]);
            board.call(0x8ba1a, registers).unwrap();
            covered.extend(board.visited.drain(..));
            oracle.run_handler(&mut expected, 0x8ba1a, t);
            pacman_arrangement::ghost_sprite::update(&mut m, &p, t);
            let diffs = machine_differences(&m, &expected, 16);
            assert!(diffs.is_empty(), "kind {kind}, state {state}: {diffs:?}");
            assert_eq!(m.residue.d[3], oracle.registers.d[3]);
            assert_eq!(m.residue.d[4], oracle.registers.d[4]);
            assert_eq!(m.residue.d[5], oracle.registers.d[5]);
        }
    }
    for pc in [0x8bb38, 0x8bc6e, 0x8bc92, 0x8bca4, 0x8bcb0] {
        assert!(covered.contains(&pc), "missing {pc:x}");
    }
}

#[test]
fn freeze_item_orbit_and_expiry_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xb2e6a);
    let mut oracle = OracleTasks::new(&roms);
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = true;
    let mut covered = std::collections::BTreeSet::new();
    for timer in [480, 92, 91, 90, 89, 17, 16, 15, 2, 1, 0, 0x8000, 0xffff] {
        for phase in [0, 0x4000, 0x8000, 0xc000, 0xffff] {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap(); // Live successor for original unlink.
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            let ghosts: Vec<_> = (0..5)
                .map(|_| tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap())
                .collect();
            m.ram.set_w(FREEZE_TIMER_FOR_TEST, timer);
            m.ram.set_l(t + 28, 0xb2e6a);
            m.ram.set_w(t + 74, rng.below(32) as u16);
            m.ram.set_w(t + 76, phase);
            m.ram.set_w(t + 50, 5);
            m.ram.set_l(0x406b62, 0x408200);
            for offset in 0..16 {
                m.ram.set_b(0x408200 + offset, rng.below(16) as u8);
            }
            m.ram
                .set_l(0x406e88, if phase == 0xffff { 0 } else { ghosts[0] });
            for (i, &ghost) in ghosts.iter().enumerate() {
                m.ram
                    .set_l(ghost + 116, ghosts.get(i + 1).copied().unwrap_or(0));
                m.ram.set_w(ghost + 20, [0, 16, 32, 36, 44][i]);
                m.ram.set_b(ghost + 54, [0, 1, 2, 2, 3][i]);
                m.ram.set_w(ghost + 44, if i == 2 { 0 } else { 2 });
            }
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            oracle.registers.d = m.residue.d;
            let mut expected = m.clone();
            board.ram.copy_from_slice(m.ram.image());
            board.vdp = m.vdp.clone();
            board.eeprom.copy_from_slice(&m.eeprom[..]);
            let registers = oracle.handler_registers(&m, 0xb2e6a, t);
            let outcome = board.call(0xb2e6a, registers).unwrap();
            assert!(outcome.faults.is_empty());
            covered.extend(board.visited.drain(..));
            oracle.run_handler(&mut expected, 0xb2e6a, t);
            pacman_arrangement::high_items::freeze_effect(&mut m, &p, t);
            let diffs = machine_differences(&m, &expected, 16);
            assert!(
                diffs.is_empty(),
                "timer {timer:x}, angle {phase:x}: {diffs:?}"
            );
            for reg in [1, 3, 4, 5, 7] {
                assert_eq!(
                    m.residue.d[reg], oracle.registers.d[reg],
                    "D{reg}, timer {timer:x}, angle {phase:x}"
                );
            }
        }
    }
    if let Some(path) = std::env::var_os("NCV2_FREEZE_COVERAGE") {
        std::fs::write(
            path,
            covered
                .iter()
                .map(|pc| format!("{pc:x}\n"))
                .collect::<String>(),
        )
        .unwrap();
    }
}
const FREEZE_TIMER_FOR_TEST: u32 = 0x406f94;

#[test]
fn release_continuation_entries_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let mut rng = Rng(0x8985893f4a);
    let mut game = pacman_arrangement::Game::new(&roms).unwrap();
    for entry in [0x89858, 0x9f1f2, 0xb9416, 0x93f4a] {
        for case in 0..16 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap(); // Live successor for original unlink.
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
            m.ram.set_l(t + 28, entry);
            m.ram.set_w(t + 36, (-300 - case * 8i16) as u16);
            m.ram.set_w(t + 58, 256);
            if entry == 0x93f4a {
                m.ram.set_w(0x406fc6, 1);
                m.ram.set_w(0x406ff8, 1);
            }
            let diffs = compare_round(&roms, &m, entry, t, |m| assert!(game.try_run(m, entry, t)));
            assert!(diffs.is_empty(), "entry {entry:x} case {case}: {diffs:?}");
        }
    }
}

#[test]
fn frozen_eyes_continuations_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x8c63c);
    let mut oracle = OracleTasks::new(&roms);
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = true;
    let mut covered = std::collections::BTreeSet::new();
    for entry in [0x8c63c, 0x8c64a] {
        for (clock, code, timer, phase) in [
            (0, 0x6f, 0, 255),
            (0, 0x64, 1, 15),
            (0, 0x6f, 1, 31),
            (1, 0x61, 0xffff, 30),
            (1, 0x6f, 0, 31),
        ] {
            let mut m = random_machine(&mut rng, 0);
            let task = 0x400d80;
            m.ram.set_w(task + 46, code);
            m.ram.set_l(task + 124, 0x898cc);
            m.ram.set_b(task + 79, phase);
            m.ram.set_w(0x406e66, clock);
            m.ram.set_w(0x406f94, timer);
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            oracle.registers.d = m.residue.d;
            let registers = oracle.handler_registers(&m, entry, task);
            board.ram.copy_from_slice(m.ram.image());
            board.vdp = m.vdp.clone();
            board.eeprom.copy_from_slice(&m.eeprom[..]);
            let outcome = board.call(entry, registers).unwrap();
            assert!(outcome.faults.is_empty());
            covered.extend(board.visited.drain(..));
            let mut expected = m.clone();
            oracle.run_handler(&mut expected, entry, task);
            if entry == 0x8c63c {
                pacman_arrangement::ghost_sprite::frozen_eyes_begin(&mut m, &p, task);
            } else {
                pacman_arrangement::ghost_sprite::frozen_eyes(&mut m, &p, task);
            }
            let diffs = machine_differences(&m, &expected, 16);
            assert!(
                diffs.is_empty(),
                "entry {entry:x}, clock {clock}, code {code:x}: {diffs:?}"
            );
            for reg in [1, 3, 4, 5, 7] {
                assert_eq!(m.residue.d[reg], oracle.registers.d[reg], "D{reg}");
            }
        }
    }
    for pc in [0x8c63c, 0x8c66a, 0x8c692, 0x8c694, 0x8c69e] {
        assert!(covered.contains(&pc), "missing {pc:x}");
    }
    if let Some(path) = std::env::var_os("NCV2_FROZEN_EYES_COVERAGE") {
        std::fs::write(
            path,
            covered
                .iter()
                .map(|pc| format!("{pc:x}\n"))
                .collect::<String>(),
        )
        .unwrap();
    }
}

#[test]
fn mirror_contact_pauses_owner_matches_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x8c0ee);
    let mut oracle = OracleTasks::new(&roms);
    let mut board = ncv2_oracle::Board::new(&roms.maincpu);
    board.trace_pcs = true;
    let mut covered = std::collections::BTreeSet::new();
    for hits in [1, 2] {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let player = tasks::spawn(&mut m.ram, parent, 3).unwrap();
        let owner = tasks::spawn(&mut m.ram, parent, 3).unwrap();
        let mirror = tasks::spawn(&mut m.ram, parent, 3).unwrap();
        for a in 0x4074d2..0x407992 {
            m.ram.set_b(a, 0);
        }
        for a in [0x406e78, 0x406e7c, 0x406e80, 0x406e84] {
            m.ram.set_l(a, 0);
        }
        for a in [0x406ee2, 0x406eec, 0x406f94, 0x408052] {
            m.ram.set_w(a, 0);
        }
        m.ram.set_l(0x406e78, player);
        m.ram.set_w(0x407a48, 1);
        m.ram.set_w(owner + 20, 40);
        m.ram.set_l(owner + 28, 0x898cc);
        for (f, v) in [
            (32, 100),
            (36, (-100i16) as u16),
            (40, 8),
            (42, 8),
            (44, 1),
            (46, 96),
            (56, 0),
            (64, 0),
        ] {
            m.ram.set_w(owner + f, v);
        }
        m.ram.set_b(owner + 54, 0);
        m.ram.set_l(mirror + 28, 0x8e314);
        m.ram.set_w(mirror + 20, 48);
        m.ram.set_l(mirror + 124, owner);
        for (f, v) in [(32, 148), (36, (-100i16) as u16), (42, 8), (56, 0), (96, 0)] {
            m.ram.set_w(player + f, v);
        }
        m.ram.set_l(player + 28, 0x90b4e);
        m.ram.set_b(player + 55, hits);
        m.ram.set_b(player + 89, 0);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        oracle.registers.d = m.residue.d;
        let registers = oracle.handler_registers(&m, 0x8e314, mirror);
        board.ram.copy_from_slice(m.ram.image());
        board.vdp = m.vdp.clone();
        board.eeprom.copy_from_slice(&m.eeprom[..]);
        let outcome = board.call(0x8e314, registers).unwrap();
        assert!(outcome.faults.is_empty(), "{:?}", outcome.faults);
        covered.extend(board.visited.drain(..));
        let mut expected = m.clone();
        oracle.run_handler(&mut expected, 0x8e314, mirror);
        pacman_arrangement::ghost_state::mirror_sprite(&mut m, &p, mirror);
        let diffs = machine_differences(&m, &expected, 16);
        assert!(diffs.is_empty(), "hits={hits}: {diffs:?}");
        assert_eq!(m.ram.l(mirror + 28), 0x8e314);
        if hits == 1 {
            assert_eq!(m.ram.l(owner + 28), 0x8c114);
            let continuation = compare_round(&roms, &m, 0x8c114, owner, |m| {
                pacman_arrangement::ghost_state::collision_pause(m, &p, owner);
            });
            assert!(
                continuation.is_empty(),
                "owner continuation: {continuation:?}"
            );
        }
    }
    for pc in [
        0x8c0ee, 0x8c0f2, 0x8c0fa, 0x8c100, 0x8c104, 0x8c10a, 0x8c10e,
    ] {
        assert!(covered.contains(&pc), "missing {pc:x}");
    }
    if let Some(path) = std::env::var_os("NCV2_CLONE_COVERAGE") {
        std::fs::write(
            path,
            covered
                .iter()
                .map(|a| format!("{a:x}\n"))
                .collect::<String>(),
        )
        .unwrap();
    }
}

#[test]
fn player_join_sound_countdown_matches_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x95e5a);
    // Both branch outcomes, normal lifetime, signed overflow and wraparound.
    for timer in [0, 1, 2, 113, 114, 32767, 32768, 32769, 65535] {
        for kind in [2, 3] {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            tasks::spawn(&mut m.ram, parent, 1).unwrap();
            let t = tasks::spawn(&mut m.ram, parent, kind).unwrap();
            m.ram.set_l(t + 28, 0x95e5a);
            m.ram.set_w(t + 74, timer);
            let differences = compare_region_port(&roms, &m, 0x95e5a, t, |m| {
                pacman_arrangement::player_start::stop_join_sound(m, &p, t);
            });
            assert!(differences.is_empty(), "timer={timer}: {differences:?}");
            let mut regs = Registers::default();
            regs.a[5] = t;
            regs.a[6] = 0x400800;
            regs.d[0] = t;
            record_region8_coverage(&roms, &m, 0x95e5a, regs);
        }
    }
}

#[test]
fn other_player_continue_paths_match_original() {
    use ncv2_core::system::{stats, tasks};
    use pacman_arrangement::player_restart;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0x946fc);
    for (entry, run) in [
        (
            0x946fc,
            player_restart::other_player_continue as pacman_arrangement::Handler,
        ),
        (0x94854, player_restart::wait_other_player),
    ] {
        for case in 0..48 {
            let mut m = random_machine(&mut rng, 0);
            tasks::init(&mut m.ram);
            let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            let object = tasks::spawn(&mut m.ram, t, 3).unwrap();
            stats::reset_queue(&mut m.ram);
            m.ram.set_l(t + 28, entry);
            m.ram.set_b(t + 46, (case % 2) as u8);
            m.ram.set_w(t + 16, ((case / 2) % 3) as u16);
            m.ram.set_l(t + 72, if case % 4 == 0 { 0 } else { object });
            m.ram
                .set_l(0x406ede, if case % 3 == 0 { 0x408100 } else { 0xa72ca });
            m.ram.set_w(0x406ef2, 345 + (case % 4) as u16);
            m.ram.set_w(global(182), if case % 5 == 0 { 1 } else { 0 });
            m.ram.set_w(global(240), (case % 2) as u16);
            m.ram.set_b(global(195), (case % 4) as u8);
            let differences = compare_region_port(&roms, &m, entry, t, |m| run(m, &p, t));
            assert!(
                differences.is_empty(),
                "{entry:x} case={case}: {differences:?}"
            );
            let mut regs = Registers::default();
            regs.a[5] = t;
            regs.a[6] = 0x400800;
            regs.d[0] = t;
            record_region8_coverage(&roms, &m, entry, regs);
        }
    }
}
