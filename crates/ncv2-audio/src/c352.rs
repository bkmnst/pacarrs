//! Namco C352 32-voice PCM synthesiser.
//!
//! Transcribed from MAME 0.276 `src/devices/sound/c352.cpp` (BSD-3-Clause,
//! R. Belmont, superctr), the only available behavioural reference.  This is
//! the sound *chip*. The H8/3002 sequencer and voice driver supply its
//! register transactions (see `docs/research/sound.md`).
//!
//! On ND-1 the chip runs at 49.152 MHz / 2 with a divider of 288, i.e. one
//! output sample every 288 clocks = 85 333.3 Hz, and only the front
//! left/right outputs are wired.

/// ND-1 C352 clock (Hz).
pub const ND1_CLOCK: u32 = 49_152_000 / 2;
/// ND-1 clock divider.
pub const ND1_DIVIDER: u32 = 288;
/// Native output rate on ND-1, in Hz (85 333.33...).
pub const ND1_SAMPLE_RATE: f64 = ND1_CLOCK as f64 / ND1_DIVIDER as f64;

pub mod flags {
    pub const BUSY: u16 = 0x8000;
    pub const KEYON: u16 = 0x4000;
    pub const KEYOFF: u16 = 0x2000;
    pub const LOOPTRG: u16 = 0x1000;
    pub const LOOPHIST: u16 = 0x0800;
    pub const FM: u16 = 0x0400;
    pub const PHASERL: u16 = 0x0200;
    pub const PHASEFL: u16 = 0x0100;
    pub const PHASEFR: u16 = 0x0080;
    pub const LDIR: u16 = 0x0040;
    pub const LINK: u16 = 0x0020;
    pub const NOISE: u16 = 0x0010;
    pub const MULAW: u16 = 0x0008;
    /// Set = do *not* interpolate.
    pub const FILTER: u16 = 0x0004;
    pub const LOOP: u16 = 0x0002;
    pub const REVERSE: u16 = 0x0001;
}

use flags::*;

/// One voice's registers and playback state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Voice {
    pub pos: u32,
    pub counter: u32,
    pub sample: i16,
    pub last_sample: i16,
    /// Front volume: high byte left, low byte right.
    pub vol_f: u16,
    /// Rear volume: high byte left, low byte right.
    pub vol_r: u16,
    pub curr_vol: [u8; 4],
    pub freq: u16,
    pub flags: u16,
    pub wave_bank: u16,
    pub wave_start: u16,
    pub wave_end: u16,
    pub wave_loop: u16,
}

impl Voice {
    fn register(&mut self, index: usize) -> &mut u16 {
        match index {
            0 => &mut self.vol_f,
            1 => &mut self.vol_r,
            2 => &mut self.freq,
            3 => &mut self.flags,
            4 => &mut self.wave_bank,
            5 => &mut self.wave_start,
            6 => &mut self.wave_end,
            _ => &mut self.wave_loop,
        }
    }
}

/// The C352 chip state.
#[derive(Debug, Clone)]
pub struct C352 {
    pub voices: [Voice; 32],
    pub control: u16,
    random: u16,
    mulaw: [i16; 256],
    pitch: crate::AudioPitch,
    pitch_ratio: f64,
    pitch_fraction: [f64; 32],
}

impl Default for C352 {
    fn default() -> Self {
        C352::new()
    }
}

/// MAME's mu-law expansion table ("similar to Namco's VC emulator").
pub fn mulaw_table() -> [i16; 256] {
    let mut table = [0i16; 256];
    let mut j: i32 = 0;
    for (i, entry) in table.iter_mut().enumerate().take(128) {
        *entry = (j << 5) as i16;
        j += match i {
            0..16 => 1,
            16..24 => 2,
            24..48 => 4,
            48..100 => 8,
            _ => 16,
        };
    }
    for i in 0..128 {
        table[i + 128] = ((!table[i] as u16) & 0xffe0) as i16;
    }
    table
}

impl C352 {
    /// Power-on/reset state (MAME `device_reset`).
    pub fn new() -> C352 {
        C352 {
            voices: [Voice::default(); 32],
            control: 0,
            random: 0x1234,
            mulaw: mulaw_table(),
            pitch: crate::AudioPitch::Arcade,
            pitch_ratio: 1.0,
            pitch_fraction: [0.0; 32],
        }
    }

    /// Change only the voice frequency step, with a phase-continuous 5 ms slew.
    /// Registers, H8 timing and output sample rate are preserved.
    pub fn set_pitch(&mut self, pitch: crate::AudioPitch) {
        self.pitch = pitch;
    }

