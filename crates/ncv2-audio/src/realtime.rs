//! Device-clocked H8/C352 playback. Only small shared-RAM snapshots cross
//! threads; the callback exclusively owns the driver, chip and resampler.
use crate::{
    AudioPitch, ND1_SAMPLE_RATE, Resampler, driver::SoundDriver, playback::PlaybackStats, shared,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering},
};

const START: usize = 0x100;
const END: usize = 0x600;
const WORDS: usize = (END - START) / 2;
const RESET_INDEX: usize = (shared::RESET as usize - START) / 2;
const H8_CYCLES_PER_SAMPLE: u64 = 192;

fn word(image: &[u8], index: usize) -> u16 {
    let offset = START + 2 * index;
    u16::from_be_bytes([image[offset], image[offset + 1]])
}
fn put(image: &mut [u8], index: usize, value: u16) {
    let offset = START + 2 * index;
    image[offset..offset + 2].copy_from_slice(&value.to_be_bytes());
}
fn writable(index: usize) -> bool {
    let offset = START + 2 * index;
    (shared::MAILBOX as usize..shared::OWNERS as usize + 64).contains(&offset)
        || (shared::PARAMETERS as usize..shared::PARAMETERS as usize + 512).contains(&offset)
        || offset == shared::GAIN_MASK as usize
}

#[derive(Debug)]
struct Exchange {
    status: [u16; WORDS],
    pending: [u16; WORDS],
    dirty: [bool; WORDS],
    versions: [u64; WORDS],
    reset: u64,
    jukebox: Option<Option<u16>>,
    faults: std::collections::VecDeque<crate::driver::SoundFault>,
}
#[derive(Debug)]
struct Link {
    exchange: Mutex<Exchange>,
    pitch: AtomicU8,
    jukebox: AtomicBool,
    volume: AtomicU32,
    muted: AtomicBool,
    paused: AtomicBool,
    silent: AtomicBool,
    input_peak: AtomicU32,
    output_peak: AtomicU32,
    input_full_scale: AtomicUsize,
    output_full_scale: AtomicUsize,
    underruns: AtomicUsize,
    generated: AtomicUsize,
}

/// Main-thread endpoint. Synchronization holds the lock only while copying
/// registers. The audio endpoint uses try_lock and never waits for this lock.
#[derive(Debug, Clone)]
pub struct RealtimeControl {
    link: Arc<Link>,
    observed: [u16; WORDS],
}
impl RealtimeControl {
    /// Publish only main-CPU changes, then merge H8 feedback. Pending writes
    /// win over older feedback, including repeated START/stop commands.
    pub fn exchange(&mut self, image: &mut [u8]) {
        let mut state = self.link.exchange.lock().unwrap_or_else(|e| e.into_inner());
        if self.link.jukebox.load(Ordering::Acquire) {
            return;
        }
        if word(image, RESET_INDEX) == shared::RESET_REQUEST
            && self.observed[RESET_INDEX] != shared::RESET_REQUEST
        {
            state.reset += 1;
            state.versions[RESET_INDEX] += 1;
            state.status[RESET_INDEX] = shared::RESET_REQUEST;
        }
        for index in 0..WORDS {
            let value = word(image, index);
            if writable(index) && value != self.observed[index] {
                state.pending[index] = value;
                state.dirty[index] = true;
                state.versions[index] += 1;
                state.status[index] = value;
            }
            // All words in this region can contain H8 feedback (including
            // parameter writes); never copy the main CPU's stale whole image.
            put(image, index, state.status[index]);
            self.observed[index] = state.status[index];
        }
    }

    /// Async equivalent of the native wait boundary: subsequent commands
    /// remain queued behind reset until the H8 has actually completed it.
    pub fn request_reset(&mut self, image: &mut [u8]) {
        // Force a new generation even if another reset is still outstanding.
        self.observed[RESET_INDEX] = 0;
        put(image, RESET_INDEX, shared::RESET_REQUEST);
        self.exchange(image);
    }
    pub fn take_faults(&self) -> Vec<crate::driver::SoundFault> {
        self.link
            .exchange
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .faults
            .drain(..)
            .collect()
    }
    /// Select voice pitch without restarting the stream. The chip slews the
    /// frequency step over 5 ms and preserves each voice's sample phase.
    pub fn set_audio_pitch(&self, pitch: AudioPitch) {
        self.link.pitch.store(pitch as u8, Ordering::Relaxed);
    }

