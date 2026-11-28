//! Oracle comparisons for the high-address Pac-Man Arrangement families.
use ncv2_oracle::Registers;
use ncv2_testkit::{OracleTasks, Rng, machine_differences, random_machine, roms};
use pacman_arrangement::{background_objects, program::Program};

#[test]
fn scrolling_objects_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb6bc6);
    // Every table pair, including its zero terminator, plus signed clipping
    // edges, the fractional borrow and signed countdown boundaries.
    let end = (0..128).step_by(2).find(|i| p.b(0xb6d26 + i) == 0).unwrap();
    let mut coverage = std::collections::BTreeSet::new();
    for case in 0..256 {
        let t = 0x401000;
        let mut m = random_machine(&mut rng, 0);
        m.ram
            .set_w(t + 32, [23, 24, 25, 304, 305, 0, 511, 512][case % 8]);
        m.ram.set_w(
            t + 36,
            [-297i16, -296, -295, 44, 45, 46][case / 8 % 6] as u16,
        );
        m.ram
            .set_w(t + 34, [0, 0x7fff, 0x8000, 0xffff][case / 3 % 4]);
        m.ram
            .set_w(t + 38, [0, 0x7fff, 0x8000, 0xffff][case / 5 % 4]);
        m.ram.set_w(t + 74, ((case as u32 % (end / 2)) * 2) as u16);
        m.ram
            .set_w(t + 76, [0, 1, 2, 16, 0x8000, 0xffff][case / 7 % 6]);
        let mut regs = Registers::default();
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        regs.d = std::array::from_fn(|_| rng.bits() as u32);
        m.residue.d = regs.d;
        if std::env::var_os("NCV2_HIGH_COVERAGE").is_some() {
            let mut board = ncv2_oracle::Board::new(&roms.maincpu);
            board.ram.copy_from_slice(m.ram.image());
            board.trace_pcs = true;
            let outcome = board.call(0xb6bc6, regs).unwrap();
            assert!(outcome.faults.is_empty());
            coverage.extend(board.visited);
        }
        let expected = oracle.simulate(&m, 0xb6bc6, regs);
        background_objects::scroll(&mut m, &p, t);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        assert!(
            machine_differences(&m, &reference, 16).is_empty(),
            "case {case}"
        );
        for i in 1..8 {
            assert_eq!(m.residue.d[i], expected.registers.d[i], "case {case} D{i}");
        }
    }
    if let Some(path) = std::env::var_os("NCV2_HIGH_COVERAGE") {
        let lines: String = coverage.iter().map(|pc| format!("{pc:x}\n")).collect();
        std::fs::write(path, lines).unwrap();
    }
}

#[test]
fn parked_object_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb6e3c);
    let mut m = random_machine(&mut rng, 0);
    let mut regs = Registers::default();
    regs.a[5] = 0x401000;
    let expected = oracle.simulate(&m, 0xb6e3c, regs);
    background_objects::parked(&mut m, &p, regs.a[5]);
    let mut reference = m.clone();
    reference.ram.image_mut().copy_from_slice(&expected.ram);
    reference.vdp = expected.vdp;
    assert!(machine_differences(&m, &reference, 16).is_empty());
}

#[test]
fn af5ee_collision_and_overflow_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut rng = Rng(0xaf5ee);
    let mut coverage = std::collections::BTreeSet::new();
    for case in 0..768 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        let o = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        for _ in 0..case % 5 {
            tasks::spawn(&mut m.ram, t, 3).unwrap();
        }
        if case % 7 == 0 {
            while m.ram.w(0x400b58) < 127 - (case / 7 % 3) as u16 {
                tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            }
        }
        m.ram.set_l(t + 28, 0xaf5ee);
        m.ram.set_w(0x406ee2, [0, 8, 12][case % 3]);
        // The retirement path requires no children at the kill boundary.
        if case % 3 == 2 {
            m.ram.set_w(t + 16, 0);
        }
        let y = [90, 91, 164, 165][case / 17 % 4];
        let x = [0u16, (-305i16) as u16, (-306i16) as u16][case / 5 % 3];
        m.ram.set_w(t + 32, y);
        m.ram.set_w(t + 36, x);
        m.ram.set_b(t + 78, [0, 1, 2, 127, 128, 255][case / 7 % 6]);
        m.ram.set_b(t + 79, (case % 16) as u8);
        // Four-word animation cycle before a zero word.
        m.ram.set_l(t + 124, 0x9e8b4 + 2 * (case as u32 % 4));
        m.ram.set_w(
            o + 32,
            y.wrapping_add_signed([-5, -4, -3, -2, 0, 2, 3, 4, 5][case / 3 % 9]),
        );
        m.ram.set_w(
            o + 36,
            x.wrapping_add_signed([-4, -3, -2, 0, 2, 3, 4][case / 11 % 7]),
        );
        m.ram.set_w(o + 56, if case % 11 == 0 { 16 } else { 0 });
        m.ram.set_b(o + 55, if case % 13 == 0 { 255 } else { 0 });
        m.ram.set_w(o + 20, if case % 17 == 0 { 16 } else { 0 });
        m.ram.set_b(o + 54, if case % 17 == 0 { 2 } else { 0 });
        m.ram.set_l(o + 116, 0);
        m.ram.set_l(0x406e88, if case % 4 == 0 { 0 } else { o });
        m.ram.set_l(0x406e78, if case % 4 < 2 { o } else { 0 });
        m.ram.set_l(0x406e7c, if case % 4 >= 2 { o } else { 0 });
        m.ram
            .set_w(0x406eee, [0, 0x3fff, 0x4000, 0xffff][case / 9 % 4]);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        if case % 8 != 0 {
            m.residue.d[4] = y as u32;
            m.residue.d[5] = x as u32;
        }
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        m.ram.set_l(regs.sp, ncv2_oracle::SENTINEL);
        let mut board = ncv2_oracle::Board::new(&roms.maincpu);
        board.ram.copy_from_slice(m.ram.image());
        board.vdp = m.vdp.clone();
        board.eeprom.copy_from_slice(&m.eeprom[..]);
        board.trace_pcs = true;
        let out = board.run_until(0xaf5ee, regs, &[0x8426a]).unwrap();
        pacman_arrangement::high_region::collide(&mut m, &p, t);
        let diffs = machine_differences(&m, &ncv2_testkit::machine_from_board(&board), 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        let wrong = m
            .residue
            .differing(&ncv2_testkit::residue_of(&out.registers), &mask);
        assert!(
            wrong.is_empty(),
            "case {case}: residue {wrong:x?}, native {:x?} oracle {:x?}",
            m.residue.d,
            out.registers.d
        );
        assert_eq!(
            m.halt,
            out.stopped_at
                .map(|address| ncv2_core::system::Halt::CpuFault { address })
        );
        coverage.extend(board.visited);
    }
    if let Some(path) = std::env::var_os("NCV2_HIGH_COVERAGE") {
        std::fs::write(
            path,
            coverage
                .iter()
                .map(|pc| format!("{pc:x}\n"))
                .collect::<String>(),
        )
        .unwrap();
    }
}

