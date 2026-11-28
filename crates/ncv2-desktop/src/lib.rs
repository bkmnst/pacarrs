//! Shared desktop presentation for the ND-1 front ends.

#[cfg(feature = "audio")]
pub mod audio;
#[cfg(feature = "gamepad")]
mod gamepad;
#[cfg(feature = "window")]
mod present;
mod settings;
#[cfg(feature = "window")]
mod window;

pub use settings::Settings;
#[cfg(feature = "window")]
pub use window::{WindowIdentity, run_window, run_window_timed};

use anyhow::{Context, Result};
use ncv2_graphics::Frame;

pub fn write_png(path: &std::path::Path, frame: &Frame<u32>) -> Result<()> {
    let file =
        std::fs::File::create(path).with_context(|| format!("creating {}", path.display()))?;
    let mut encoder = png::Encoder::new(
        std::io::BufWriter::new(file),
        frame.width as u32,
        frame.height as u32,
    );
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let data: Vec<u8> = frame
        .pixels
        .iter()
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
        .collect();
    encoder.write_header()?.write_image_data(&data)?;
    Ok(())
}