    pub fn audio_pitch(&self) -> AudioPitch {
        match self.link.pitch.load(Ordering::Relaxed) {
            1 => AudioPitch::ConsoleGba,
            _ => AudioPitch::Arcade,
        }
    }

    /// Audition a sequence on service-test slot zero. Accepts either a raw
    /// sequence ID or a game sound code (e.g. 0x410a). Latest selection wins.
    /// Call while gameplay is paused, keeping the device callback running.
    /// This overrides pause silence, but respects mute and master volume.
    pub fn play_sound_code(&self, code: u16) {
        let mut state = self.link.exchange.lock().unwrap_or_else(|e| e.into_inner());
        self.link.jukebox.store(true, Ordering::Release);
        self.link.silent.store(false, Ordering::Release);
        state.dirty.fill(false);
        state.jukebox = Some(Some((code & shared::SEQUENCE_ID) | shared::START));
    }

    /// Fade out and reset every H8 sequence and C352 voice. Remains in the
    /// sound test; use end_jukebox when returning to the menu or gameplay.
    pub fn stop_all_sounds(&self) {
        let mut state = self.link.exchange.lock().unwrap_or_else(|e| e.into_inner());
        state.dirty.fill(false);
        state.jukebox = Some(None);
        self.link.silent.store(false, Ordering::Release);
    }

    /// Exit with a clean sound reset. Game music is not automatically
    /// restarted; subsequent game commands start normally. No audition
    /// mailbox state is copied into the paused game's shared RAM.
    pub fn end_jukebox(&self) {
        let mut state = self.link.exchange.lock().unwrap_or_else(|e| e.into_inner());
        if self.link.jukebox.swap(false, Ordering::AcqRel) {
            state.dirty.fill(false);
            state.jukebox = Some(None);
            self.link.silent.store(false, Ordering::Release);
        }
    }

    /// True while a sound test owns playback (keep the device running).
    pub fn is_jukebox(&self) -> bool {
        self.link.jukebox.load(Ordering::Acquire)
    }

    pub fn set_master_volume(&self, volume: f32) {
        self.link
            .volume
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
    pub fn set_muted(&self, muted: bool) {
        self.link.muted.store(muted, Ordering::Relaxed);
    }
    /// SDL pauses the device after the callback has ramped to silence.
    pub fn set_paused(&self, paused: bool) {
        if !paused {
            self.end_jukebox();
        }
        if paused {
            // Require a fresh callback acknowledgement. A stale startup or
            // mute-state `silent` flag must not bypass the pause fade.
            self.link.silent.store(false, Ordering::Release);
        }
        self.link.paused.store(paused, Ordering::Release);
    }
    pub fn is_silent(&self) -> bool {
        !self.is_jukebox() && self.link.silent.load(Ordering::Acquire)
    }
    pub fn generated_frames(&self) -> usize {
        self.link.generated.load(Ordering::Relaxed)
    }
    pub fn stats(&self) -> PlaybackStats {
        PlaybackStats {
            underruns: self.link.underruns.load(Ordering::Relaxed),
            input_peak: self.link.input_peak.load(Ordering::Relaxed) as u16,
            output_peak: self.link.output_peak.load(Ordering::Relaxed) as u16,
            input_full_scale_samples: self.link.input_full_scale.load(Ordering::Relaxed),
            output_full_scale_samples: self.link.output_full_scale.load(Ordering::Relaxed),
            ..PlaybackStats::default() // No producer queue or queue drops.
        }
    }
}

/// Send this object once to the device callback after board boot. The
/// synchronous board timeline has a separate owner and is never advanced here.
#[derive(Debug)]
pub struct RealtimeEngine {
    driver: SoundDriver<'static>,
    image: Box<[u8; shared::LEN]>,
    resampler: Resampler,
    cycle: u64,
    link: Arc<Link>,
    versions: [u64; WORDS],
    reset: u64,
    resetting: bool,
    deferred: [u16; WORDS],
    dirty: [bool; WORDS],
    gain: f32,
    gain_step: f32,
    jukebox_pending: Option<Option<u16>>,
    jukebox_reset: bool,
}
impl RealtimeEngine {
    /// `cycle` and `image` must correspond to this already-booted driver.
    /// Allocation and ROM ownership transfer happen before starting SDL audio.
    pub fn from_booted(
        mut driver: SoundDriver<'static>,
        image: &[u8],
        cycle: u64,
        output_rate: f64,
    ) -> (Self, RealtimeControl) {
        let image: Box<[u8; shared::LEN]> = image.to_vec().into_boxed_slice().try_into().unwrap();
        let status = std::array::from_fn(|index| word(&image[..], index));
        let link = Arc::new(Link {
            exchange: Mutex::new(Exchange {
                status,
                pending: status,
                dirty: [false; WORDS],
                versions: [0; WORDS],
                reset: 0,
                jukebox: None,
                faults: std::collections::VecDeque::with_capacity(64),
            }),
            pitch: AtomicU8::new(driver.bus_mut().chip().pitch() as u8),
            jukebox: AtomicBool::new(false),
            volume: AtomicU32::new(1.0f32.to_bits()),
            muted: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            silent: AtomicBool::new(true),
            input_peak: AtomicU32::new(0),
            output_peak: AtomicU32::new(0),
            input_full_scale: AtomicUsize::new(0),
            output_full_scale: AtomicUsize::new(0),
            underruns: AtomicUsize::new(0),
            generated: AtomicUsize::new(0),
        });
        driver.set_strict(false);
        driver.bus_mut().enable_realtime_output(cycle);
        let control = RealtimeControl {
            link: link.clone(),
            observed: status,
        };
        (
            Self {
                driver,
                image,
                resampler: Resampler::new(ND1_SAMPLE_RATE, output_rate),
                cycle,
                link,
                versions: [0; WORDS],
                reset: 0,
                resetting: false,
                deferred: [0; WORDS],
                dirty: [false; WORDS],
                gain: 0.0,
                jukebox_pending: None,
                jukebox_reset: false,
                gain_step: (1.0 / (output_rate * 0.005)) as f32,
            },
            control,
        )
    }

