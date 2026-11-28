use crate::Resampler;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU32, AtomicUsize, Ordering},
};
const INPUT_RATE: f64 = 85_333.0;
const TARGET: usize = 6_800; // 79.7 ms of chip PCM before device playback.
const CAPACITY: usize = 16_384;

/// Approximate fill and cumulative device-playback counters. Full-scale PCM
/// samples are evidence of saturation, not proof of an audible clipping fault.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlaybackStats {
    pub queued_frames: usize,
    pub dropped_frames: usize,
    pub underruns: usize,
    pub input_peak: u16,
    pub input_full_scale_samples: usize,
    /// Output counters are updated by `Playback::fill_interleaved`.
    pub output_peak: u16,
    pub output_full_scale_samples: usize,
}

/// Atomic PCM slots with release/acquire cursor publication. Pushes are
/// serialized; the sole device consumer never locks or allocates.
#[derive(Debug)]
struct Queue {
    frames: Box<[AtomicU32]>,
    read: AtomicUsize,
    write: AtomicUsize,
    producer: Mutex<()>,
    drops: AtomicUsize,
    underruns: AtomicUsize,
    input_peak: AtomicU32,
    input_full_scale: AtomicUsize,
    output_peak: AtomicU32,
    output_full_scale: AtomicUsize,
}

#[derive(Debug, Clone)]
pub struct AudioBuffer(Arc<Queue>);

impl Default for AudioBuffer {
    fn default() -> Self {
        Self(Arc::new(Queue {
            frames: (0..CAPACITY).map(|_| AtomicU32::new(0)).collect(),
            read: AtomicUsize::new(0),
            write: AtomicUsize::new(0),
            producer: Mutex::new(()),
            drops: AtomicUsize::new(0),
            underruns: AtomicUsize::new(0),
            input_peak: AtomicU32::new(0),
            input_full_scale: AtomicUsize::new(0),
            output_peak: AtomicU32::new(0),
            output_full_scale: AtomicUsize::new(0),
        }))
    }
}

impl AudioBuffer {
    pub fn push(&self, frames: impl IntoIterator<Item = [i16; 2]>) {
        let _guard = self.0.producer.lock().unwrap_or_else(|e| e.into_inner());
        let mut write = self.0.write.load(Ordering::Relaxed);
        let mut peak = 0u16;
        let mut full_scale = 0usize;
        for [left, right] in frames {
            if write.wrapping_sub(self.0.read.load(Ordering::Acquire)) == CAPACITY {
                self.0.drops.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            peak = peak.max(left.unsigned_abs()).max(right.unsigned_abs());
            full_scale += usize::from(matches!(left, i16::MIN | i16::MAX))
                + usize::from(matches!(right, i16::MIN | i16::MAX));
            self.0.frames[write % CAPACITY].store(
                u32::from(left as u16) | (u32::from(right as u16) << 16),
                Ordering::Relaxed,
            );
            write = write.wrapping_add(1);
            self.0.write.store(write, Ordering::Release);
        }
        self.0
            .input_peak
            .fetch_max(u32::from(peak), Ordering::Relaxed);
        self.0
            .input_full_scale
            .fetch_add(full_scale, Ordering::Relaxed);
    }

    pub fn stats(&self) -> PlaybackStats {
        // Read the consumer first. A concurrent producer/consumer can make
        // this snapshot approximate, so bound it to the actual ring capacity.
        let read = self.0.read.load(Ordering::Acquire);
        let write = self.0.write.load(Ordering::Acquire);
        PlaybackStats {
            queued_frames: write.wrapping_sub(read).min(CAPACITY),
            dropped_frames: self.0.drops.load(Ordering::Relaxed),
            underruns: self.0.underruns.load(Ordering::Relaxed),
            input_peak: self.0.input_peak.load(Ordering::Relaxed) as u16,
            input_full_scale_samples: self.0.input_full_scale.load(Ordering::Relaxed),
            output_peak: self.0.output_peak.load(Ordering::Relaxed) as u16,
            output_full_scale_samples: self.0.output_full_scale.load(Ordering::Relaxed),
        }
    }

    fn len(&self) -> usize {
        self.0
            .write
            .load(Ordering::Acquire)
            .wrapping_sub(self.0.read.load(Ordering::Relaxed))
    }

    fn pop(&self) -> Option<[i16; 2]> {
        let read = self.0.read.load(Ordering::Relaxed);
        if read == self.0.write.load(Ordering::Acquire) {
            return None;
        }
        let packed = self.0.frames[read % CAPACITY].load(Ordering::Relaxed);
        self.0.read.store(read.wrapping_add(1), Ordering::Release);
        Some([packed as i16, (packed >> 16) as i16])
    }
}

#[derive(Debug)]
pub struct Playback {
    master_volume: f32,
    muted: bool,
    gain: f32,
    gain_smoothing: f32,
    buffer: AudioBuffer,
    resampler: Resampler,
    ready: bool,
    underflows: usize,
    filtered_fill: f64,
    smoothing: f64,
    fade_frames: u32,
    fade_out_left: u32,
    fade_in_left: u32,
    fade_start: [i16; 2],
    last_output: [i16; 2],
}

impl Playback {
    pub fn new(buffer: AudioBuffer, output_rate: f64) -> Self {
        Self {
            master_volume: 1.0,
            muted: false,
            gain: 1.0,
            gain_smoothing: (1.0 - (-1.0 / (output_rate * 0.005)).exp()) as f32,
            buffer,
            resampler: Resampler::new(INPUT_RATE, output_rate),
            ready: false,
            underflows: 0,
            filtered_fill: TARGET as f64,
            smoothing: 1.0 - (-1.0 / (output_rate * 1.5)).exp(),
            fade_frames: (output_rate * 0.005).round().max(1.0) as u32,
            fade_out_left: 0,
            fade_in_left: 0,
            fade_start: [0; 2],
            last_output: [0; 2],
        }
    }

