//! Pac-Man Arrangement, reimplemented natively from the Namco Classic
//! Collection Vol. 2 program.
//!
//! The game runs on the collection's system layer (`ncv2_core::system`):
//! it is a set of cooperative task handlers, identified by the address of
//! the original routine each one replaces.  [`Game`] implements the handlers
//! reconstructed so far; see `docs/games/pacman-arrangement.md` for the map
//! of the original code and the reconstruction status.

pub mod attract;
pub mod background_objects;
pub mod bonus_object;
pub mod boot;
pub mod continue_sprites;
pub mod effect_animation;
pub mod ending;
pub mod ending_cleanup;
pub mod ending_controller;
pub mod ending_motion;
pub mod ending_objects;
pub mod ending_trajectories;
pub mod ghost_combine;
pub mod ghost_entry;
pub mod ghost_sprite;
pub mod ghost_state;
pub mod high_arcs;
pub mod high_awards;
pub mod high_chase;
pub mod high_counter;
pub mod high_ending_script;
pub mod high_items;
pub mod high_region;
pub mod high_results;
pub mod high_return;
pub mod high_scenes;
pub mod high_strips;
pub mod high_transitions;
pub mod instructions;
pub mod intermission;
pub mod intermission_effects;
pub mod item_overlay;
pub mod map_animation;
pub mod mirror_animation;
pub mod name_entry;
pub mod object_motion;
pub mod palette;
pub mod palette_transition;
pub mod player_continue;
pub mod player_disappearance;
pub mod player_effects;
pub mod player_movement;
pub mod player_overlay;
pub mod player_restart;
pub mod player_score;
pub mod player_start;
pub mod player_transition;
pub mod player_turn;
pub mod program;
pub mod root;
pub mod round_animation;
pub mod round_banner;
pub mod round_finish;
pub mod round_items;
pub mod round_palette;
pub mod round_setup;
pub mod round_start;
pub mod round_tick;
pub mod round_video;
pub mod scene_sprites;
pub mod start_prompts;
pub mod task;
pub mod transformation;
pub mod vdp;
pub mod versus;
pub use boot::boot;

use ncv2_core::program::DataError;
use ncv2_core::system::handlers::SystemTasks;
use ncv2_core::system::{Machine, PartialTasks, Residue};
use ncv2_rom::RomSet;

use program::Program;

/// A native task handler: runs one step of the task block at the given
/// address, like the original routine it replaces.
pub type Handler = fn(&mut Machine, &Program, u32);

/// A reconstructed task handler.
#[derive(Debug, Clone, Copy)]
pub struct Native {
    /// Address of the original routine (the value in the task's handler
    /// field).
    pub address: u32,
    pub run: Handler,
    /// Bits of inherited registers the original reads (see
    /// [`ncv2_core::system::Residue`]); usually [`Residue::NONE`].
    pub inherited: Residue,
}

impl Native {
    /// A handler that reads no inherited registers.
    pub const fn new(address: u32, run: Handler) -> Native {
        Native {
            address,
            run,
            inherited: Residue::NONE,
        }
    }
}

