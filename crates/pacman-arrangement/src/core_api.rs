//! Platform-independent frame, video and audio interface.
use ncv2_core::system::{Complete, Halt, Machine, Tasks, frame};
use ncv2_graphics::{PixelFormat, RenderScratch, render_native_into};
use ncv2_input::CabinetInputs;
use ncv2_rom::RomSet;

#[path = "core_input.rs"]
pub mod input;

pub type CoreError = anyhow::Error;

/// Board timing and CPU state after one completed frame.
#[derive(Debug)]
pub struct FrameStep {
    pub pixel_clocks: u64,
    pub halt: Option<Halt>,
    pub sound_faults: Vec<ncv2_audio::driver::SoundFault>,
}

/// Owns board state and reusable video storage, without host services.
#[derive(Debug)]
pub struct PacmanArrangementCore {
    machine: Machine,
    game: Complete<crate::Game>,
    mailbox: input::InputMailbox,
    scratch: RenderScratch,
}

impl PacmanArrangementCore {
    pub fn new(
        roms: &RomSet,
        eeprom: Option<&[u8; 0x800]>,
        free_play: Option<bool>,
    ) -> Result<Self, CoreError> {
        let mut machine = crate::boot::boot_with_sound(roms, eeprom)?;
        if let Some(on) = free_play
            && (machine.eeprom[0x2b] != 0) != on
        {
            let mut saved = *machine.eeprom;
            saved[0x2b] = u8::from(on);
            machine = crate::boot::boot_with_sound(roms, Some(&saved))?;
        }
        machine.set_sound_strict(false);
        Self::from_machine(machine, roms)
    }

    pub fn from_machine(machine: Machine, roms: &RomSet) -> Result<Self, CoreError> {
        Ok(Self {
            game: Complete(crate::Game::new(roms)?),
            machine,
            mailbox: input::InputMailbox::default(),
            scratch: RenderScratch::default(),
        })
    }

    pub fn step(&mut self, inputs: CabinetInputs, roms: &RomSet) -> Result<FrameStep, CoreError> {
        self.mailbox.controls = inputs.into();
        self.machine.exchange_realtime_sound();
        frame::run(&mut self.machine, &mut self.game, &mut self.mailbox)
            .map_err(|error| anyhow::anyhow!("{error:?}"))?;
        crate::boot::resume_attract(&mut self.machine, roms)?;
        self.machine.exchange_realtime_sound();
        Ok(FrameStep {
            pixel_clocks: frame::pixel_clocks(&self.machine),
            halt: self.machine.halt,
            sound_faults: self.machine.take_sound_faults(),
        })
    }

    /// Also accepts an oracle-backed dispatcher for development replays.
    pub fn step_with_tasks(
        &mut self,
        tasks: &mut dyn Tasks,
        controls: input::Controls,
        roms: &RomSet,
    ) -> Result<FrameStep, CoreError> {
        self.mailbox.controls = controls;
        self.machine.exchange_realtime_sound();
        frame::run(&mut self.machine, tasks, &mut self.mailbox)
            .map_err(|error| anyhow::anyhow!("{error:?}"))?;
        crate::boot::resume_attract(&mut self.machine, roms)?;
        self.machine.exchange_realtime_sound();
        Ok(FrameStep {
            pixel_clocks: frame::pixel_clocks(&self.machine),
            halt: self.machine.halt,
            sound_faults: self.machine.take_sound_faults(),
        })
    }

    /// Explicitly opt a live host into device-clocked sound after boot.
    /// Headless/replay callers retain the deterministic default.
    pub fn take_realtime_audio(
        &mut self,
        output_rate: f64,
    ) -> Option<ncv2_audio::realtime::RealtimeEngine> {
        self.machine.take_realtime_audio(output_rate)
    }

    pub fn render_native(&mut self, roms: &RomSet, format: PixelFormat, dst: &mut [u32]) {
        let state = self.machine.vdp.display_state(self.machine.gfx_bank);
        render_native_into(&state, &roms.graphics, &mut self.scratch, format, dst);
    }

    /// Present one future frame using the most recently supplied inputs.
    /// Speculation owns its board, dispatcher and input edges, and has no
    /// connection to either synchronous sound or the live audio callback.
    pub fn render_native_with_lookahead(
        &mut self,
        roms: &RomSet,
        format: PixelFormat,
        dst: &mut [u32],
        run_ahead: bool,
    ) -> Result<(), CoreError> {
        self.render_native_with_policy(roms, format, dst, run_ahead, None)
    }

