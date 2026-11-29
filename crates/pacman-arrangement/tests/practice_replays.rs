//! Optional private input replays. No recordings or EEPROM data are embedded.
//! Stages start from clean boots; historical menu timing is not reconstructed.
use ncv2_core::system::Complete;
use pacman_arrangement::{
    Game, PacmanArrangementCore,
    core_api::input::Controls,
    enhancements::{EnhancedTasks, Enhancements},
    program::Program,
};
use std::collections::BTreeMap;
#[test]
fn private_practice_inputs_with_run_ahead() {
    let Some(path) = std::env::var_os("NCV2_PRACTICE_INPUTS") else {
        return;
    };
    let roms = ncv2_testkit::roms().expect("practice replay requires ROMs");
    let image: [u8; 0x800] =
        std::fs::read(std::env::var_os("NCV2_PRACTICE_EEPROM").expect("starting EEPROM"))
            .unwrap()
            .try_into()
            .unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    let mut rows = BTreeMap::new();
    for row in text.lines() {
        let c: Vec<_> = row.split('#').next().unwrap().split_whitespace().collect();
        if c.is_empty() {
            continue;
        }
        rows.insert(
            c[0].parse::<u64>().unwrap(),
            Controls {
                held: [
                    u8::from_str_radix(c[1], 16).unwrap(),
                    u8::from_str_radix(c[2], 16).unwrap(),
                ],
                coins: u8::from_str_radix(c[3], 16).unwrap(),
                service: c.get(4).is_some_and(|v| *v == "1"),
            },
        );
    }
    let frames = *rows.last_key_value().unwrap().0;
    let stages =
        std::env::var("NCV2_PRACTICE_STAGES").unwrap_or_else(|_| "1,3,7,11,15,19,23".into());
    let program = Program::new(&roms).unwrap();
    for stage in stages.split(',').map(|s| s.parse::<u16>().unwrap()) {
        assert!([1, 3, 7, 11, 15, 19, 23].contains(&stage));
        let mut core = PacmanArrangementCore::new(&roms, Some(&image), None).unwrap();
        let mut game = Complete(Game::new(&roms).unwrap());
        let mut options = Enhancements {
            stage: Some(stage),
            skip_intro: true,
            fix_ghost_names: true,
            ..Default::default()
        };
        let mut held = Controls::default();
        let mut pixels = vec![0; 288 * 224];
        for frame in 1..=frames {
            if let Some(row) = rows.get(&frame) {
                held = *row;
            }
            let mut controls = held;
            if options.stage.is_some() {
                controls.coins |= 1;
                if frame % 2 == 1 {
                    controls.held[0] |= 128;
                }
            }
            options.hide_intro = false;
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                core.step_with_tasks(
                    &mut EnhancedTasks {
                        tasks: &mut game,
                        options: &mut options,
                        program: &program,
                    },
                    controls,
                    &roms,
                )
                .unwrap();
                assert!(core.machine().halt.is_none());
                core.render_native_with_policy(
                    &roms,
                    ncv2_graphics::PixelFormat::Argb8888,
                    &mut pixels,
                    true,
                    Some(&options),
                )
                .unwrap();
            }));
            assert!(
                result.is_ok(),
                "stage {stage}, frame {frame}, round {}",
                core.machine().ram.w(0x406ee4)
            );
        }
        eprintln!("stage {stage}: {frames} frames with run-ahead");
    }
}