    /// A handle for device controls and telemetry; the machine retains the
    /// sole main-CPU exchange endpoint.
    pub fn control(&self) -> RealtimeControl {
        RealtimeControl {
            link: self.link.clone(),
            observed: std::array::from_fn(|index| word(&self.image[..], index)),
        }
    }

    fn receive(&mut self) {
        let Ok(mut state) = self.link.exchange.try_lock() else {
            return;
        };
        if let Some(command) = state.jukebox.take() {
            self.jukebox_pending = Some(command);
        }
        if self.link.jukebox.load(Ordering::Acquire) || self.jukebox_pending.is_some() {
            return;
        }
        if state.reset != self.reset {
            self.jukebox_reset = false;
            self.reset = state.reset;
            self.resetting = true;
            self.dirty.fill(false);
            put(&mut self.image[..], RESET_INDEX, shared::RESET_REQUEST);
        }
        for index in 0..WORDS {
            if state.dirty[index] {
                self.deferred[index] = state.pending[index];
                self.dirty[index] = true;
                state.dirty[index] = false;
            }
            self.versions[index] = state.versions[index];
        }
    }
    fn apply_pending(&mut self) {
        if self.jukebox_pending.is_some() || self.link.jukebox.load(Ordering::Acquire) {
            return;
        }
        if self.resetting {
            return;
        }
        for index in 0..WORDS {
            if self.dirty[index] {
                put(&mut self.image[..], index, self.deferred[index]);
                self.dirty[index] = false;
            }
        }
    }
    fn publish(&mut self) {
        let Ok(mut state) = self.link.exchange.try_lock() else {
            return;
        };
        if !self.link.jukebox.load(Ordering::Acquire)
            && state.jukebox.is_none()
            && self.jukebox_pending.is_none()
            && !(self.jukebox_reset && self.resetting)
        {
            for index in 0..WORDS {
                if state.versions[index] == self.versions[index]
                    && !state.dirty[index]
                    && !self.dirty[index]
                {
                    state.status[index] = word(&self.image[..], index);
                }
            }
        }
        for fault in self.driver.drain_faults() {
            if state.faults.len() == 64 {
                state.faults.pop_front();
            }
            state.faults.push_back(fault);
        }
    }