#[test]
fn ending_follow_and_flight_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb8e44);
    let mut coverage = std::collections::BTreeSet::new();
    for case in 0..480 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        tasks::spawn(&mut m.ram, parent, 3).unwrap();
        let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
        m.ram.set_w(0x406ee2, [0, 8, 12][case % 3]);
        m.ram
            .set_w(parent + 56, if case % 7 == 0 { 22883 } else { 0 });
        m.ram.set_w(parent + 46, 64 + (case / 3 % 20) as u16);
        m.ram.set_w(t + 20, (case / 5 % 4 * 4) as u16);
        m.ram.set_w(
            t + 32,
            [-49i16, -48, -47, 303, 304, 305, 128][case / 11 % 7] as u16,
        );
        m.ram.set_w(
            t + 36,
            [-369i16, -368, -367, -353, -352, -351, 47, 48, 49][case / 13 % 9] as u16,
        );
        m.ram.set_w(t + 60, [0, 1, 0x8000, 0xffff][case / 17 % 4]);
        m.ram.set_w(t + 62, [0, 1, 0x8000, 0xffff][case / 19 % 4]);
        m.ram.set_w(t + 46, 0);
        m.ram.set_b(t + 90, (case / 7 % 4) as u8);
        m.ram.set_b(t + 91, [0, 1, 2, 127, 128, 255][case / 23 % 6]);
        m.ram.set_b(t + 54, (case / 29 % 2) as u8);
        m.ram
            .set_w(0x406fc8, if case % 2 == 0 { 0x9999 } else { 0 });
        m.ram
            .set_w(0x407a48, [0, 1, 10, 100, 0x7fff, 0xffff][case / 31 % 6]);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let entry = if case < 400 { 0xb8e44 } else { 0xb8df6 };
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        if std::env::var_os("NCV2_HIGH_COVERAGE").is_some() {
            let mut board = ncv2_oracle::Board::new(&roms.maincpu);
            board.ram.copy_from_slice(m.ram.image());
            board.trace_pcs = true;
            board.call(entry, regs).unwrap();
            coverage.extend(board.visited);
        }
        let expected = oracle.simulate(&m, entry, regs);
        if entry == 0xb8e44 {
            pacman_arrangement::ending_objects::follow(&mut m, &p, t);
        } else {
            pacman_arrangement::ending_objects::fly(&mut m, &p, t);
        }
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        let wrong = m
            .residue
            .differing(&ncv2_testkit::residue_of(&expected.registers), &mask);
        assert!(wrong.is_empty(), "case {case}: {wrong:x?}");
    }
    if let Some(path) = std::env::var_os("NCV2_HIGH_COVERAGE") {
        std::fs::write(
            path,
            coverage
                .iter()
                .map(|pc| format!("{pc:x}\n"))
                .collect::<String>(),
        )
        .unwrap();
    }
}

#[test]
fn tile_block_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb3994);
    for case in 0..96 {
        let t = 0x401000;
        let mut m = random_machine(&mut rng, 0);
        m.ram
            .set_w(t + 74, [0, 1, 2, 0x7fff, 0x8000, 0xffff][case % 6]);
        m.ram.set_w(t + 46, (case / 6 % 4 * 2) as u16);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.a[5] = t;
        trace_high(&roms, &m, 0xb3994, regs);
        let expected = oracle.simulate(&m, 0xb3994, regs);
        pacman_arrangement::high_region::tiles(&mut m, &p, t);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        for r in 1..8 {
            assert_eq!(m.residue.d[r], expected.registers.d[r], "case {case} D{r}");
        }
    }
}

#[test]
fn high_wobble_and_expiry_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb2d60);
    for case in 0..384 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram
            .set_w(t + 20, [0, 4, 8, 12, 16, 32, 36, 40, 44][case % 9]);
        m.ram
            .set_w(t + 74, [0, 1, 2, 127, 0x7fff, 0x8000, 0xffff][case / 3 % 7]);
        m.ram.set_w(t + 58, 256);
        m.ram.set_l(0x406b62, 0x407000);
        m.ram.set_w(0x406ee2, [0, 8, 12][case / 7 % 3]);
        m.ram
            .set_w(0x406f40, [0, 1, 0x7fff, 0x8000, 0xffff][case / 11 % 5]);
        m.ram.set_w(0x406f94, (case / 13 % 2) as u16);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let entry = if case % 2 == 0 { 0xb2d60 } else { 0xb2ddc };
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        trace_high(&roms, &m, entry, regs);
        let expected = oracle.simulate(&m, entry, regs);
        if entry == 0xb2d60 {
            pacman_arrangement::high_region::wobble(&mut m, &p, t);
        } else {
            pacman_arrangement::high_region::expire(&mut m, &p, t);
        }
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        let wrong = m
            .residue
            .differing(&ncv2_testkit::residue_of(&expected.registers), &mask);
        assert!(
            wrong.is_empty(),
            "case {case}: {wrong:x?}, native {:x?} oracle {:x?}",
            m.residue.d,
            expected.registers.d
        );
    }
}

