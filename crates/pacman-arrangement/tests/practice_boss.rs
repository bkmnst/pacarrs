//! ROM-backed boss-practice initialization checks.
use ncv2_core::system::{Complete, Machine, Tasks};
use ncv2_testkit::{OracleTasks, machine_differences};
use pacman_arrangement::{
    Game, PacmanArrangementCore,
    core_api::input::Controls,
    enhancements::{EnhancedTasks, Enhancements},
    program::Program,
};
struct Checked<'a> {
    native: Complete<Game>,
    oracle: OracleTasks<'a>,
    calls: usize,
    entry: Option<(Machine, u32)>,
}
impl Tasks for Checked<'_> {
    fn run(&mut self, m: &mut Machine, h: u32, t: u32) {
        if h == 0xb71c8 && self.entry.is_none() {
            self.entry = Some((m.clone(), t));
        }
        if m.ram.w(0x406ee4) == 23 {
            let mut expected = m.clone();
            self.oracle.registers.d = m.residue.d;
            self.oracle.run_handler(&mut expected, h, t);
            self.native.run(m, h, t);
            let diffs = machine_differences(m, &expected, 12);
            assert!(diffs.is_empty(), "handler {h:x}: {diffs:?}");
            self.calls += 1;
        } else {
            self.native.run(m, h, t);
        }
    }
    fn hook(&mut self, m: &mut Machine, h: u32) {
        self.native.hook(m, h);
    }
}
#[test]
fn boss_practice_initialization_matches_original_handlers() {
    let Some(roms) = ncv2_testkit::roms() else {
        return;
    };
    let program = Program::new(&roms).unwrap();
    let mut core = PacmanArrangementCore::new(&roms, None, None).unwrap();
    let mut tasks = Checked {
        native: Complete(Game::new(&roms).unwrap()),
        oracle: OracleTasks::new(&roms),
        calls: 0,
        entry: None,
    };
    let mut options = Enhancements {
        stage: Some(23),
        skip_intro: true,
        ..Default::default()
    };
    for f in 0..1200 {
        let mut controls = Controls::default();
        if options.stage.is_some() {
            controls.coins = 1;
            if f % 2 == 0 {
                controls.held[0] = 128;
            }
        }
        core.step_with_tasks(
            &mut EnhancedTasks {
                tasks: &mut tasks,
                options: &mut options,
                program: &program,
            },
            controls,
            &roms,
        )
        .unwrap();
    }
    assert!(tasks.calls > 0);
    assert!(tasks.entry.is_some(), "boss did not finish its entrance");
}

fn boss_entry(stage: u16) -> (Machine, u32) {
    let roms = ncv2_testkit::roms().unwrap();
    let program = Program::new(&roms).unwrap();
    let mut core = PacmanArrangementCore::new(&roms, None, None).unwrap();
    let mut tasks = Checked {
        native: Complete(Game::new(&roms).unwrap()),
        oracle: OracleTasks::new(&roms),
        calls: 0,
        entry: None,
    };
    let mut options = Enhancements {
        stage: Some(stage),
        skip_intro: true,
        ..Default::default()
    };
    for f in 0..3000 {
        let mut controls = Controls::default();
        if options.stage.is_some() {
            controls.coins = 1;
            if f % 2 == 0 {
                controls.held[0] = 128;
            }
        }
        if stage == 22
            && core.machine().ram.w(0x406ee4) == 22
            && core.machine().ram.w(0x406ee2) == 0
            && core.machine().ram.b(0x406eea) != 0
        {
            // Complete the preceding maze through its normal completion tasks.
            core.machine_mut().ram.set_w(0x407a48, 0);
        }
        core.step_with_tasks(
            &mut EnhancedTasks {
                tasks: &mut tasks,
                options: &mut options,
                program: &program,
            },
            controls,
            &roms,
        )
        .unwrap();
        if let Some(entry) = tasks.entry {
            return entry;
        }
    }
    panic!("boss never entered from stage {stage}");
}
#[test]
fn boss_practice_palette_matches_previous_round_transition() {
    let Some(roms) = ncv2_testkit::roms() else {
        return;
    };
    let (direct, direct_task) = boss_entry(23);
    let (progression, progression_task) = boss_entry(22);
    let direct_group = direct.ram.b(direct_task + 51);
    let previous_group = progression.ram.b(progression_task + 51);
    assert_eq!(
        direct_group, previous_group,
        "boss palette selected before setup"
    );
    let offset = u32::from(direct_group) * 48;
    for base in [0x406800, 0x409000] {
        let a: Vec<_> = (0..48).map(|i| direct.ram.b(base + offset + i)).collect();
        let b: Vec<_> = (0..48)
            .map(|i| progression.ram.b(base + offset + i))
            .collect();
        assert_eq!(a, b, "palette base {base:x}, group {}", direct_group);
    }
    if let Some(path) = std::env::var_os("NCV2_BOSS_SCREEN") {
        let state = direct.vdp.display_state(direct.gfx_bank);
        let (frame, _) = ncv2_graphics::render_screen(&state, &roms.graphics);
        let mut bytes = format!("P6\n{} {}\n255\n", frame.width, frame.height).into_bytes();
        for pixel in frame.pixels {
            bytes.extend_from_slice(&[(pixel >> 16) as u8, (pixel >> 8) as u8, pixel as u8]);
        }
        std::fs::write(path, bytes).unwrap();
    }
}