    pub fn pitch(&self) -> crate::AudioPitch {
        self.pitch
    }

    fn next_pitch_ratio(&mut self) -> f64 {
        let target = self.pitch.ratio();
        let step = (crate::AudioPitch::ConsoleGba.ratio() - 1.0) / (ND1_SAMPLE_RATE * 0.005);
        self.pitch_ratio += (target - self.pitch_ratio).clamp(-step, step);
        self.pitch_ratio
    }

    fn advance_pitched_voice(&mut self, index: usize, rom: &[u8], ratio: f64) {
        let v = &mut self.voices[index];
        if ratio == 1.0 {
            self.pitch_fraction[index] = 0.0;
            Self::advance_voice(v, &mut self.random, &self.mulaw, rom);
            return;
        }
        let scaled = f64::from(v.freq) * ratio + self.pitch_fraction[index];
        let step = scaled as u32;
        self.pitch_fraction[index] = scaled - f64::from(step);
        // A raised 0xffff frequency can cross two sample boundaries. Never
        // truncate it back into the 16-bit frequency register.
        let next = v.counter + step;
        for _ in 0..next >> 16 {
            Self::fetch_sample(v, &mut self.random, &self.mulaw, rom);
            if v.flags & BUSY == 0 {
                break;
            }
        }
        for _ in 0..(next >> 15) - (v.counter >> 15) {
            Self::ramp(&mut v.curr_vol[0], (v.vol_f >> 8) as u8);
            Self::ramp(&mut v.curr_vol[1], v.vol_f as u8);
            Self::ramp(&mut v.curr_vol[2], (v.vol_r >> 8) as u8);
            Self::ramp(&mut v.curr_vol[3], v.vol_r as u8);
        }
        v.counter = next & 0xffff;
    }

    /// 16-bit register read; `offset` is in words.
    pub fn read(&mut self, offset: u32) -> u16 {
        match offset {
            0..0x100 => *self.voices[(offset / 8) as usize].register((offset % 8) as usize),
            0x200 => self.control,
            _ => 0,
        }
    }

    /// 16-bit register write (full word); `offset` is in words.  Writing to
    /// `0x202` executes pending key-ons and key-offs.
    pub fn write(&mut self, offset: u32, data: u16) {
        match offset {
            0..0x100 => *self.voices[(offset / 8) as usize].register((offset % 8) as usize) = data,
            0x200 => self.control = data,
            0x202 => self.execute_keys(),
            _ => {}
        }
    }

    fn execute_keys(&mut self) {
        for (index, v) in self.voices.iter_mut().enumerate() {
            if v.flags & KEYON != 0 {
                v.pos = (u32::from(v.wave_bank) << 16) | u32::from(v.wave_start);
                v.sample = 0;
                self.pitch_fraction[index] = 0.0;
                v.last_sample = 0;
                v.counter = 0xffff;
                v.flags |= BUSY;
                v.flags &= !(KEYON | LOOPHIST);
                v.curr_vol = [0; 4];
            }
            if v.flags & KEYOFF != 0 {
                v.flags &= !(BUSY | KEYOFF);
                v.counter = 0xffff;
            }
        }
    }

    fn fetch_sample(v: &mut Voice, random: &mut u16, mulaw: &[i16; 256], rom: &[u8]) {
        v.last_sample = v.sample;
        if v.flags & NOISE != 0 {
            *random = (*random >> 1) ^ ((0u16.wrapping_sub(*random & 1)) & 0xfff6);
            v.sample = *random as i16;
            return;
        }
        // The sample ROM is mirrored over the 24-bit address space.
        let byte = if rom.is_empty() {
            0
        } else {
            rom[(v.pos as usize) & (rom.len() - 1)]
        };
        v.sample = if v.flags & MULAW != 0 {
            mulaw[usize::from(byte)]
        } else {
            i16::from(byte as i8) << 8
        };

        let pos = (v.pos & 0xffff) as u16;
        if v.flags & LOOP != 0 && v.flags & REVERSE != 0 {
            if v.flags & LDIR != 0 && pos == v.wave_loop {
                v.flags &= !LDIR;
            } else if v.flags & LDIR == 0 && pos == v.wave_end {
                v.flags |= LDIR;
            }
            v.pos = if v.flags & LDIR != 0 {
                v.pos.wrapping_sub(1)
            } else {
                v.pos.wrapping_add(1)
            };
        } else if pos == v.wave_end {
            if v.flags & LINK != 0 && v.flags & LOOP != 0 {
                v.pos = (u32::from(v.wave_start) << 16) | u32::from(v.wave_loop);
                v.flags |= LOOPHIST;
            } else if v.flags & LOOP != 0 {
                v.pos = (v.pos & 0xff_0000) | u32::from(v.wave_loop);
                v.flags |= LOOPHIST;
            } else {
                v.flags |= KEYOFF;
                v.flags &= !BUSY;
                v.sample = 0;
            }
        } else {
            v.pos = if v.flags & REVERSE != 0 {
                v.pos.wrapping_sub(1)
            } else {
                v.pos.wrapping_add(1)
            };
        }
    }