fn trace_high(
    roms: &ncv2_rom::RomSet,
    m: &ncv2_core::system::Machine,
    entry: u32,
    regs: Registers,
) {
    if let Some(path) = std::env::var_os("NCV2_HIGH_COVERAGE") {
        use std::io::Write;
        let mut board = ncv2_oracle::Board::new(&roms.maincpu);
        board.ram.copy_from_slice(m.ram.image());
        board.vdp = m.vdp.clone();
        board.eeprom.copy_from_slice(&m.eeprom[..]);
        board.trace_pcs = true;
        board.call(entry, regs).unwrap();
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        for pc in board.visited {
            writeln!(f, "{pc:x}").unwrap();
        }
    }
}

#[test]
fn collision_animation_family_matches_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xaf58a);
    for case in 0..192 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_b(t + 78, [0, 1, 2, 127, 128, 255][case % 6]);
        m.ram.set_b(t + 79, (case / 6 % 16) as u8);
        m.ram.set_l(t + 124, 0x9e8b4 + 2 * (case as u32 / 5 % 4));
        m.ram.set_b(0x406eea, (case / 7 % 2) as u8);
        m.ram
            .set_w(t + 74, [0, 1, 2, 0x7fff, 0x8000, 0xffff][case / 11 % 6]);
        m.ram.set_w(
            0x406eee,
            [0, 0x3fff, 0x4000, 0x7fff, 0x8000, 0xffff][case / 13 % 6],
        );
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let (entry, run): (u32, pacman_arrangement::Handler) = match case / 16 % 3 {
            0 => (0xaf576, pacman_arrangement::high_region::animation_start),
            1 => (0xaf58a, pacman_arrangement::high_region::animation_wait),
            _ => (0xaf900, pacman_arrangement::high_region::collision_effect),
        };
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        trace_high(&roms, &m, entry, regs);
        let expected = oracle.simulate(&m, entry, regs);
        run(&mut m, &p, t);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        for r in 1..8 {
            assert_eq!(m.residue.d[r], expected.registers.d[r], "case {case} D{r}");
        }
    }
}

#[test]
fn ending_palette_matches_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb9450);
    for case in 0..192 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_w(0x406ee2, [0, 4, 8, 12][case % 4]);
        m.ram
            .set_w(0x406fc8, if case / 4 % 2 == 0 { 0x9999 } else { 0 });
        m.ram.set_b(t + 74, (case / 3 % 2) as u8);
        m.ram
            .set_b(t + 78, [128, 129, 130, 239, 240, 241][case / 5 % 6]);
        m.ram.set_b(t + 79, if case / 7 % 2 == 0 { 1 } else { 255 });
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let (entry, run): (u32, pacman_arrangement::Handler) = if case % 3 == 0 {
            (0xb9450, pacman_arrangement::ending_objects::palette_cycle)
        } else {
            (0xb94bc, pacman_arrangement::ending_objects::palette_pulse)
        };
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        trace_high(&roms, &m, entry, regs);
        let expected = oracle.simulate(&m, entry, regs);
        run(&mut m, &p, t);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        for r in 1..8 {
            assert_eq!(m.residue.d[r], expected.registers.d[r], "case {case} D{r}");
        }
    }
}

#[test]
fn timed_palette_and_particles_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb2908);
    for case in 0..384 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram
            .set_b(t + 78, [0, 1, 2, 10, 11, 127, 128, 255][case % 8]);
        m.ram
            .set_w(t + 36, [0, 1, 6, 7, 0x8000, 0x7fff][case / 13 % 6]);
        m.ram.set_w(t + 68, 0);
        m.ram.set_w(t + 74, (case / 3 % 4) as u16);
        m.ram
            .set_w(0x406eee, [0, 63, 64, 127, 128, 0xffff][case / 5 % 6]);
        m.ram.set_w(
            0x406f40,
            [0, 1, 2, 90, 91, 92, 0x8000, 0xffff][case / 7 % 8],
        );
        m.ram.set_l(0x406b62, 0x407000);
        for i in 0..6 {
            m.ram.set_b(0x407002 + i, ((i + case as u32) % 16) as u8);
        }
        let (entry, run): (u32, pacman_arrangement::Handler) = match case / 11 % 4 {
            0 => (0xb2806, pacman_arrangement::high_region::particle),
            1 => (0xb287c, pacman_arrangement::high_region::approach),
            2 => (0xb28c2, pacman_arrangement::high_region::approach_animation),
            _ => (0xb2908, pacman_arrangement::high_region::timed_palette),
        };
        let ptr = if entry == 0xb28c2 {
            0xb2a2d + (case / 3 % 23) as u32 * 3
        } else {
            0xb2a1e + (case / 3 % 8) as u32 * 2
        };
        m.ram.set_l(t + 120, ptr);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        trace_high(&roms, &m, entry, regs);
        let expected = oracle.simulate(&m, entry, regs);
        run(&mut m, &p, t);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        let wrong = m
            .residue
            .differing(&ncv2_testkit::residue_of(&expected.registers), &mask);
        assert!(wrong.is_empty(), "case {case}: {wrong:x?}");
    }
}

#[test]
fn scroll_ports_and_sprite_sequence_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb6392);
    let end = (0..80).find(|i| p.b(0xb516c + i) == 0).unwrap();
    for case in 0..96 {
        let t = 0x401000;
        let mut m = random_machine(&mut rng, 0);
        m.ram
            .set_w(t + 78, [0, 1, 2, 0x7fff, 0x8000, 0xffff][case % 6]);
        m.ram.set_w(
            t + 74,
            if case == 0 {
                end as u16
            } else {
                (case as u32 / 6 % (end + 1)) as u16
            },
        );
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let (entry, run): (u32, pacman_arrangement::Handler) = match case / 7 % 3 {
            0 => (0xb519e, pacman_arrangement::high_region::sprite_sequence),
            1 => (0xb6392, pacman_arrangement::high_region::scroll_fill),
            _ => (0xb63fc, pacman_arrangement::high_region::scroll_fill_keep),
        };
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.a[5] = t;
        trace_high(&roms, &m, entry, regs);
        let expected = oracle.simulate(&m, entry, regs);
        run(&mut m, &p, t);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        for r in 1..8 {
            assert_eq!(m.residue.d[r], expected.registers.d[r], "case {case} D{r}");
        }
    }
}

