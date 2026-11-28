//! Device output drains bounded, emulated-time stereo PCM and resamples it.

use anyhow::{Context, Result, bail};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
pub use ncv2_audio::playback::{AudioBuffer, Playback};

pub struct AudioOutput {
    _stream: cpal::Stream,
}

impl std::fmt::Debug for AudioOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AudioOutput").finish_non_exhaustive()
    }
}

pub fn start(buffer: AudioBuffer) -> Result<AudioOutput> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .context("no audio output device")?;
    let config = device.default_output_config()?;
    let format = config.sample_format();
    let config: cpal::StreamConfig = config.into();
    let channels = usize::from(config.channels);
    let mut playback = Playback::new(buffer, f64::from(config.sample_rate));
    let mut next = move || playback.next_frame();
    let error = |e| eprintln!("audio stream error: {e}");
    let stream = match format {
        cpal::SampleFormat::F32 => device.build_output_stream(
            config,
            move |data: &mut [f32], _| {
                for frame in data.chunks_mut(channels) {
                    let [l, r] = next();
                    for (i, out) in frame.iter_mut().enumerate() {
                        *out = f32::from(if i % 2 == 0 { l } else { r }) / 32768.0;
                    }
                }
            },
            error,
            None,
        )?,
        cpal::SampleFormat::I16 => device.build_output_stream(
            config,
            move |data: &mut [i16], _| {
                for frame in data.chunks_mut(channels) {
                    let [l, r] = next();
                    for (i, out) in frame.iter_mut().enumerate() {
                        *out = if i % 2 == 0 { l } else { r };
                    }
                }
            },
            error,
            None,
        )?,
        other => bail!("unsupported audio sample format {other:?}"),
    };
    stream.play()?;
    Ok(AudioOutput { _stream: stream })
}