    fn apply_jukebox(&mut self) {
        let Some(command) = self.jukebox_pending else {
            return;
        };
        let Ok(mut state) = self.link.exchange.try_lock() else {
            return;
        };
        self.jukebox_pending = None;
        self.jukebox_reset = true;
        self.resetting = true;
        self.dirty.fill(false);
        self.reset = state.reset;
        self.versions = state.versions;
        // Drop old game/audition commands before resetting the H8. New
        // commands received after this boundary queue behind its reset.
        for offset in (shared::MAILBOX..shared::OWNERS + 64).step_by(2) {
            let index = (usize::from(offset) - START) / 2;
            put(&mut self.image[..], index, 0);
            if !state.dirty[index] {
                state.status[index] = 0;
            }
        }
        // The sound test may change shared parameter lanes. Restore the
        // game's last published parameters when leaving its isolated mailbox.
        if !self.link.jukebox.load(Ordering::Acquire) {
            for (index, &status) in state.status.iter().enumerate() {
                let offset = START + 2 * index;
                if (shared::PARAMETERS as usize..shared::PARAMETERS as usize + 512)
                    .contains(&offset)
                    || offset == shared::GAIN_MASK as usize
                {
                    put(&mut self.image[..], index, status);
                }
            }
        }
        put(&mut self.image[..], RESET_INDEX, shared::RESET_REQUEST);
        if let Some(code) = command {
            let index = (usize::from(shared::MAILBOX) - START) / 2;
            self.deferred[index] = code;
            self.dirty[index] = true;
        }
    }