#[test]
fn seeking_ending_objects_match_original() {
    use ncv2_core::system::{PartialTasks, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mask = pacman_arrangement::Game::new(&roms)
        .unwrap()
        .read_anywhere();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb9880);
    for case in 0..384 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let o = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_l(t + 120, o);
        m.ram.set_l(0x406ea0, o);
        m.ram.set_w(o + 56, if case % 2 == 0 { 8 } else { 0 });
        m.ram.set_w(0x406ee2, [0, 8, 12][case % 3]);
        m.ram.set_w(0x407a48, (case / 3 % 3) as u16);
        m.ram.set_b(
            t + 78,
            [0, 127, 128, 129, 142, 143, 240, 255][case / 23 % 8],
        );
        m.ram
            .set_b(0x406b1f, [0, 128, 129, 240, 255][case / 29 % 5]);
        m.ram.set_b(t + 79, [0, 1, 2, 127, 128, 255][case / 5 % 6]);
        m.ram.set_w(
            t + 58,
            [0, 128, 1584, 1663, 1664, 0x7fff, 0x8000, 0xffff][case / 7 % 8],
        );
        m.ram.set_w(
            t + 32,
            m.ram
                .w(o + 32)
                .wrapping_add_signed([-12, -11, -10, -1, 0, 1, 10, 11, 12][case / 11 % 9]),
        );
        m.ram.set_w(
            t + 36,
            m.ram
                .w(o + 36)
                .wrapping_add_signed([-12, -11, -10, -1, 0, 1, 10, 11, 12][case / 13 % 9]),
        );
        if case % 17 == 0 {
            while tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).is_some() {}
        }
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let (entry, run): (u32, pacman_arrangement::Handler) = match case / 19 % 4 {
            0 => (0xb9880, pacman_arrangement::ending_objects::seek),
            1 => (0xb998e, pacman_arrangement::ending_objects::seek_flash),
            2 => (0xb99aa, pacman_arrangement::ending_objects::seek_finish),
            _ => (0xb9a06, pacman_arrangement::ending_objects::fade_step),
        };
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        trace_high(&roms, &m, entry, regs);
        let expected = oracle.simulate(&m, entry, regs);
        run(&mut m, &p, t);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        let wrong = m
            .residue
            .differing(&ncv2_testkit::residue_of(&expected.registers), &mask);
        assert!(wrong.is_empty(), "case {case}: {wrong:x?}");
    }
}

#[test]
fn affine_shrink_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb6048);
    for case in 0..290 {
        let t = 0x401000;
        let mut m = random_machine(&mut rng, 0);
        m.ram.set_w(
            t + 120,
            if case % 144 < 136 {
                (case % 144) as u16
            } else {
                [
                    0x7fff, 0x8000, 0x8001, 0xff00, 0xfffc, 0xfffd, 0xfffe, 0xffff,
                ][case % 144 - 136]
            },
        );
        if case == 289 {
            m.ram.set_w(t + 120, 128);
        }
        m.ram.set_w(0x4004fe, m.ram.w(0x4004fc) ^ 1);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        if case % 2 == 0 {
            m.ram.set_w(0x4004fe, m.ram.w(0x4004fc));
        }
        let entry = if case < 144 { 0xb6048 } else { 0xb60c6 };
        trace_high(&roms, &m, entry, regs);
        let expected = oracle.simulate(&m, entry, regs);
        if entry == 0xb6048 {
            pacman_arrangement::high_region::affine_shrink(&mut m, &p, t);
        } else {
            pacman_arrangement::high_region::affine_spin(&mut m, &p, t);
        }
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        for r in 1..8 {
            assert_eq!(m.residue.d[r], expected.registers.d[r], "case {case} D{r}");
        }
    }
}

#[test]
fn ending_wait_states_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb5446);
    for entry in [0xb5446, 0xb5728, 0xb59da, 0xb5a4e] {
        let mut m = random_machine(&mut rng, 0);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        trace_high(&roms, &m, entry, regs);
        let expected = oracle.simulate(&m, entry, regs);
        pacman_arrangement::high_region::parked(&mut m, &p, 0x401000);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        assert!(machine_differences(&m, &reference, 16).is_empty());
        assert_eq!(m.residue.d, expected.registers.d);
    }
}

#[test]
fn ending_shared_frame_wrap_matches_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb903a);
    for phase in [0, 1] {
        let t = 0x401000;
        let mut m = random_machine(&mut rng, 0);
        m.ram.set_w(t + 46, 108);
        m.ram.set_b(t + 90, phase);
        m.ram.set_b(t + 91, 2);
        m.ram.set_b(t + 54, 0);
        m.ram.set_w(0x406fc8, 0);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        m.residue.d[2] &= 0xffff0000;
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        trace_high(&roms, &m, 0xb903a, regs);
        let expected = oracle.simulate(&m, 0xb903a, regs);
        pacman_arrangement::ending_objects::follow_animation(&mut m, &p, t, 0);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        assert!(machine_differences(&m, &reference, 16).is_empty());
        for r in 1..8 {
            assert_eq!(m.residue.d[r], expected.registers.d[r], "D{r}");
        }
    }
}

#[test]
fn affine_coefficients_match_original() {
    use ncv2_core::system::global;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x2d42);
    // The high-region callers reach zero scale at a cardinal angle, which
    // hides the divisor fallback behind DIVS overflow. Probe the shared
    // service directly at interpolated angles and signed divisors as well.
    for angle in [
        0, 1, 127, 128, 255, 256, 8191, 8192, 16384, 32767, 32768, 65535,
    ] {
        for scale in [0, 1, 0xffff, 0x7fff, 0x8000] {
            let mut m = random_machine(&mut rng, 0);
            m.ram.set_w(global(180), angle);
            m.ram.set_w(global(178), scale);
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            let mut regs = Registers {
                d: m.residue.d,
                ..Registers::default()
            };
            regs.a[6] = 0x400800;
            trace_high(&roms, &m, 0x2d42, regs);
            let expected = oracle.simulate(&m, 0x2d42, regs);
            let (sine, cosine) = pacman_arrangement::round_banner::vector(&p, angle);
            ncv2_core::system::affine::update(&mut m.ram, sine, cosine);
            let mut reference = m.clone();
            reference.ram.image_mut().copy_from_slice(&expected.ram);
            reference.vdp = expected.vdp;
            let diffs = machine_differences(&m, &reference, 16);
            assert!(
                diffs.is_empty(),
                "angle {angle:x} scale {scale:x}: {diffs:?}"
            );
            assert_eq!(m.residue.d, expected.registers.d);
        }
    }
}