    pub fn next_frame(&mut self) -> [i16; 2] {
        let fill = self.buffer.len();
        if !self.ready {
            if fill < TARGET || self.fade_out_left != 0 {
                return self.fade_to_silence();
            }
            self.ready = true;
            self.resampler.reset();
            self.filtered_fill = TARGET as f64;
            self.fade_in_left = self.fade_frames;
        }
        // Slow, small feedback for independent device clocks. A 200 ppm
        // offset moves equilibrium by about 67 chip frames; correction is
        // bounded to +/-0.15%. Real-time SDL synthesis bypasses this path.
        // Filter the video-sized producer bursts before applying feedback.
        self.filtered_fill += self.smoothing * (fill as f64 - self.filtered_fill);
        self.resampler
            .set_rate_correction((self.filtered_fill - TARGET as f64) * 0.000003);
        let mut missing = false;
        let pcm = self.resampler.next_frame(|| {
            self.buffer.pop().unwrap_or_else(|| {
                self.underflows += 1;
                missing = true;
                [0; 2]
            })
        });
        if missing {
            self.buffer.0.underruns.fetch_add(1, Ordering::Relaxed);
            self.ready = false;
            self.fade_out_left = self.fade_frames;
            self.fade_start = self.last_output;
            return self.fade_to_silence();
        }
        let gain = if self.muted { 0.0 } else { self.master_volume };
        self.gain += self.gain_smoothing * (gain - self.gain);
        let fade = if self.fade_in_left != 0 {
            self.fade_in_left -= 1;
            (self.fade_frames - self.fade_in_left) as f32 / self.fade_frames as f32
        } else {
            1.0
        };
        self.last_output = pcm.map(|sample| (f32::from(sample) * self.gain * fade).round() as i16);
        self.last_output
    }

    fn fade_to_silence(&mut self) -> [i16; 2] {
        self.last_output = if self.fade_out_left != 0 {
            self.fade_out_left -= 1;
            let gain = self.fade_out_left as f32 / self.fade_frames as f32;
            self.fade_start
                .map(|sample| (f32::from(sample) * gain).round() as i16)
        } else {
            [0; 2]
        };
        self.last_output
    }