    /// Fill requested device PCM directly. Resampler step is fixed for the
    /// entire session; neither video deadlines nor queue fill change pitch.
    pub fn fill_interleaved(&mut self, output: &mut [i16]) {
        assert!(output.len() % 2 == 0);
        self.receive();
        if self.gain == 0.0 {
            self.apply_jukebox();
        }
        self.apply_pending();
        self.driver
            .bus_mut()
            .set_pitch(match self.link.pitch.load(Ordering::Relaxed) {
                1 => AudioPitch::ConsoleGba,
                _ => AudioPitch::Arcade,
            });
        let mut input_peak = 0u16;
        let mut output_peak = 0u16;
        let mut input_full = 0;
        let mut output_full = 0;
        let mut generated = 0;
        let driver = &mut self.driver;
        let image = &mut self.image;
        let cycle = &mut self.cycle;
        let resetting = &mut self.resetting;
        let dirty = &mut self.dirty;
        let deferred = &self.deferred;
        for out in output.chunks_exact_mut(2) {
            let pcm = self.resampler.next_frame(|| {
                *cycle += H8_CYCLES_PER_SAMPLE;
                // Recovery mode retires unsupported scripts rather than
                // panicking across SDL's FFI callback boundary.
                if driver
                    .advance_to(*cycle, &mut shared::SharedRam::new(&mut image[..]))
                    .is_err()
                {
                    self.link.underruns.fetch_add(1, Ordering::Relaxed);
                }
                if *resetting && word(&image[..], RESET_INDEX) == 0 {
                    *resetting = false;
                    for index in 0..WORDS {
                        if dirty[index] {
                            put(&mut image[..], index, deferred[index]);
                            dirty[index] = false;
                        }
                    }
                }
                let frame = driver.bus_mut().pop_output().unwrap_or_else(|| {
                    self.link.underruns.fetch_add(1, Ordering::Relaxed);
                    [0; 2]
                });
                generated += 1;
                for sample in frame {
                    input_peak = input_peak.max(sample.unsigned_abs());
                    input_full += usize::from(matches!(sample, i16::MIN | i16::MAX));
                }
                frame
            });
            let target = if self.jukebox_pending.is_some()
                || (*resetting && self.jukebox_reset)
                || (self.link.paused.load(Ordering::Acquire)
                    && !self.link.jukebox.load(Ordering::Acquire))
                || self.link.muted.load(Ordering::Relaxed)
            {
                0.0
            } else {
                f32::from_bits(self.link.volume.load(Ordering::Relaxed))
            };
            self.gain += (target - self.gain).clamp(-self.gain_step, self.gain_step);
            for (out, sample) in out.iter_mut().zip(pcm) {
                *out = (f32::from(sample) * self.gain).round() as i16;
                output_peak = output_peak.max(out.unsigned_abs());
                output_full += usize::from(matches!(*out, i16::MIN | i16::MAX));
            }
        }
        self.link
            .input_peak
            .fetch_max(u32::from(input_peak), Ordering::Relaxed);
        self.link
            .output_peak
            .fetch_max(u32::from(output_peak), Ordering::Relaxed);
        self.link
            .input_full_scale
            .fetch_add(input_full, Ordering::Relaxed);
        self.link
            .output_full_scale
            .fetch_add(output_full, Ordering::Relaxed);
        self.link.generated.fetch_add(generated, Ordering::Relaxed);
        self.link.silent.store(
            self.gain == 0.0 && self.jukebox_pending.is_none() && !self.resetting,
            Ordering::Release,
        );
        self.publish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::driver::{FIRST_TICK, TIMER_PERIOD};

    fn booted() -> Option<(SoundDriver<'static>, Box<[u8; shared::LEN]>, u64)> {
        let path = std::env::var_os("NCV2_ROM_PATH")?;
        let roms = ncv2_rom::RomSet::load(std::path::Path::new(&path))
            .unwrap()
            .0;
        let mut image = Box::new([0; shared::LEN]);
        let mut driver = SoundDriver::owned(&roms, &mut shared::SharedRam::new(&mut image[..]));
        let cycle = FIRST_TICK + 4 * TIMER_PERIOD;
        driver
            .advance_to(cycle, &mut shared::SharedRam::new(&mut image[..]))
            .unwrap();
        driver.bus_mut().drain_output().for_each(drop);
        Some((driver, image, cycle))
    }
    fn set(image: &mut [u8], offset: u16, value: u16) {
        let offset = usize::from(offset);
        image[offset..offset + 2].copy_from_slice(&value.to_be_bytes());
    }
    fn get(image: &[u8], offset: u16) -> u16 {
        word(image, (usize::from(offset) - START) / 2)
    }

    #[test]
    fn jukebox_exit_racing_callback_publish_does_not_leak_audition_feedback() {
        let Some((driver, mut image, cycle)) = booted() else {
            return;
        };
        let (mut engine, mut control) =
            RealtimeEngine::from_booted(driver, &image[..], cycle, 48_000.0);
        control.set_paused(true);
        control.play_sound_code(0x418c);
        for _ in 0..6 {
            engine.fill_interleaved(&mut [0; 960]);
        }
        assert_ne!(get(&engine.image[..], shared::MAILBOX), 0);
        control.end_jukebox();
        engine.publish(); // End arrives after receive, before callback publish.
        control.exchange(&mut image[..]);
        assert_eq!(get(&image[..], shared::MAILBOX), 0);
        for _ in 0..6 {
            engine.fill_interleaved(&mut [0; 960]);
        }
        assert!(control.is_silent());
        assert!(!control.is_jukebox());
        assert!(
            engine
                .driver
                .bus_mut()
                .chip()
                .voices
                .iter()
                .all(|v| v.flags & crate::c352::flags::BUSY == 0)
        );
    }

    #[test]
    fn jukebox_plays_while_paused_and_exit_resets_all_voices() {
        let Some((driver, mut image, cycle)) = booted() else {
            return;
        };
        let (mut engine, mut control) =
            RealtimeEngine::from_booted(driver, &image[..], cycle, 48_000.0);
        let pump = |engine: &mut RealtimeEngine| {
            let mut pcm = [0; 960];
            let mut peak = 0u16;
            for _ in 0..12 {
                engine.fill_interleaved(&mut pcm);
                peak = peak.max(pcm.iter().map(|x| x.unsigned_abs()).max().unwrap());
            }
            peak
        };
        control.set_paused(true);
        assert_eq!(pump(&mut engine), 0);
        assert!(control.is_silent());
        let game_image = image.clone();
        control.play_sound_code(0x10a);
        assert!(control.is_jukebox());
        assert!(!control.is_silent());
        assert!(pump(&mut engine) > 0);
        assert_eq!(
            get(&engine.image[..], shared::MAILBOX),
            shared::ACTIVE | 0x10a
        );
        control.exchange(&mut image[..]);
        assert_eq!(image, game_image);
        control.stop_all_sounds();
        pump(&mut engine);
        assert!(
            engine
                .driver
                .bus_mut()
                .chip()
                .voices
                .iter()
                .all(|v| v.flags & crate::c352::flags::BUSY == 0)
        );
        assert_eq!(pump(&mut engine), 0);
        // Rapid selections coalesce to the last requested sound code.
        control.play_sound_code(0x410a);
        control.play_sound_code(0x418c);
        assert!(pump(&mut engine) > 0);
        assert_eq!(
            get(&engine.image[..], shared::MAILBOX),
            shared::ACTIVE | 0x18c
        );
        control.set_paused(false);
        assert!(!control.is_jukebox());
        pump(&mut engine);
        control.exchange(&mut image[..]);
        assert_eq!(get(&image[..], shared::MAILBOX), 0);
        assert!(
            engine
                .driver
                .bus_mut()
                .chip()
                .voices
                .iter()
                .all(|v| v.flags & crate::c352::flags::BUSY == 0)
        );
        assert_eq!(pump(&mut engine), 0);
        // A game START posted immediately on resume survives the fade/reset.
        control.set_paused(true);
        control.play_sound_code(0x418c);
        pump(&mut engine);
        control.set_paused(false);
        set(&mut image[..], shared::MAILBOX, 0x410a);
        control.exchange(&mut image[..]);
        assert!(pump(&mut engine) > 0);
        control.exchange(&mut image[..]);
        assert_eq!(get(&image[..], shared::MAILBOX), shared::ACTIVE | 0x10a);
        assert_eq!(control.stats().underruns, 0);
        assert!(control.take_faults().is_empty());
    }

    #[test]
    fn realtime_pitch_preserves_sequencer_clock_mailboxes_and_frame_count() {
        let Some((driver, image, cycle)) = booted() else {
            return;
        };
        let run = |pitch| {
            let mut image = image.clone();
            let (mut engine, mut control) =
                RealtimeEngine::from_booted(driver.clone(), &image[..], cycle, 48_000.0);
            control.set_audio_pitch(pitch);
            assert_eq!(control.audio_pitch(), pitch);
            set(&mut image[..], shared::MAILBOX, 0x410a);
            control.exchange(&mut image[..]);
            let mut pcm = [0; 960];
            for _ in 0..30 {
                engine.fill_interleaved(&mut pcm);
            }
            (engine, control)
        };
        let (arcade, base) = run(AudioPitch::Arcade);
        let (mut console, raised) = run(AudioPitch::ConsoleGba);
        assert_eq!(base.generated_frames(), raised.generated_frames());
        assert_eq!(arcade.cycle, console.cycle);
        assert_eq!(arcade.driver.next_tick(), console.driver.next_tick());
        assert_eq!(
            get(&arcade.image[..], shared::MAILBOX),
            get(&console.image[..], shared::MAILBOX)
        );
        assert_eq!(arcade.resampler.step, console.resampler.step);
        raised.set_audio_pitch(AudioPitch::Arcade);
        console.fill_interleaved(&mut [0; 960]);
        assert_eq!(console.driver.bus_mut().chip().pitch(), AudioPitch::Arcade);
        assert_eq!(raised.stats().underruns, 0);
    }

    #[test]
    fn mailbox_parameters_active_feedback_and_reset_barrier() {
        let Some((driver, mut image, cycle)) = booted() else {
            return;
        };
        let (mut engine, mut control) =
            RealtimeEngine::from_booted(driver, &image[..], cycle, 48_000.0);
        set(&mut image[..], shared::MAILBOX, 0x410a);
        set(&mut image[..], shared::PARAMETERS + 2, 0x1234);
        set(&mut image[..], shared::GAIN_MASK, 0x0300);
        control.exchange(&mut image[..]);
        engine.fill_interleaved(&mut [0; 960]);
        control.exchange(&mut image[..]);
        assert_ne!(get(&image[..], shared::MAILBOX) & shared::ACTIVE, 0);
        assert_eq!(get(&image[..], shared::MAILBOX) & shared::START, 0);
        assert_eq!(get(&engine.image[..], shared::PARAMETERS + 2), 0x1234);
        assert_eq!(engine.driver.gain_mask(), 3);
        // H8 feedback is merged, not overwritten by the old main-CPU image.
        control.exchange(&mut image[..]);
        engine.fill_interleaved(&mut [0; 960]);
        assert!(control.stats().input_peak > 0);

        control.request_reset(&mut image[..]);
        set(&mut image[..], shared::MAILBOX, 0x418c);
        control.exchange(&mut image[..]);
        assert_eq!(get(&image[..], shared::RESET), shared::RESET_REQUEST);
        engine.fill_interleaved(&mut [0; 1920]);
        control.exchange(&mut image[..]);
        assert_eq!(get(&image[..], shared::RESET), 0);
        assert_eq!(get(&image[..], shared::MAILBOX), shared::ACTIVE | 0x18c);
        assert_eq!(
            get(&image[..], shared::OWNERS),
            get(&engine.image[..], shared::OWNERS)
        );
        assert_eq!(control.stats().underruns, 0);
    }

    #[test]
    fn fixed_sample_clock_survives_sixty_seconds_without_video_and_a_contended_lock() {
        let Some((driver, mut image, cycle)) = booted() else {
            return;
        };
        let (mut engine, mut control) =
            RealtimeEngine::from_booted(driver, &image[..], cycle, 48_000.0);
        set(&mut image[..], shared::MAILBOX, 0x410a);
        control.exchange(&mut image[..]);
        engine.fill_interleaved(&mut [0; 960]);
        // Simulate the video thread holding the mailbox lock across a stall.
        // A blocking callback would deadlock this same-thread test.
        let link = control.link.clone();
        let guard = link.exchange.lock().unwrap();
        for _ in 1..6000 {
            engine.fill_interleaved(&mut [0; 960]);
        }
        drop(guard);
        let generated = control.generated_frames() as u64;
        assert!((generated as f64 - 60.0 * ND1_SAMPLE_RATE).abs() < 3.0);
        assert_eq!(engine.cycle - cycle, generated * H8_CYCLES_PER_SAMPLE);
        assert_eq!(engine.resampler.step, ND1_SAMPLE_RATE / 48_000.0);
        assert_eq!(control.stats().underruns, 0);
        assert_eq!(control.stats().dropped_frames, 0);
        assert_eq!(control.stats().queued_frames, 0);
        assert!(control.stats().input_peak > 0);
    }

    #[test]
    fn pending_commands_win_over_stale_feedback_and_repeated_starts_are_delivered() {
        let Some((driver, mut image, cycle)) = booted() else {
            return;
        };
        let (mut engine, mut control) =
            RealtimeEngine::from_booted(driver, &image[..], cycle, 48_000.0);
        engine.receive();
        set(&mut image[..], shared::MAILBOX, 0x410a);
        control.exchange(&mut image[..]);
        engine.publish(); // Old snapshot must not erase the newer START.
        control.exchange(&mut image[..]);
        assert_eq!(get(&image[..], shared::MAILBOX), 0x410a);
        engine.fill_interleaved(&mut [0; 960]);
        control.exchange(&mut image[..]);
        assert_eq!(get(&image[..], shared::MAILBOX), shared::ACTIVE | 0x10a);
        set(&mut image[..], shared::MAILBOX, 0);
        control.exchange(&mut image[..]);
        engine.fill_interleaved(&mut [0; 960]);
        control.exchange(&mut image[..]);
        set(&mut image[..], shared::MAILBOX, 0x410a);
        control.exchange(&mut image[..]);
        engine.fill_interleaved(&mut [0; 960]);
        control.exchange(&mut image[..]);
        assert_eq!(get(&image[..], shared::MAILBOX), shared::ACTIVE | 0x10a);
    }

    #[test]
    fn volume_mute_and_pause_ramp_without_changing_sample_rate() {
        let Some((driver, mut image, cycle)) = booted() else {
            return;
        };
        let (mut engine, mut control) =
            RealtimeEngine::from_booted(driver, &image[..], cycle, 48_000.0);
        set(&mut image[..], shared::MAILBOX, 0x418c);
        control.exchange(&mut image[..]);
        let mut out = [0; 960];
        engine.fill_interleaved(&mut out);
        assert!(!control.is_silent());
        control.set_master_volume(0.5);
        engine.fill_interleaved(&mut out);
        assert!((engine.gain - 0.5).abs() < 0.0001);
        control.set_muted(true);
        engine.fill_interleaved(&mut out);
        assert!(control.is_silent());
        assert!(out[600..].iter().all(|sample| *sample == 0));
        control.set_muted(false);
        engine.fill_interleaved(&mut out);
        control.set_paused(true);
        assert!(!control.is_silent());
        engine.fill_interleaved(&mut out);
        assert!(control.is_silent());
        let paused_cycle = engine.cycle;
        // SDL stops invoking the callback while paused; state remains intact.
        control.set_paused(false);
        assert_eq!(engine.cycle, paused_cycle);
        engine.fill_interleaved(&mut out);
        assert!(!control.is_silent());
        assert_eq!(engine.resampler.step, ND1_SAMPLE_RATE / 48_000.0);
        assert_eq!(control.stats().underruns, 0);
    }
}
