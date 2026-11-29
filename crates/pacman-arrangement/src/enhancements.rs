//! Explicit host policies. The ordinary dispatcher never constructs this adapter.
use crate::program::Program;
use ncv2_core::system::{Machine, Tasks};

#[derive(Debug, Default, Clone)]
pub struct Enhancements {
    pub fix_ghost_names: bool,
    pub skip_intro: bool,
    /// Consumed at the first clean round setup after a new game starts.
    pub stage: Option<u16>,
    pub haptic: bool,
    /// Presentation events; never stored in emulated RAM.
    pub hide_intro: bool,
    pub round_ready: bool,
    /// Practice boss creation waits for its own round palettes, not the title palette.
    pub defer_boss: bool,
}

#[allow(missing_debug_implementations)] // The wrapped host dispatcher is opaque.
pub struct EnhancedTasks<'a> {
    pub tasks: &'a mut dyn Tasks,
    pub options: &'a mut Enhancements,
    pub program: &'a Program,
}
impl Tasks for EnhancedTasks<'_> {
    fn run(&mut self, m: &mut Machine, handler: u32, task: u32) {
        if self.options.skip_intro && matches!(handler, 0x3e396 | 0x3e960) {
            self.options.hide_intro = true;
            self.options.round_ready = false;
        }
        if self.options.skip_intro
            && matches!(handler, 0x3e396 | 0x3e960)
            && m.ram.w(task + 54) == 4
        {
            // The scene's normal completion condition; cleanup remains original.
            m.ram.set_w(task + 74, 1);
        }
        if handler == 0x87052
            && m.ram.w(task + 16) == m.ram.w(task + 124)
            && let Some(stage) = self.options.stage.take()
        {
            m.ram.set_w(0x406ee4, stage.wrapping_sub(1));
            self.options.defer_boss = stage == 23;
        }
        // Original boss setup bypasses the ordinary ghost countdown. A direct
        // practice boot has no preceding round's palette-group pointer yet.
        if handler == 0x88384 && self.options.defer_boss {
            if !self.options.round_ready {
                return;
            }
            self.options.defer_boss = false;
        }
        let before = std::array::from_fn::<_, 16, _>(|i| {
            m.ram.w(ncv2_core::system::global(864) + 2 * i as u32)
        });
        if handler == 0x85a8e && self.options.fix_ghost_names {
            crate::attract::start_with_names(m, self.program, task, true);
        } else {
            self.tasks.run(m, handler, task);
        }
        if handler == 0x9e1e4 && m.ram.l(task + 28) == 0x9e79a {
            self.options.round_ready = true;
        }
        for (i, old) in before.into_iter().enumerate() {
            let code = m.ram.w(ncv2_core::system::global(864) + 2 * i as u32);
            if old != code
                && code & 0x4000 != 0
                && matches!(code & 1023, 330 | 340 | 347 | 371 | 375 | 376)
            {
                self.options.haptic = true;
            }
        }
    }
    fn hook(&mut self, m: &mut Machine, hook: u32) {
        self.tasks.hook(m, hook);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ncv2_core::system::{Complete, global};
    #[test]
    fn ghost_names_off_matches_oracle_on_swaps_proper_names() {
        let Some(roms) = ncv2_testkit::roms() else {
            return;
        };
        let p = Program::new(&roms).unwrap();
        let mut core = crate::PacmanArrangementCore::from_machine(
            crate::boot::boot(&roms, None).unwrap(),
            &roms,
        )
        .unwrap();
        let task = (0..500)
            .find_map(|_| {
                use ncv2_core::system::tasks::{BLOCK_COUNT, BLOCK_SIZE, BLOCKS};
                let task = (0..BLOCK_COUNT)
                    .map(|i| BLOCKS + i * BLOCK_SIZE)
                    .find(|&t| core.machine().ram.l(t + 28) == 0x85a8e);
                if task.is_none() {
                    core.step(ncv2_input::CabinetInputs::default(), &roms)
                        .unwrap();
                }
                task
            })
            .expect("reachable ghost introduction");
        let initial = core.machine().clone();
        let mut options = Enhancements::default();
        let mut tasks = Complete(crate::Game::new(&roms).unwrap());
        let diffs = ncv2_testkit::compare_routine(&roms, &initial, 0x85a8e, task, |m| {
            EnhancedTasks {
                tasks: &mut tasks,
                options: &mut options,
                program: &p,
            }
            .run(m, 0x85a8e, task);
        });
        assert!(diffs.is_empty(), "{diffs:?}");
        let mut original = initial.clone();
        tasks.run(&mut original, 0x85a8e, task);
        let mut fixed = initial;
        options.fix_ghost_names = true;
        EnhancedTasks {
            tasks: &mut tasks,
            options: &mut options,
            program: &p,
        }
        .run(&mut fixed, 0x85a8e, task);
        assert_eq!(fixed.ram, original.ram);
        assert_ne!(fixed.vdp.name_table, original.vdp.name_table);
        // Patch the original's proper-name cells with the other ROM label.
        for (source, x, y) in [(0x8651e + 13, 14, 89 - 14), (0x86440 + 14, 20, 89 - 13)] {
            crate::vdp::set(&mut original, 1, x);
            crate::vdp::set(&mut original, 0, y);
            crate::vdp::write_tiles_up(
                &mut original,
                (source..)
                    .map(|a| p.b(a))
                    .take_while(|&b| b != crate::vdp::END),
            );
        }
        // The shorter Clyde label leaves its old closing quote one cell later.
        crate::vdp::set(&mut original, 1, 20);
        crate::vdp::set(&mut original, 0, 69);
        original.vdp.write(0, 255);
        let differences: Vec<_> = fixed
            .vdp
            .name_table
            .iter()
            .zip(original.vdp.name_table)
            .enumerate()
            .filter(|(_, (a, b))| **a != *b)
            .collect();
        assert!(differences.is_empty(), "{differences:?}");
    }
    #[test]
    fn skip_intro_takes_original_completion_path() {
        let Some(roms) = ncv2_testkit::roms() else {
            return;
        };
        let p = Program::new(&roms).unwrap();
        for handler in [0x3e396, 0x3e960] {
            let mut m = crate::boot::boot(&roms, None).unwrap();
            let t = ncv2_core::system::tasks::BLOCKS;
            m.ram.set_w(t + 54, 4);
            m.ram.set_w(global(214), 1);
            let mut tasks = Complete(crate::Game::new(&roms).unwrap());
            let mut off = m.clone();
            EnhancedTasks {
                tasks: &mut tasks,
                options: &mut Enhancements::default(),
                program: &p,
            }
            .run(&mut off, handler, t);
            assert_eq!(off.ram.w(t + 54), 4);
            let mut expected = m.clone();
            expected.ram.set_w(t + 74, 1);
            tasks.run(&mut expected, handler, t);
            let mut options = Enhancements {
                skip_intro: true,
                ..Default::default()
            };
            EnhancedTasks {
                tasks: &mut tasks,
                options: &mut options,
                program: &p,
            }
            .run(&mut m, handler, t);
            assert_eq!(m.ram, expected.ram);
            assert_eq!(m.vdp, expected.vdp);
            assert_eq!(m.ram.w(t + 54), 5);
        }
    }
}
