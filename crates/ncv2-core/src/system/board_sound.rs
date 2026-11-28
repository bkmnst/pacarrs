//! Native sound state owned by the board, separate from its memory image.

#[derive(Debug, Clone)]
pub struct BoardSound {
    driver: ncv2_audio::driver::SoundDriver<'static>,
    cycle: u64,
    frame_cycle: u64,
    remainder: u64,
    strict: bool,
}

impl super::Machine {
    /// Opt in after finish_sound_boot. Move the booted driver and its timer
    /// phase to the audio device; the synchronous functions below are unchanged.
    pub fn take_realtime_audio(
        &mut self,
        output_rate: f64,
    ) -> Option<ncv2_audio::realtime::RealtimeEngine> {
        let sound = self.sound.take()?;
        let sound = std::sync::Arc::unwrap_or_clone(sound);
        let (engine, control) = ncv2_audio::realtime::RealtimeEngine::from_booted(
            sound.driver,
            self.ram.image(),
            sound.cycle,
            output_rate,
        );
        self.realtime_sound = Some(control);
        Some(engine)
    }

    /// Exchange only the sound register region, never H8-private RAM.
    pub fn exchange_realtime_sound(&mut self) {
        if let Some(control) = &mut self.realtime_sound {
            control.exchange(self.ram.image_mut());
        }
    }

    /// Release the H8 model, lending it the actual dual-port RAM at startup.
    pub fn enable_sound(&mut self, rom: &ncv2_rom::RomSet) {
        let driver = ncv2_audio::driver::SoundDriver::owned(
            rom,
            &mut ncv2_audio::shared::SharedRam::new(self.ram.image_mut()),
        );
        self.sound = Some(std::sync::Arc::new(BoardSound {
            driver,
            cycle: 0,
            frame_cycle: 0,
            remainder: 0,
            strict: true,
        }));
    }

    /// Start video time after the synchronous boot resets, discarding PCM
    /// generated during boot. The H8 timer phase itself is preserved.
    pub(crate) fn finish_sound_boot(&mut self) {
        if let Some(sound) = &mut self.sound {
            let sound = std::sync::Arc::make_mut(sound);
            sound.frame_cycle = sound.cycle;
            sound.driver.bus_mut().drain_output().for_each(drop);
        }
    }

    /// Advance a screen period in 6.144 MHz pixel clocks, independently of input.
    pub fn advance_sound_frame(&mut self, pixel_clocks: u64) {
        if let Some(sound) = &mut self.sound {
            let sound = std::sync::Arc::make_mut(sound);
            sound.remainder += ncv2_audio::driver::H8_CLOCK_HZ * pixel_clocks;
            sound.frame_cycle += sound.remainder / 6_144_000;
            sound.remainder %= 6_144_000;
            sound.cycle = sound.cycle.max(sound.frame_cycle);
            sound
                .driver
                .advance_to(
                    sound.cycle,
                    &mut ncv2_audio::shared::SharedRam::new(self.ram.image_mut()),
                )
                .expect("unsupported sound script at board frame boundary");
        }
    }

    /// Set sample pitch on either audio owner without changing board time.
    pub fn set_audio_pitch(&mut self, pitch: ncv2_audio::AudioPitch) {
        if let Some(sound) = &mut self.sound {
            std::sync::Arc::make_mut(sound)
                .driver
                .bus_mut()
                .set_pitch(pitch);
        }
        if let Some(control) = &self.realtime_sound {
            control.set_audio_pitch(pitch);
        }
    }

    /// Select desktop recovery; tests retain strict failure by default.
    pub fn set_sound_strict(&mut self, strict: bool) {
        if let Some(sound) = &mut self.sound {
            let sound = std::sync::Arc::make_mut(sound);
            sound.strict = strict;
            sound.driver.set_strict(strict);
        }
    }

    pub fn take_sound_faults(&mut self) -> Vec<ncv2_audio::driver::SoundFault> {
        if let Some(control) = &self.realtime_sound {
            return control.take_faults();
        }
        self.sound
            .as_mut()
            .map(|sound| std::sync::Arc::make_mut(sound).driver.take_faults())
            .unwrap_or_default()
    }

    /// Drain PCM generated on the board timeline.
    pub fn drain_audio(&mut self) -> Vec<[i16; 2]> {
        self.sound
            .as_mut()
            .map(|sound| {
                std::sync::Arc::make_mut(sound)
                    .driver
                    .bus_mut()
                    .drain_output()
                    .collect()
            })
            .unwrap_or_default()
    }
}

impl BoardSound {
    pub(crate) fn wait_reset(sound: &mut Option<std::sync::Arc<Self>>, ram: &mut crate::ram::Ram) {
        if let Some(sound) = sound {
            let sound = std::sync::Arc::make_mut(sound);
            sound.cycle = sound.driver.next_tick();
            sound
                .driver
                .advance_to(
                    sound.cycle,
                    &mut ncv2_audio::shared::SharedRam::new(ram.image_mut()),
                )
                .expect("unsupported sound script during reset");
            if sound.strict {
                assert_eq!(
                    ram.w(crate::ram::BASE + ncv2_audio::shared::RESET as u32),
                    0
                );
            }
        } else {
            ram.set_w(crate::ram::BASE + ncv2_audio::shared::RESET as u32, 0);
        }
    }
}

/// Native reset routines use the asynchronous completion barrier only in a
/// live session. Deterministic board reset still uses its original tick wait.
pub(crate) fn wait_live_or_synchronous(
    sound: &mut Option<std::sync::Arc<BoardSound>>,
    realtime: &mut Option<ncv2_audio::realtime::RealtimeControl>,
    ram: &mut crate::ram::Ram,
) {
    if let Some(control) = realtime {
        control.request_reset(ram.image_mut());
    } else {
        BoardSound::wait_reset(sound, ram);
    }
}