#[test]
fn item_pickups_and_original_faults_match() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xb1e84);
    for case in 0..776 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let controller = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        m.ram.set_l(controller + 50, 0);
        m.ram.set_l(controller + 58, 0);
        m.ram.set_l(controller + 64, 0x01000000);
        m.ram.set_w(controller + 78, 3);
        m.ram.set_b(controller + 46, (case % 2) as u8);
        let player = tasks::spawn(&mut m.ram, controller, 3).unwrap();
        let aux = tasks::spawn(&mut m.ram, player, 3).unwrap();
        let g0 = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        let g1 = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_l(t + 28, 0xb1e84);
        m.ram.set_w(t + 32, 100);
        m.ram.set_w(t + 36, (-100i16) as u16);
        m.ram.set_w(t + 44, 1 + (case % 2) as u16);
        m.ram
            .set_w(t + 74, [0, 1, 2, 120, 121, 0x8000, 0xffff][case / 3 % 7]);
        m.ram.set_w(t + 76, [0, 1, 2, 115, 116][case / 5 % 5]);
        m.ram.set_w(t + 124, (case / 7 % 8 * 4) as u16);
        m.ram.set_l(t + 120, if case % 2 == 0 { g0 } else { g1 });
        for (i, g) in [g0, g1].into_iter().enumerate() {
            m.ram.set_w(
                g + 32,
                (100i16 + [-4, -3, -2, 0, 2, 3, 4][(case / 11 + i) % 7]) as u16,
            );
            m.ram.set_w(
                g + 36,
                (-100i16 + [-4, -3, -2, 0, 2, 3, 4][(case / 13 + i) % 7]) as u16,
            );
            m.ram.set_w(g + 20, [0, 4, 8, 12, 16][(case / 17 + i) % 5]);
            m.ram.set_w(g + 44, 1 + i as u16);
            m.ram.set_b(g + 55, if case % 2 == 0 { 255 } else { 0 });
        }
        m.ram.set_l(g0 + 116, g1);
        m.ram.set_l(g1 + 116, 0);
        m.ram.set_l(0x406e88, if case % 4 == 0 { 0 } else { g0 });
        m.ram
            .set_l(0x406e78, if case % 2 == 0 { player } else { 0 });
        m.ram
            .set_l(0x406e7c, if case % 2 == 0 { 0 } else { player });
        m.ram.set_w(
            player + 32,
            (100i16 + [-4, -3, -2, 0, 2, 3, 4][case / 19 % 7]) as u16,
        );
        m.ram.set_w(
            player + 36,
            (-100i16 + [-4, -3, -2, 0, 2, 3, 4][case / 23 % 7]) as u16,
        );
        m.ram.set_b(player + 54, (case % 2) as u8);
        m.ram
            .set_w(player + 92, if case / 5 % 2 == 0 { 12 } else { 0 });
        m.ram.set_l(0x406e80, aux);
        m.ram.set_l(0x406e84, aux);
        m.ram.set_w(0x406ee2, if case % 29 == 0 { 8 } else { 0 });
        m.ram
            .set_w(0x406eec, if case / 2 % 2 == 0 { 257 } else { 0 });
        m.ram
            .set_w(0x406ee4, [0, 2, 3, 4, 5, 6, 7, 8][case / 31 % 8]);
        m.ram.set_w(0x4008b6, if case % 3 == 0 { 1 } else { 0 });
        m.ram.set_l(0x406b62, 0x407000);
        for i in 0..8 {
            m.ram.set_b(0x407000 + i, (i + case as u32 % 8) as u8);
        }
        m.ram.set_w(0x406f74, 128);
        m.ram.set_w(0x406f76, 64);
        m.ram.set_w(0x406f78, 16);
        if case >= 768 {
            let row = case - 768;
            let status = (row / 2 % 2) as u8;
            m.ram.set_w(t + 124, if row < 4 { 8 } else { 24 });
            m.ram.set_w(player + 32, 100);
            m.ram.set_w(player + 36, (-100i16) as u16);
            m.ram.set_b(player + 54, status);
            m.ram.set_b(controller + 46, status);
            m.ram.set_w(player + 92, if row % 2 == 0 { 12 } else { 0 });
            m.ram.set_w(0x406ee2, 0);
            m.ram.set_w(0x406eec, 257);
            m.ram.set_w(0x4008b6, 0);
            m.ram.set_l(0x406e88, g0);
            m.ram.set_l(0x406e78, if status == 0 { player } else { 0 });
            m.ram.set_l(0x406e7c, if status == 0 { 0 } else { player });
        }
        let free = if (772..=774).contains(&case) {
            Some(case - 772)
        } else if case < 768 && case % 3 == 0 {
            Some(case / 3 % 11)
        } else {
            None
        };
        if let Some(free) = free {
            while m.ram.w(0x400b58) < 127 - free as u16 {
                tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).unwrap();
            }
        }
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        m.residue.d[3] = (m.residue.d[3] & 0xffff0000) | [0, 1, 2, 115, 116][case / 37 % 5];
        m.residue.d[4] = (m.residue.d[4] & 0xffff0000) | 101;
        m.residue.d[5] = (m.residue.d[5] & 0xffff0000) | u32::from((-99i16) as u16);
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        m.ram.set_l(regs.sp, ncv2_oracle::SENTINEL);
        let mut board = ncv2_oracle::Board::new(&roms.maincpu);
        board.ram.copy_from_slice(m.ram.image());
        board.vdp = m.vdp.clone();
        board.eeprom.copy_from_slice(&m.eeprom[..]);
        board.trace_pcs = true;
        let out = board.run_until(0xb1e84, regs, &[0x8426a, 0xa6dc0]).unwrap();
        pacman_arrangement::high_items::pickup(&mut m, &p, t);
        let diffs = machine_differences(&m, &ncv2_testkit::machine_from_board(&board), 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        for reg in [1, 3, 4, 5, 7] {
            assert_eq!(m.residue.d[reg], out.registers.d[reg], "case {case} D{reg}");
        }
        assert_eq!(
            m.halt,
            out.stopped_at.map(|address| if address == 0xa6dc0 {
                ncv2_core::system::Halt::DiagnosticLoop { address }
            } else {
                ncv2_core::system::Halt::CpuFault { address }
            })
        );
        if let Some(path) = std::env::var_os("NCV2_HIGH_COVERAGE") {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .unwrap();
            for pc in board.visited {
                writeln!(f, "{pc:x}").unwrap();
            }
        }
    }
}

