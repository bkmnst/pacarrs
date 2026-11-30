//! Optional long idle run: title -> attract demonstration -> title, repeatedly.
use ncv2_core::system::{Complete, Machine, Tasks};
use pacman_arrangement::{Game, PacmanArrangementCore, core_api::input::Controls};
use std::collections::BTreeSet;
struct Seen {
    game: Complete<Game>,
    handlers: BTreeSet<u32>,
}
impl Tasks for Seen {
    fn run(&mut self, m: &mut Machine, h: u32, t: u32) {
        self.handlers.insert(h);
        self.game.run(m, h, t);
    }
    fn hook(&mut self, m: &mut Machine, h: u32) {
        self.game.hook(m, h);
    }
}
#[test]
fn idle_demonstrations_do_not_crash() {
    let Ok(frames) = std::env::var("NCV2_ATTRACT_FRAMES") else {
        return;
    };
    let frames: u64 = frames.parse().unwrap();
    let roms = ncv2_testkit::roms().expect("idle soak requires local ROMs");
    for (demo, ahead) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut core = PacmanArrangementCore::new(&roms, None, Some(true)).unwrap();
        if demo {
            // Collection launch context, before Arrangement INIT. Standalone
            // launches use zero and rotate title/introduction scenes instead.
            core.machine_mut()
                .ram
                .set_w(ncv2_core::system::global(182), 1);
        }
        let mut seen = Seen {
            game: Complete(Game::new(&roms).unwrap()),
            handlers: BTreeSet::new(),
        };
        let mut pictures = vec![0; 288 * 224];
        let mut choices = BTreeSet::new();
        for at in 1..=frames {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let step = core
                    .step_with_tasks(&mut seen, Controls::default(), &roms)
                    .unwrap();
                assert!(step.halt.is_none(), "{:?}", step.halt);
                assert!(step.sound_faults.is_empty(), "{:?}", step.sound_faults);
                drop(core.drain_audio());
                if at % 16 == 0 {
                    core.render_native_with_lookahead(
                        &roms,
                        ncv2_graphics::PixelFormat::Argb8888,
                        &mut pictures,
                        ahead,
                    )
                    .unwrap();
                }
            }));
            assert!(
                result.is_ok(),
                "idle demo={demo} run_ahead={ahead} frame={at}"
            );
            choices.insert(core.machine().ram.b(ncv2_core::system::global(580)) & 1);
        }
        for entry in if demo {
            &[0x87cd0, 0x87d18, 0x87d42, 0x87d80][..]
        } else {
            &[0x858b6][..]
        } {
            assert!(
                seen.handlers.contains(entry),
                "demo handler {entry:x} never ran"
            );
        }
        if demo {
            assert_eq!(choices.len(), 2, "both ROM input scripts must run");
        }
        eprintln!(
            "idle demo={demo} run_ahead={ahead}: {frames} frames, {} handlers",
            seen.handlers.len()
        );
    }
}