    fn ramp(current: &mut u8, target: u8) {
        let delta = i16::from(*current) - i16::from(target);
        if delta != 0 {
            *current = if delta > 0 {
                *current - 1
            } else {
                *current + 1
            };
        }
    }

    /// Advance the chip without collecting output. The active mask keeps
    /// bus-only replays from scanning idle voices for every discarded sample.
    pub fn advance_samples(&mut self, rom: &[u8], count: u64) {
        let mut active = 0u32;
        for (index, voice) in self.voices.iter().enumerate() {
            active |= u32::from(voice.flags & BUSY != 0) << index;
        }
        for _ in 0..count {
            let ratio = self.next_pitch_ratio();
            if active == 0 {
                break;
            }
            let mut voices = active;
            while voices != 0 {
                let index = voices.trailing_zeros();
                voices &= voices - 1;
                self.advance_pitched_voice(index as usize, rom, ratio);
                if self.voices[index as usize].flags & BUSY == 0 {
                    active &= !(1 << index);
                }
            }
        }
    }

    fn advance_voice(v: &mut Voice, random: &mut u16, mulaw: &[i16; 256], rom: &[u8]) {
        let next = v.counter + u32::from(v.freq);
        if next & 0x10000 != 0 {
            Self::fetch_sample(v, random, mulaw, rom);
        }
        if (next ^ v.counter) & 0x18000 != 0 {
            Self::ramp(&mut v.curr_vol[0], (v.vol_f >> 8) as u8);
            Self::ramp(&mut v.curr_vol[1], v.vol_f as u8);
            Self::ramp(&mut v.curr_vol[2], (v.vol_r >> 8) as u8);
            Self::ramp(&mut v.curr_vol[3], v.vol_r as u8);
        }
        v.counter = next & 0xffff;
    }

    /// Produce one output sample at the chip rate: `[front L, front R,
    /// rear L, rear R]`.  `rom` must be a power-of-two-sized sample ROM.
    pub fn tick(&mut self, rom: &[u8]) -> [i16; 4] {
        self.tick_channels::<4>(rom)
    }

    /// Produce only the front stereo mix; all voice state still advances.
    pub fn tick_front(&mut self, rom: &[u8]) -> [i16; 2] {
        self.tick_channels::<2>(rom)
    }