#[test]
fn shared_sound_parameter_writer_matches_original() {
    let Some(roms) = roms() else { return };
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x14722);
    for index in [0u16, 68, 255, 256, 0x8000, 0xffff] {
        let mut m = random_machine(&mut rng, 0);
        let value = rng.bits() as u16;
        let mut regs = Registers {
            d: std::array::from_fn(|_| rng.bits() as u32),
            ..Registers::default()
        };
        regs.d[0] = (regs.d[0] & 0xffff0000) | u32::from(index);
        regs.d[1] = (regs.d[1] & 0xffff0000) | u32::from(value);
        m.residue.d = regs.d;
        let expected = oracle.simulate(&m, 0x14722, regs);
        ncv2_core::sound::set_parameter(&mut m.ram, index, value);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        assert!(machine_differences(&m, &reference, 16).is_empty());
        assert_eq!(m.residue.d, expected.registers.d);
    }
}

#[test]
fn board_d3_forwarding_matches_original() {
    use ncv2_core::system::{PartialTasks, sprites, tasks};
    let Some(roms) = roms() else { return };
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x13fd6);
    for count in [0, 2] {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        for i in 0..count {
            let o = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
            m.ram.set_l(tasks::vars::OBJECT_LIST + 4 * i, o);
            m.ram.set_w(o + 52, 1);
            m.ram.set_b(o + 49, i as u8);
        }
        m.ram.set_w(tasks::vars::OBJECT_COUNT, count as u16);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.a[6] = 0x400800;
        let expected = oracle.simulate(&m, 0x13fd6, regs);
        sprites::build_with_residue(&mut m);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        assert!(machine_differences(&m, &reference, 16).is_empty());
        assert_eq!(m.residue.d[3], expected.registers.d[3]);
    }

    let mut system = ncv2_core::system::handlers::SystemTasks::new(&roms).unwrap();
    for affine in [0, 1] {
        let mut m = random_machine(&mut rng, 0);
        m.ram.set_w(ncv2_core::system::global(156), affine);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.a[6] = 0x400800;
        let expected = oracle.simulate(&m, 0x271a, regs);
        assert!(system.try_run(&mut m, 0x271a, 0));
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        assert!(machine_differences(&m, &reference, 16).is_empty());
        assert_eq!(m.residue.d[3], expected.registers.d[3]);
    }
}

#[test]
fn root_initialization_d3_matches_original() {
    use ncv2_core::system::{global, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0x85628);
    for case in 0..4 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        m.ram.set_w(global(260), case as u16);
        m.ram.set_w(global(262), 0);
        m.ram.set_w(global(258), 0);
        m.ram.set_w(global(182), (case % 2) as u16);
        if case >= 2 {
            while tasks::spawn(&mut m.ram, tasks::BLOCKS, 1).is_some() {}
        }
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let mut regs = Registers {
            d: m.residue.d,
            ..Registers::default()
        };
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        let expected = oracle.simulate(&m, 0x85628, regs);
        pacman_arrangement::root::init(&mut m, &p, t);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        assert_eq!(m.residue.d[3], expected.registers.d[3], "case {case}");
    }
}