    /// Fill stereo device PCM without allocating; publish output telemetry
    /// once per batch instead of contending on shared counters per sample.
    pub fn fill_interleaved(&mut self, samples: &mut [i16]) {
        assert_eq!(samples.len() % 2, 0, "stereo frames must be complete");
        let mut peak = 0u16;
        let mut full_scale = 0usize;
        for frame in samples.chunks_exact_mut(2) {
            let pcm = self.next_frame();
            frame.copy_from_slice(&pcm);
            for sample in pcm {
                peak = peak.max(sample.unsigned_abs());
                full_scale += usize::from(matches!(sample, i16::MIN | i16::MAX));
            }
        }
        self.buffer
            .0
            .output_peak
            .fetch_max(u32::from(peak), Ordering::Relaxed);
        self.buffer
            .0
            .output_full_scale
            .fetch_add(full_scale, Ordering::Relaxed);
    }

    pub fn set_master_volume(&mut self, volume: f32) {
        self.master_volume = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starvation_fades_to_silence_and_rebuffers_before_restart() {
        let buffer = AudioBuffer::default();
        buffer.push(std::iter::repeat_n([30_000; 2], TARGET + 2048));
        let mut playback = Playback::new(buffer.clone(), 48_000.0);
        let mut last = 0i16;
        for _ in 0..1000 {
            last = playback.next_frame()[0];
        }
        assert!(last > 29_000);
        for _ in 0..10_000 {
            let now = playback.next_frame()[0];
            assert!(
                (i32::from(now) - i32::from(last)).abs() < 1000,
                "hard edge during underrun"
            );
            last = now;
        }
        assert_eq!(last, 0);
        assert_eq!(buffer.stats().underruns, 1);
        buffer.push(std::iter::repeat_n([-30_000; 2], TARGET - 1));
        assert_eq!(playback.next_frame(), [0; 2]);
        buffer.push([[-30_000; 2]]);
        for _ in 0..2000 {
            let now = playback.next_frame()[0];
            assert!(
                (i32::from(now) - i32::from(last)).abs() < 1000,
                "hard edge at restart"
            );
            last = now;
        }
        assert!((i32::from(last) + 30_000).abs() < 100);
        assert_eq!(buffer.stats().underruns, 1);
        assert_eq!(buffer.stats().dropped_frames, 0);
    }

    #[test]
    fn fifty_ms_producer_stalls_survive_with_device_drift() {
        for drift in [-0.001, 0.001] {
            let buffer = AudioBuffer::default();
            let mut playback = Playback::new(buffer.clone(), 48_000.0);
            let mut produced = 0usize;
            for block in 0..20_000 {
                let time = (block + 1) as f64 * 0.005;
                // A 50 ms stall once a second, at varying phases relative to
                // the 60 Hz video clock; resume with the accumulated PCM.
                let begin = 40 + (block / 200) % 7;
                if !(begin..begin + 10).contains(&(block % 200)) {
                    let frames = (time * (1.0 + drift) * 60.0).floor();
                    let due = (frames * INPUT_RATE / 60.0).floor() as usize;
                    buffer.push(std::iter::repeat_n([123, -456], due - produced));
                    produced = due;
                }
                for _ in 0..240 {
                    playback.next_frame();
                }
            }
            assert_eq!(buffer.stats().dropped_frames, 0, "drift {drift}");
            assert_eq!(buffer.stats().underruns, 0, "drift {drift}");
        }
    }

    #[test]
    fn batch_counters_distinguish_full_scale_pcm_from_starvation() {
        let buffer = AudioBuffer::default();
        buffer.push(std::iter::repeat_n([i16::MIN, i16::MAX], TARGET + 1024));
        let mut playback = Playback::new(buffer.clone(), INPUT_RATE);
        playback.fill_interleaved(&mut [0; 2048]);
        let stats = buffer.stats();
        assert_eq!(stats.input_peak, 32768);
        assert_eq!(stats.output_peak, 32768);
        assert!(stats.input_full_scale_samples > 0 && stats.output_full_scale_samples > 0);
        assert_eq!(stats.underruns, 0);
    }

    #[test]
    fn volume_and_mute_ramp_without_clipping() {
        let buffer = AudioBuffer::default();
        buffer.push(std::iter::repeat_n([30_000, -30_000], 8192));
        let mut playback = Playback::new(buffer, 48_000.0);
        let mut previous = [0; 2];
        for _ in 0..1000 {
            previous = playback.next_frame();
        }
        playback.set_master_volume(0.5);
        let first = playback.next_frame();
        assert!((i32::from(first[0]) - i32::from(previous[0])).abs() < 200);
        for _ in 0..2000 {
            previous = playback.next_frame();
        }
        assert!((i32::from(previous[0]) - 15_000).abs() < 10);
        playback.set_muted(true);
        for _ in 0..4000 {
            playback.buffer.push([[30_000, -30_000]; 2]);
            previous = playback.next_frame();
        }
        assert_eq!(previous, [0; 2]);
    }

    #[test]
    fn one_percent_mismatch_is_reported_instead_of_changing_pitch_beyond_the_limit() {
        // Playback deliberately cannot hide a sustained 1% producer error
        // behind a +/-0.15% pitch correction. Live SDL uses device synthesis.
        for ratio in [0.99, 1.01] {
            let buffer = AudioBuffer::default();
            buffer.push(std::iter::repeat_n([123, -456], TARGET));
            let mut playback = Playback::new(buffer.clone(), 48_000.0);
            let mut produced = 0;
            for block in 1..=12_000 {
                let frames = (f64::from(block) * 0.005 * 60.0).floor();
                let due = (frames * INPUT_RATE / 60.0 * ratio).floor() as usize;
                buffer.push(std::iter::repeat_n([123, -456], due - produced));
                produced = due;
                for _ in 0..240 {
                    playback.next_frame();
                }
                let correction = playback.resampler.step / playback.resampler.nominal_step - 1.0;
                assert!(correction.abs() <= 0.001500000001);
            }
            let stats = buffer.stats();
            assert!(
                stats.underruns > 0 || stats.dropped_frames > 0,
                "ratio {ratio}"
            );
        }
    }

    #[test]
    fn device_drift_tracks_target_without_drops_or_gaps() {
        // Five minutes each, clocks up to 1400 ppm apart, including a sign
        // reversal. Producer delivers video-sized bursts, consumer 5 ms blocks.
        for drift in [-0.0014, -0.001, 0.001, 0.0014] {
            let buffer = AudioBuffer::default();
            let mut playback = Playback::new(buffer.clone(), 48_000.0);
            let mut produced = 0usize;
            let mut low = usize::MAX;
            let mut high = 0;
            for block in 0..60_000 {
                let time = (block + 1) as f64 * 0.005;
                let effective_time = if time <= 150.0 {
                    time * (1.0 + drift)
                } else {
                    150.0 * (1.0 + drift) + (time - 150.0) * (1.0 - drift)
                };
                let video_frames = (effective_time * 60.0).floor();
                let due = (video_frames * INPUT_RATE / 60.0).floor() as usize;
                buffer.push(std::iter::repeat_n([123, -456], due - produced));
                produced = due;
                for _ in 0..240 {
                    playback.next_frame();
                }
                if block > 2000 {
                    low = low.min(buffer.len());
                    high = high.max(buffer.len());
                }
            }
            assert_eq!(buffer.0.drops.load(Ordering::Relaxed), 0, "drift {drift}");
            assert_eq!(playback.underflows, 0, "drift {drift}");
            // Fill is sampled after a 5 ms block. The 1.5 s smoothing
            // allows a larger transient at clock reversal; retain a bounded
            // +/-18 ms envelope while requiring zero drops and underflows.
            let midpoint = TARGET as f64 / INPUT_RATE - 0.0025;
            assert!(
                low > (INPUT_RATE * (midpoint - 0.018)) as usize
                    && high < (INPUT_RATE * (midpoint + 0.018)) as usize,
                "drift {drift}: fill {low}..{high}"
            );
        }
    }
}
