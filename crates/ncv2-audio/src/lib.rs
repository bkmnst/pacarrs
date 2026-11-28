//! ND-1 sound driver, C352 synthesiser and output resampling.

pub mod c352;
pub mod chip_bus;
pub mod driver;
pub mod playback;
pub mod realtime;
mod sequence;
pub mod shared;
mod voice;

pub use c352::{C352, ND1_SAMPLE_RATE};

/// Sample playback pitch; the H8 sequencer and output clocks never change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum AudioPitch {
    #[default]
    #[serde(rename = "arcade")]
    Arcade = 0,
    #[serde(rename = "gba")]
    ConsoleGba = 1,
}

impl AudioPitch {
    pub(crate) fn ratio(self) -> f64 {
        match self {
            Self::Arcade => 1.0,
            Self::ConsoleGba => 1.059_463_094_359_295_3,
        }
    }
}

/// Antialiased, interpolating stereo resampler from the C352 rate to a device
/// rate.  Deterministic and allocation-free per sample.
#[derive(Debug, Clone)]
pub struct Resampler {
    step: f64,
    nominal_step: f64,
    phase: f64,
    previous: [i16; 2],
    current: [i16; 2],
    filter: Option<LowPass>,
}

impl Resampler {
    pub fn new(input_rate: f64, output_rate: f64) -> Resampler {
        assert!(input_rate > 0.0 && output_rate > 0.0);
        // Start with phase 1.0 so the first output pulls a fresh input.
        Resampler {
            step: input_rate / output_rate,
            nominal_step: input_rate / output_rate,
            phase: 1.0,
            previous: [0; 2],
            current: [0; 2],
            filter: (input_rate > output_rate)
                .then(|| LowPass::new(input_rate, (output_rate * 0.42).min(20_000.0))),
        }
    }

    /// Adjust host consumption without changing sample phase or board time.
    pub fn set_rate_correction(&mut self, correction: f64) {
        self.step = self.nominal_step * (1.0 + correction.clamp(-0.0015, 0.0015));
    }

    /// Restart interpolation and filtering after a discontinuity in host PCM.
    pub fn reset(&mut self) {
        self.step = self.nominal_step;
        self.phase = 1.0;
        self.previous = [0; 2];
        self.current = [0; 2];
        if let Some(filter) = &mut self.filter {
            filter.z = [[0.0; 2]; 2];
        }
    }

    /// Produce one output frame, pulling input frames from `source` as
    /// needed.
    pub fn next_frame(&mut self, mut source: impl FnMut() -> [i16; 2]) -> [i16; 2] {
        while self.phase >= 1.0 {
            self.previous = self.current;
            let raw = source();
            self.current = self
                .filter
                .as_mut()
                .map_or(raw, |filter| filter.process(raw));
            self.phase -= 1.0;
        }
        let t = self.phase;
        let mix =
            |a: i16, b: i16| (f64::from(a) + (f64::from(b) - f64::from(a)) * t).round() as i16;
        let frame = [
            mix(self.previous[0], self.current[0]),
            mix(self.previous[1], self.current[1]),
        ];
        self.phase += self.step;
        frame
    }
}

/// Two-pole Butterworth antialias filter; transposed direct form II.
#[derive(Debug, Clone)]
struct LowPass {
    b: [f64; 3],
    a: [f64; 2],
    z: [[f64; 2]; 2],
}
impl LowPass {
    fn new(rate: f64, cutoff: f64) -> Self {
        let k = (std::f64::consts::PI * cutoff / rate).tan();
        let norm = 1.0 / (1.0 + std::f64::consts::SQRT_2 * k + k * k);
        let b0 = k * k * norm;
        Self {
            b: [b0, 2.0 * b0, b0],
            a: [
                2.0 * (k * k - 1.0) * norm,
                (1.0 - std::f64::consts::SQRT_2 * k + k * k) * norm,
            ],
            z: [[0.0; 2]; 2],
        }
    }
    fn process(&mut self, input: [i16; 2]) -> [i16; 2] {
        std::array::from_fn(|ch| {
            let x = f64::from(input[ch]);
            let y = self.b[0] * x + self.z[ch][0];
            self.z[ch][0] = self.b[1] * x - self.a[0] * y + self.z[ch][1];
            self.z[ch][1] = self.b[2] * x - self.a[1] * y;
            y.round().clamp(-32768.0, 32767.0) as i16
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downsampling_attenuates_out_of_band_energy() {
        let energy = |frequency: f64| {
            let mut r = Resampler::new(85_333.0, 48_000.0);
            let mut t = 0usize;
            let mut sum = 0.0;
            for i in 0..48_000 {
                let sample = r.next_frame(|| {
                    let x = (10_000.0
                        * (2.0 * std::f64::consts::PI * frequency * t as f64 / 85_333.0).sin())
                        as i16;
                    t += 1;
                    [x; 2]
                });
                if i > 100 {
                    sum += f64::from(sample[0]).powi(2);
                }
            }
            sum
        };
        assert!(energy(35_000.0) < energy(1_000.0) * 0.02);
    }

    #[test]
    fn resampler_consumes_input_at_rate_ratio() {
        let mut pulled = 0u32;
        let mut r = Resampler::new(85_333.333, 48_000.0);
        for _ in 0..48_000 {
            r.next_frame(|| {
                pulled += 1;
                [0, 0]
            });
        }
        assert!((85_332..=85_335).contains(&pulled), "{pulled}");
    }

    #[test]
    fn rate_correction_is_limited_to_fifteen_hundred_ppm() {
        for (requested, applied) in [
            (-0.01, -0.0015),
            (-0.001, -0.001),
            (0.001, 0.001),
            (0.01, 0.0015),
        ] {
            let mut resampler = Resampler::new(ND1_SAMPLE_RATE, 48_000.0);
            resampler.set_rate_correction(requested);
            let mut pulled = 0;
            for _ in 0..48_000 {
                resampler.next_frame(|| {
                    pulled += 1;
                    [0; 2]
                });
            }
            let expected = ND1_SAMPLE_RATE * (1.0 + applied);
            assert!(
                (f64::from(pulled) - expected).abs() < 3.0,
                "{requested}: {pulled}"
            );
        }
    }

    #[test]
    fn resampler_interpolates() {
        let mut values = [0i16, 100, 200, 300].into_iter();
        let mut r = Resampler::new(1.0, 2.0);
        let out: Vec<i16> = (0..5)
            .map(|_| r.next_frame(|| [values.next().unwrap_or(0); 2])[0])
            .collect();
        // One input sample of latency: the first frame interpolates from silence.
        assert_eq!(out, vec![0, 0, 0, 50, 100]);
    }
}

/// Share immutable runtime ROMs when a board is cloned for a hybrid retry.
#[derive(Debug, Clone)]
pub(crate) enum RomData<'rom> {
    Borrowed(&'rom [u8]),
    Owned(std::sync::Arc<[u8]>),
}
impl std::ops::Deref for RomData<'_> {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            Self::Borrowed(data) => data,
            Self::Owned(data) => data,
        }
    }
}
impl RomData<'_> {
    fn into_owned(self) -> RomData<'static> {
        RomData::Owned(match self {
            Self::Borrowed(data) => data.into(),
            Self::Owned(data) => data,
        })
    }
}