#[test]
fn counter_object_and_original_overflow_match() {
    use ncv2_core::system::{Halt, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xb76c6);
    for case in 0..288 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        // The scheduler always has a following task; kill writes NEXT.prev.
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let parent = tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, parent, 3).unwrap();
        let players: [u32; 2] =
            std::array::from_fn(|_| tasks::spawn(&mut m.ram, parent, 3).unwrap());
        m.ram.set_l(t + 28, 0xb76c6);
        m.ram.set_w(
            t + 36,
            [
                -369i16, -368, -367, -177, -176, -175, -100, -80, -79, 0, 15, 16,
            ][case % 12] as u16,
        );
        m.ram.set_w(t + 38, rng.bits() as u16);
        m.ram.set_w(
            t + 124,
            [-999i16, 0, 1, 2, 100, 32767, -32768][case / 3 % 7] as u16,
        );
        m.ram
            .set_w(t + 126, [0, 1, 30, 250, 32768, 65535][case / 7 % 6]);
        m.ram.set_b(t + 78, [0, 1, 2, 127, 128, 255][case / 5 % 6]);
        m.ram.set_w(0x407a48, [0, 1, 2, 100, 250][case / 2 % 5]);
        m.ram.set_w(0x406fc8, (case % 4 * 4) as u16);
        m.ram.set_w(0x406ee2, [0, 0, 0, 8, 12][case / 11 % 5]);
        m.ram.set_w(0x406eee, rng.bits() as u16);
        m.ram.set_b(0x4008c3, (case % 4) as u8);
        for i in 0..4 {
            m.ram.set_l(
                0x406fcc + 4 * i,
                if case % 3 == 0 { 0 } else { rng.bits() as u32 },
            );
        }
        let stream = match case / 9 % 4 {
            0 => 0,
            1 => 0xb8c20,
            2 => 0xb8c2e,
            _ => 0x408400,
        };
        m.ram.set_l(t + 120, stream);
        m.ram.set_b(0x408400, if case & 1 == 0 { 0 } else { 67 });
        for (i, player) in players.into_iter().enumerate() {
            m.ram.set_l(
                0x406e78 + 4 * i as u32,
                if case % 13 == 0 { 0 } else { player },
            );
            m.ram
                .set_w(player + 32, [92, 93, 94, 153, 154, 155][(case + i) % 6]);
            m.ram.set_w(
                player + 36,
                [-97i16, -96, -95, -81, -80, -79][(case / 6 + i) % 6] as u16,
            );
            m.ram
                .set_b(player + 55, [0, 1, 2, 127, 128, 255][(case / 7 + i) % 6]);
            m.ram
                .set_w(player + 96, [0, 1, 32768, 65535][(case / 17 + i) % 4]);
            m.ram.set_l(player + 28, 0x90b4e);
            m.ram.set_w(player + 48, 200);
        }
        if case >= 272 {
            m.ram.set_w(0x406ee2, 0);
            m.ram.set_w(0x407a48, 2);
            m.ram.set_w(t + 124, 1);
            while m.ram.w(ncv2_core::system::global(856)) < 127 {
                tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            }
        }
        if (256..272).contains(&case) {
            // Enter the terminal animation with no outstanding markers.
            m.ram.set_w(0x406ee2, 0);
            m.ram.set_w(t + 124, (-999i16) as u16);
            m.ram.set_b(t + 78, 1);
            m.ram.set_l(t + 120, 0xb8c2e);
            for i in 0..4 {
                m.ram.set_l(0x406fcc + 4 * i, 0);
            }
        }
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let mut regs = Registers {
            d: m.residue.d,
            ..Default::default()
        };
        regs.a[5] = t;
        regs.a[6] = 0x400800;
        regs.d[0] = t;
        m.ram.set_l(regs.sp, ncv2_oracle::SENTINEL);
        let mut board = ncv2_oracle::Board::new(&roms.maincpu);
        board.ram.copy_from_slice(m.ram.image());
        board.vdp = m.vdp.clone();
        board.eeprom.copy_from_slice(&m.eeprom[..]);
        board.trace_pcs = std::env::var_os("NCV2_HIGH_COVERAGE").is_some();
        let out = board
            .run_until(0xb76c6, regs, &[0x8426a])
            .unwrap_or_else(|error| panic!("counter case {case}: {error:?}"));
        assert!(
            out.faults.is_empty(),
            "counter faults {case}: {:?}",
            out.faults
        );
        pacman_arrangement::ending_objects::counter_object(&mut m, &p, t);
        let diffs = machine_differences(&m, &ncv2_testkit::machine_from_board(&board), 16);
        assert!(diffs.is_empty(), "counter case {case}: {diffs:?}");
        for reg in [1, 3, 4, 5, 7] {
            assert_eq!(m.residue.d[reg], out.registers.d[reg], "case {case} D{reg}");
        }
        assert_eq!(
            m.halt,
            out.stopped_at.map(|address| Halt::CpuFault { address })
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
#[test]
fn stream_flight_matches_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xb89bc);
    for case in 0..96 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        // The scheduler always has a following task; kill writes NEXT.prev.
        tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_w(t + 32, 100);
        m.ram
            .set_w(t + 36, [-1i16, 0, 15, 16, 17, 32767][case % 6] as u16);
        m.ram.set_w(t + 38, rng.bits() as u16);
        m.ram.set_w(
            t + 58,
            [-32768i16, -8, -1, 0, 504, 508, 509, 512, 513, 32767][case / 2 % 10] as u16,
        );
        m.ram.set_l(t + 120, 0x408400);
        m.ram.set_w(
            0x408400,
            [2999, 3000, 3001, 4999, 5000, 5001, 32768, 65535][case / 3 % 8],
        );
        m.ram
            .set_w(0x408402, [2047, 2048, 2049, 32768, 65535][case / 5 % 5]);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let mut regs = Registers {
            d: m.residue.d,
            a: [0, 0, 0, 0, 0, t, 0x400800],
            ..Default::default()
        };
        regs.d[0] = t;
        trace_high(&roms, &m, 0xb89bc, regs);
        let expected = OracleTasks::new(&roms).simulate(&m, 0xb89bc, regs);
        pacman_arrangement::ending_objects::stream_flight(&mut m, &p, t);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        assert!(
            machine_differences(&m, &reference, 16).is_empty(),
            "flight {case}"
        );
        for reg in [1, 3, 4, 5, 7] {
            assert_eq!(
                m.residue.d[reg], expected.registers.d[reg],
                "flight {case} D{reg}"
            );
        }
    }
}

#[test]
fn counter_departure_boundaries_match_original() {
    use ncv2_core::system::tasks;
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xb77da);
    for case in 0..96 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_l(t + 28, 0xb77da);
        m.ram.set_w(
            t + 36,
            [-177i16, -176, -175, -174, 0, 32767, -32768][case % 7] as u16,
        );
        m.ram.set_w(t + 38, rng.bits() as u16);
        m.ram.set_w(
            t + 58,
            [0u16, 1, 64, 504, 505, 512, 513, 32767, 32768, 65535][case / 3 % 10],
        );
        m.ram.set_b(0x4008c3, (case % 4) as u8);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        let mut regs = Registers {
            d: m.residue.d,
            a: [0, 0, 0, 0, 0, t, 0x400800],
            ..Default::default()
        };
        regs.d[0] = t;
        trace_high(&roms, &m, 0xb77da, regs);
        let expected = OracleTasks::new(&roms).simulate(&m, 0xb77da, regs);
        pacman_arrangement::ending_objects::counter_departure(&mut m, &p, t);
        let mut reference = m.clone();
        reference.ram.image_mut().copy_from_slice(&expected.ram);
        reference.vdp = expected.vdp;
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "departure {case}: {diffs:?}");
        for reg in [1, 3, 4, 5, 7] {
            assert_eq!(
                m.residue.d[reg], expected.registers.d[reg],
                "departure {case} D{reg}"
            );
        }
    }
}