    fn tick_channels<const N: usize>(&mut self, rom: &[u8]) -> [i16; N] {
        debug_assert!(rom.is_empty() || rom.len().is_power_of_two());
        let mut out = [0i32; N];
        let ratio = self.next_pitch_ratio();
        for index in 0..32 {
            if self.voices[index].flags & BUSY == 0 {
                continue;
            }
            self.advance_pitched_voice(index, rom, ratio);
            let v = &self.voices[index];
            let mut s = v.sample;
            if v.flags & FILTER == 0 {
                let diff = i64::from(v.sample) - i64::from(v.last_sample);
                s = (i32::from(v.last_sample) + ((i64::from(v.counter) * diff) >> 16) as i32)
                    as i16;
            }
            let s = i32::from(s);
            let signed = |flag: u16| if v.flags & flag != 0 { -s } else { s };
            out[0] += (signed(PHASEFL) * i32::from(v.curr_vol[0])) >> 8;

            // MAME applies PHASEFR to both right outputs.
            out[1] += (signed(PHASEFR) * i32::from(v.curr_vol[1])) >> 8;
            if N == 4 {
                out[2] += (signed(PHASERL) * i32::from(v.curr_vol[2])) >> 8;
                out[3] += (signed(PHASEFR) * i32::from(v.curr_vol[3])) >> 8;
            }
        }
        out.map(|o| (o >> 3) as i16)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arcade_pcm_matches_pre_pitch_reference() {
        // FNV-1a of 8192 four-DAC frames from the pre-pitch C352 implementation
        // (HEAD at implementation time), using synthetic ROM data only.
        let rom: Vec<u8> = (0..65536).map(|i| (i * 73 + 19) as u8).collect();
        for explicit in [false, true] {
            let mut chip = C352::new();
            if explicit {
                chip.set_pitch(crate::AudioPitch::Arcade);
            }
            for index in 0..32u32 {
                chip.write(index * 8, 0xffff);
                chip.write(index * 8 + 1, 0x7fb3);
                chip.write(index * 8 + 2, (index * 2113) as u16);
                chip.write(
                    index * 8 + 3,
                    KEYON
                        | [
                            LOOP,
                            LOOP | REVERSE,
                            NOISE,
                            MULAW,
                            FILTER,
                            PHASEFL | PHASEFR | PHASERL,
                        ][index as usize % 6],
                );
                chip.write(index * 8 + 5, 4);
                chip.write(index * 8 + 6, 127);
                chip.write(index * 8 + 7, 5);
            }
            chip.write(0x202, 0);
            let mut hash = 0xcbf29ce484222325u64;
            for _ in 0..8192 {
                for sample in chip.tick(&rom) {
                    for byte in sample.to_le_bytes() {
                        hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
                    }
                }
            }
            assert_eq!(hash, 0xb0acf79471bae03c);
        }
    }

    fn tone() -> (C352, Vec<u8>) {
        let rom = (0..256)
            .map(|i| (100.0 * (std::f64::consts::TAU * f64::from(i) / 256.0).sin()) as i8 as u8)
            .collect();
        let mut chip = C352::new();
        keyon(&mut chip, 0, LOOP, 0, 255, 32768);
        (chip, rom)
    }

    #[test]
    fn semitone_changes_tone_frequency_with_identical_output_duration() {
        let render = |pitch| {
            let (mut chip, rom) = tone();
            chip.set_pitch(pitch);
            let pcm: Vec<_> = (0..96_000).map(|_| chip.tick_front(&rom)[0]).collect();
            // Skip startup and slew; measure interpolated positive crossings.
            let crossings: Vec<_> = pcm
                .windows(2)
                .enumerate()
                .skip(2000)
                .filter(|(_, w)| w[0] <= 0 && w[1] > 0)
                .map(|(i, w)| i as f64 - f64::from(w[0]) / f64::from(w[1] - w[0]))
                .collect();
            let frequency = ND1_SAMPLE_RATE * (crossings.len() - 1) as f64
                / (crossings.last().unwrap() - crossings[0]);
            (pcm, frequency, chip.voices[0].freq)
        };
        let (arcade, base, register) = render(crate::AudioPitch::Arcade);
        let (console, raised, console_register) = render(crate::AudioPitch::ConsoleGba);
        assert_eq!(arcade.len(), console.len());
        assert_eq!(register, console_register);
        assert!((base / (ND1_SAMPLE_RATE / 512.0) - 1.0).abs() < 0.001);
        assert!((raised / base / 2.0f64.powf(1.0 / 12.0) - 1.0).abs() < 0.01);
    }

    #[test]
    fn switching_preserves_phase_and_supports_steps_above_u16() {
        let (mut chip, rom) = tone();
        for _ in 0..2000 {
            chip.tick(&rom);
        }
        let before = chip.voices;
        chip.set_pitch(crate::AudioPitch::ConsoleGba);
        assert_eq!(chip.voices, before);
        let mut previous = chip.tick(&rom)[0];
        for _ in 0..1000 {
            let next = chip.tick(&rom)[0];
            assert!((i32::from(next) - i32::from(previous)).abs() < 300);
            previous = next;
        }
        chip.voices[0].freq = u16::MAX;
        chip.voices[0].pos = 0;
        chip.voices[0].counter = 0;
        for _ in 0..100 {
            chip.tick(&rom);
        }
        assert_eq!(chip.voices[0].pos, 105);
        chip.set_pitch(crate::AudioPitch::Arcade);
        for _ in 0..1000 {
            chip.tick(&rom);
        }
        assert_eq!(chip.pitch_ratio, 1.0);
        let mut legacy = chip.voices[0];
        for _ in 0..1000 {
            C352::advance_voice(&mut legacy, &mut 0x1234, &mulaw_table(), &rom);
            chip.tick(&rom);
            assert_eq!(chip.voices[0], legacy);
        }
    }

    #[test]
    fn front_mix_matches_four_channels_and_voice_state() {
        let rom: Vec<u8> = (0..1 << 16).map(|i| (i * 73 + 19) as u8).collect();
        let mut full = C352::new();
        for voice in 0..32 {
            full.write(voice * 8 + 1, (voice * 1801) as u16);
            full.write(voice * 8 + 7, 5);
            let flags = [
                LOOP,
                LOOP | REVERSE,
                NOISE,
                MULAW,
                FILTER,
                PHASEFL | PHASEFR | PHASERL,
            ][voice as usize % 6];
            keyon(
                &mut full,
                voice,
                flags,
                4,
                127,
                (2000 + voice * 2000) as u16,
            );
        }
        let mut front = full.clone();
        for at in 0..4096 {
            let out = full.tick(&rom);
            assert_eq!(front.tick_front(&rom), [out[0], out[1]], "sample {at}");
            assert_eq!(front.voices, full.voices);
            assert_eq!(front.random, full.random);
        }
    }

    #[test]
    fn mulaw_table_shape() {
        let t = mulaw_table();
        assert_eq!(t[0], 0);
        assert_eq!(t[1], 32);
        assert_eq!(t[16], 16 << 5);
        assert_eq!(t[127], (16 + 16 + 96 + 416 + 27 * 16) << 5);
        // Negative half is the bitwise complement, low 5 bits cleared.
        assert_eq!(t[128], ((!0i16) as u16 & 0xffe0) as i16);
        assert!(t[128..].iter().all(|&v| v < 0));
    }

    fn keyon(chip: &mut C352, voice: u32, flags: u16, start: u16, end: u16, freq: u16) {
        let base = voice * 8;
        chip.write(base, 0xffff); // full front volume
        chip.write(base + 2, freq);
        chip.write(base + 3, flags | KEYON);
        chip.write(base + 5, start);
        chip.write(base + 6, end);
        chip.write(0x202, 0);
    }

    #[test]
    fn one_shot_sample_plays_and_stops() {
        let mut rom = vec![0u8; 1 << 16];
        rom[0x10..0x14].copy_from_slice(&[0x40, 0x40, 0x40, 0x40]);
        let mut chip = C352::new();
        keyon(&mut chip, 3, FILTER, 0x10, 0x13, 0xffff);
        assert_eq!(chip.voices[3].flags & BUSY, BUSY);
        assert_eq!(chip.voices[3].pos, 0x10);
        let mut nonzero = 0;
        for _ in 0..1000 {
            let [l, r, ..] = chip.tick(&rom);
            if l != 0 {
                nonzero += 1;
                assert_eq!(l, r);
            }
        }
        // Volume ramps up from zero while the four bytes play, then the
        // voice keys itself off at wave_end.
        assert!(nonzero > 0);
        assert_eq!(chip.voices[3].flags & BUSY, 0);
        assert_eq!(chip.voices[3].flags & KEYOFF, KEYOFF);
    }

    #[test]
    fn forward_loop_wraps_within_bank() {
        let rom = vec![0x10u8; 1 << 17];
        let mut chip = C352::new();
        chip.write(4, 1); // voice 0 bank 1
        chip.write(7, 0x0005); // loop point
        keyon(&mut chip, 0, LOOP, 0x0004, 0x0006, 0xffff);
        for _ in 0..20 {
            chip.tick(&rom);
            let pos = chip.voices[0].pos;
            assert!((0x1_0004..=0x1_0006).contains(&pos), "{pos:#x}");
        }
        assert_ne!(chip.voices[0].flags & LOOPHIST, 0);
        assert_ne!(chip.voices[0].flags & BUSY, 0);
    }

    #[test]
    fn register_map_and_keyoff() {
        let mut chip = C352::new();
        for reg in 0..8 {
            chip.write(31 * 8 + reg, 0x100 + reg as u16);
        }
        let v = chip.voices[31];
        assert_eq!(
            [
                v.vol_f,
                v.vol_r,
                v.freq,
                v.flags,
                v.wave_bank,
                v.wave_start,
                v.wave_end,
                v.wave_loop
            ],
            [0x100, 0x101, 0x102, 0x103, 0x104, 0x105, 0x106, 0x107]
        );
        assert_eq!(chip.read(31 * 8 + 2), 0x102);
        chip.write(31 * 8 + 3, BUSY | KEYOFF);
        chip.write(0x202, 0);
        assert_eq!(chip.voices[31].flags & (BUSY | KEYOFF), 0);
    }
}