    /// Host-only optional presentation policy, isolated in a speculative copy.
    pub fn render_native_with_policy(
        &mut self,
        roms: &RomSet,
        format: PixelFormat,
        dst: &mut [u32],
        run_ahead: bool,
        options: Option<&crate::enhancements::Enhancements>,
    ) -> Result<(), CoreError> {
        if !run_ahead || self.machine.halt.is_some() {
            self.render_native(roms, format, dst);
            return Ok(());
        }
        let mut machine = Machine {
            sound: None,
            realtime_sound: None,
            ..self.machine.clone()
        };
        let mut game = Complete(self.game.0.clone());
        let mut mailbox = self.mailbox.clone();
        let mut hidden = false;
        let result = if let Some(options) = options {
            let mut options = options.clone();
            let program = crate::program::Program::new(roms)?;
            let result = frame::run(
                &mut machine,
                &mut crate::enhancements::EnhancedTasks {
                    tasks: &mut game,
                    options: &mut options,
                    program: &program,
                },
                &mut mailbox,
            );
            hidden = options.skip_intro
                && (options.hide_intro
                    || (0..ncv2_core::system::tasks::BLOCK_COUNT).any(|i| {
                        let t = ncv2_core::system::tasks::BLOCKS
                            + i * ncv2_core::system::tasks::BLOCK_SIZE;
                        machine.ram.w(t + 2) != 0
                            && matches!(machine.ram.l(t + 28), 0x3e396 | 0x3e960)
                    }));
            result
        } else {
            frame::run(&mut machine, &mut game, &mut mailbox)
        };
        result.map_err(|error| anyhow::anyhow!("{error:?}"))?;
        if hidden {
            // Keep the last committed picture at a skipped-scene boundary.
            // The speculative board and its sound remain isolated.
            self.render_native(roms, format, dst);
            return Ok(());
        }
        crate::boot::resume_attract(&mut machine, roms)?;
        let state = machine.vdp.display_state(machine.gfx_bank);
        render_native_into(&state, &roms.graphics, &mut self.scratch, format, dst);
        Ok(())
    }

    pub fn drain_audio(&mut self) -> Vec<[i16; 2]> {
        self.machine.drain_audio()
    }
    pub fn eeprom(&self) -> &[u8; 0x800] {
        &self.machine.eeprom
    }
    pub fn machine(&self) -> &Machine {
        &self.machine
    }
    pub fn machine_mut(&mut self) -> &mut Machine {
        &mut self.machine
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ncv2_input::Action;

    #[test]
    fn lookahead_cannot_publish_realtime_sound_commands() {
        let Some(roms) = ncv2_testkit::roms() else {
            return;
        };
        let mut normal = PacmanArrangementCore::new(&roms, None, None).unwrap();
        let mut ahead = PacmanArrangementCore::new(&roms, None, None).unwrap();
        let mut normal_audio = normal.take_realtime_audio(48000.0).unwrap();
        let mut ahead_audio = ahead.take_realtime_audio(48000.0).unwrap();
        let mut pixels = vec![0; 288 * 224];
        let mut expected = [0; 1600];
        let mut actual = [0; 1600];
        for _ in 0..30 {
            normal.step(CabinetInputs::default(), &roms).unwrap();
            ahead.step(CabinetInputs::default(), &roms).unwrap();
            ahead
                .render_native_with_lookahead(&roms, PixelFormat::Argb8888, &mut pixels, true)
                .unwrap();
            normal_audio.fill_interleaved(&mut expected);
            ahead_audio.fill_interleaved(&mut actual);
            assert_eq!(actual, expected);
            assert_eq!(ahead.machine.ram, normal.machine.ram);
        }
    }

    #[test]
    fn lookahead_is_one_frame_and_does_not_change_committed_state() {
        let Some(roms) = ncv2_testkit::roms() else {
            return;
        };
        let mut normal = PacmanArrangementCore::new(&roms, None, None).unwrap();
        let mut ahead = PacmanArrangementCore::new(&roms, None, None).unwrap();
        let mut actual = vec![0; 288 * 224];
        let mut expected = actual.clone();
        let mut changed = false;
        for at in 0..180 {
            let mut inputs = CabinetInputs::default();
            inputs.set(Action::Coin1, (10..13).contains(&at));
            inputs.set(Action::P1Start, (20..23).contains(&at));
            normal.step(inputs, &roms).unwrap();
            ahead.step(inputs, &roms).unwrap();
            let sound = ahead.machine.sound.clone().unwrap();
            ahead
                .render_native_with_lookahead(&roms, PixelFormat::Argb8888, &mut actual, true)
                .unwrap();
            assert!(std::sync::Arc::ptr_eq(
                &sound,
                ahead.machine.sound.as_ref().unwrap()
            ));
            assert_eq!(ahead.machine.ram, normal.machine.ram);
            assert_eq!(ahead.machine.vdp, normal.machine.vdp);
            assert_eq!(ahead.machine.eeprom, normal.machine.eeprom);
            assert_eq!(ahead.machine.residue, normal.machine.residue);
            assert_eq!(ahead.machine.halt, normal.machine.halt);
            assert_eq!(ahead.drain_audio(), normal.drain_audio());
            let mut future =
                PacmanArrangementCore::from_machine(normal.machine.clone(), &roms).unwrap();
            future.machine.sound = None;
            future.mailbox = normal.mailbox.clone();
            future.step(inputs, &roms).unwrap();
            future.render_native(&roms, PixelFormat::Argb8888, &mut expected);
            assert_eq!(actual, expected, "frame {at}");
            normal.render_native(&roms, PixelFormat::Argb8888, &mut expected);
            changed |= actual != expected;
        }
        assert!(
            changed,
            "fixture must distinguish present and future frames"
        );
    }
}