#[test]
fn target_motion_and_division_boundaries_match() {
    use ncv2_core::system::{Halt, tasks};
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut rng = Rng(0xb2b48);
    for case in 0..288 {
        let mut m = random_machine(&mut rng, 0);
        tasks::init(&mut m.ram);
        let t = tasks::spawn(&mut m.ram, tasks::BLOCKS, 3).unwrap();
        m.ram.set_l(t + 28, 0xb2b48);
        m.ram.set_w(t + 32, 100);
        m.ram.set_w(t + 34, rng.bits() as u16);
        m.ram.set_w(t + 36, (-120i16) as u16);
        m.ram.set_w(t + 38, rng.bits() as u16);
        let angle = [0, 1, 0x3fff, 0x4000, 0x7fff, 0x8000, 0xbfff, 0xc000, 0xffff][case % 9];
        let (vy, vx) = pacman_arrangement::round_banner::vector(&p, angle);
        m.ram.set_w(t + 80, vy);
        m.ram.set_w(t + 82, vx);
        m.ram.set_w(
            t + 120,
            [0, 1, 252, 256, 492, 496, 497, 32767, 32768, 65535][case / 9 % 10],
        );
        m.ram.set_w(t + 66, if case % 5 == 0 { 100 } else { 150 });
        m.ram.set_w(
            t + 68,
            if case % 5 == 0 {
                (-120i16) as u16
            } else {
                (-160i16) as u16
            },
        );
        m.ram.set_w(t + 112, (case % 2) as u16);
        m.ram.set_w(
            t + 108,
            [0, 100, (-120i16) as u16, 32768, 65535][case / 4 % 5],
        );
        m.ram.set_w(
            t + 110,
            [1, 2, 3, 7, 128, 32767, 32768, 65535][case / 7 % 8],
        );
        m.ram.set_w(t + 44, if case % 2 == 0 { 1 } else { 2 });
        m.ram.set_w(t + 20, ((case / 3 % 8) * 4) as u16);
        m.ram.set_w(0x406e66, (case % 4) as u16);
        let zero_divisor = case >= 280;
        if zero_divisor {
            m.ram.set_w(t + 110, 0);
            m.ram.set_w(t + 120, 0);
            m.ram.set_w(t + 66, 200);
            m.ram.set_w(t + 68, 200);
        }
        if (264..280).contains(&case) {
            // Force the balanced allocation-overflow return after interpolation.
            m.ram.set_w(t + 20, 0);
            m.ram.set_w(0x406e66, 0);
            while m.ram.w(ncv2_core::system::global(856)) < 127 {
                tasks::spawn(&mut m.ram, tasks::BLOCKS, 2).unwrap();
            }
        }
        if (252..264).contains(&case) {
            // Exact edge of the wrapping [-5, 4] arrival interval.
            m.ram.set_w(t + 120, 0);
            m.ram.set_w(
                t + 66,
                100u16.wrapping_sub(
                    [(-6i16) as u16, (-5i16) as u16, (-4i16) as u16, 3, 4, 5][case % 6],
                ),
            );
            m.ram.set_w(t + 68, (-120i16) as u16);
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
        let stop = if zero_divisor {
            &[0xb2bd4][..]
        } else {
            &[][..]
        };
        let out = board.run_until(0xb2b48, regs, stop).unwrap();
        assert!(out.faults.is_empty(), "case {case}: {:?}", out.faults);
        pacman_arrangement::high_region::target_motion(&mut m, &p, t);
        let diffs = machine_differences(&m, &ncv2_testkit::machine_from_board(&board), 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        for reg in 1..8 {
            assert_eq!(m.residue.d[reg], out.registers.d[reg], "case {case} D{reg}");
        }
        assert_eq!(
            m.halt,
            zero_divisor.then_some(Halt::CpuFault { address: 0xb2bd4 })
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

#[test]
fn raster_scroll_and_wait_match_original() {
    let Some(roms) = roms() else { return };
    let p = Program::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb3886);
    for case in 0..48 {
        for (entry, native) in [
            (
                0xb3886,
                pacman_arrangement::high_region::raster_scroll as pacman_arrangement::Handler,
            ),
            (0xb38f8, pacman_arrangement::high_region::raster_step),
            (0xb35ce, pacman_arrangement::high_region::scroll_wait),
        ] {
            let mut m = random_machine(&mut rng, 0);
            let t = 0x401000;
            for (i, address) in [0x408064, 0x408068, 0x40806c, 0x408070, 0x408074]
                .into_iter()
                .enumerate()
            {
                let hi = [0u16, 1, 255, 256, 511, 512, 32767, 32768, 65535][(case + i) % 9];
                m.ram.set_l(
                    address,
                    (u32::from(hi) << 16)
                        | u32::from([0u16, 1, 22527, 22528, 32768, 65535][(case / 3 + i) % 6]),
                );
            }
            m.ram
                .set_w(t + 40, [0, 1, 2, 32767, 32768, 65535][case % 6]);
            m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
            let regs = Registers {
                d: m.residue.d,
                a: [0, 0, 0, 0, 0, t, 0x400800],
                ..Default::default()
            };
            trace_high(&roms, &m, entry, regs);
            let expected = oracle.simulate(&m, entry, regs);
            native(&mut m, &p, t);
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

#[test]
fn raster_vblank_hook_matches_original_and_preserves_registers() {
    use ncv2_core::system::{PartialTasks, Tasks};
    let Some(roms) = roms() else { return };
    let mut game = pacman_arrangement::Game::new(&roms).unwrap();
    let mut oracle = OracleTasks::new(&roms);
    let mut rng = Rng(0xb3870);
    for case in 0..24 {
        let entry = [0xb3886, 0xb6392, 0xb63fc][case % 3];
        let mut m = random_machine(&mut rng, 0);
        m.residue.d = std::array::from_fn(|_| rng.bits() as u32);
        m.residue.a = std::array::from_fn(|_| rng.bits() as u32);
        for address in [0x408064, 0x408068, 0x40806c, 0x408070, 0x408074] {
            m.ram.set_l(address, rng.bits() as u32);
        }
        let saved = m.residue;
        oracle.registers.d = m.residue.d;
        oracle.registers.a[..7].copy_from_slice(&m.residue.a);
        oracle.registers.a[6] = 0x400800;
        let mut reference = m.clone();
        oracle.hook(&mut reference, entry);
        assert!(game.try_hook(&mut m, entry));
        let diffs = machine_differences(&m, &reference, 16);
        assert!(diffs.is_empty(), "case {case}: {diffs:?}");
        assert_eq!(m.residue, saved, "case {case}");
    }
}