/// Every module's handlers.  Each module lists its own in a `HANDLERS`
/// constant.
const MODULES: &[&[Native]] = &[
    root::HANDLERS,
    name_entry::HANDLERS,
    ending_objects::HANDLERS,
    high_region::HANDLERS,
    high_results::HANDLERS,
    high_return::HANDLERS,
    high_scenes::HANDLERS,
    high_strips::HANDLERS,
    high_transitions::HANDLERS,
    high_items::HANDLERS,
    high_ending_script::HANDLERS,
    high_chase::HANDLERS,
    high_awards::HANDLERS,
    high_arcs::HANDLERS,
    high_counter::HANDLERS,
    background_objects::HANDLERS,
    ending_controller::HANDLERS,
    player_restart::HANDLERS,
    round_finish::HANDLERS,
    mirror_animation::HANDLERS,
    ending_cleanup::HANDLERS,
    player_transition::HANDLERS,
    effect_animation::HANDLERS,
    ending_motion::HANDLERS,
    round_palette::HANDLERS,
    map_animation::HANDLERS,
    bonus_object::HANDLERS,
    scene_sprites::HANDLERS,
    versus::HANDLERS,
    versus::actor::HANDLERS,
    attract::HANDLERS,
    continue_sprites::HANDLERS,
    intermission::HANDLERS,
    instructions::HANDLERS,
    intermission_effects::HANDLERS,
    round_tick::HANDLERS,
    round_animation::HANDLERS,
    item_overlay::HANDLERS,
    player_disappearance::HANDLERS,
    player_continue::HANDLERS,
    ending::HANDLERS,
    ending_trajectories::HANDLERS,
    ghost_combine::HANDLERS,
    ghost_entry::HANDLERS,
    ghost_state::HANDLERS,
    player_score::HANDLERS,
    player_overlay::HANDLERS,
    player_movement::HANDLERS,
    player_start::HANDLERS,
    player_turn::HANDLERS,
    round_start::HANDLERS,
    round_setup::HANDLERS,
    round_banner::HANDLERS,
    palette::HANDLERS,
    object_motion::HANDLERS,
    palette_transition::HANDLERS,
    start_prompts::HANDLERS,
    transformation::HANDLERS,
];

/// The native task handlers.
#[derive(Debug, Clone)]
pub struct Game {
    system: SystemTasks,
    program: Program,
    handlers: Box<[(u32, Native)]>,
}

impl Game {
    /// Game data from the user's ROM set (checked against the analysed
    /// program revision).
    pub fn new(roms: &RomSet) -> Result<Game, DataError> {
        let mut handlers: Vec<_> = MODULES
            .iter()
            .copied()
            .flatten()
            .map(|native| (native.address, *native))
            .collect();
        handlers.sort_unstable_by_key(|&(address, _)| address);
        for pair in handlers.windows(2) {
            assert_ne!(
                pair[0].0, pair[1].0,
                "handler {:#x} listed twice",
                pair[0].0
            );
        }
        Ok(Game {
            system: SystemTasks::new(roms)?,
            program: Program::new(roms)?,
            handlers: handlers.into_boxed_slice(),
        })
    }

    fn lookup(&self, handler: u32) -> Option<&Native> {
        self.handlers
            .binary_search_by_key(&handler, |&(address, _)| address)
            .ok()
            .map(|index| &self.handlers[index].1)
    }

    /// Addresses of the handlers reconstructed natively.
    pub fn native_handlers(&self) -> impl Iterator<Item = u32> + '_ {
        self.handlers.iter().map(|&(address, _)| address)
    }
}

/// Retain full D1 forwarding checks across native ghost and palette handlers.
/// Conservatively retain the full register, including upper bits propagated
/// through the ghost paths to later readers.
const ORACLE_READERS: Residue = Residue {
    d: [0, u32::MAX, 0, 0, 0, 0, 0, 0],
    a: [0; 7],
};

impl PartialTasks for Game {
    fn read_anywhere(&self) -> Residue {
        let mut mask = ORACLE_READERS;
        for native in self.handlers.iter().map(|(_, native)| native) {
            for (dst, src) in mask.d.iter_mut().zip(native.inherited.d) {
                *dst |= src;
            }
            for (dst, src) in mask.a.iter_mut().zip(native.inherited.a) {
                *dst |= src;
            }
        }
        mask
    }

    fn try_run(&mut self, machine: &mut Machine, handler: u32, task: u32) -> bool {
        match self.lookup(handler) {
            Some(native) => {
                (native.run)(machine, &self.program, task);
                true
            }
            None => self.system.try_run(machine, handler, task),
        }
    }

    fn try_hook(&mut self, machine: &mut Machine, hook: u32) -> bool {
        high_region::try_hook(machine, &self.program, hook) || self.system.try_hook(machine, hook)
    }

    fn inherited(&self, handler: u32) -> Residue {
        self.lookup(handler)
            .map_or(Residue::NONE, |native| native.inherited)
    }
}

pub mod core_api;
pub use core_api::{CoreError, FrameStep, PacmanArrangementCore};

pub mod enhancements;
