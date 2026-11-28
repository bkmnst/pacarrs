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
