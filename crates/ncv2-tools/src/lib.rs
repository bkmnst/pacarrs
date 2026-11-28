//! Shared helpers for the developer tools.

use std::path::Path;

use anyhow::{Context, Result, bail};

/// Write packed `0x00RRGGBB` pixels as an RGB PNG.
pub fn write_png(path: &Path, width: usize, height: usize, pixels: &[u32]) -> Result<()> {
    let file =
        std::fs::File::create(path).with_context(|| format!("creating {}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    let data: Vec<u8> = pixels
        .iter()
        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
        .collect();
    writer.write_image_data(&data)?;
    Ok(())
}

/// Read an 8-bit RGB or RGBA PNG as packed `0x00RRGGBB` pixels.
pub fn read_png(path: &Path) -> Result<(usize, usize, Vec<u32>)> {
    let file = std::fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut reader = png::Decoder::new(std::io::BufReader::new(file)).read_info()?;
    let mut buf = vec![0; reader.output_buffer_size().context("PNG too large")?];
    let info = reader.next_frame(&mut buf)?;
    if info.bit_depth != png::BitDepth::Eight
        || !matches!(info.color_type, png::ColorType::Rgb | png::ColorType::Rgba)
    {
        bail!(
            "{}: unsupported PNG format {:?} {:?}",
            path.display(),
            info.color_type,
            info.bit_depth
        );
    }
    let channels = info.color_type.samples();
    let pixels = buf[..info.buffer_size()]
        .chunks_exact(channels)
        .map(|p| (u32::from(p[0]) << 16) | (u32::from(p[1]) << 8) | u32::from(p[2]))
        .collect();
    Ok((info.width as usize, info.height as usize, pixels))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_round_trip() {
        let path = std::env::temp_dir().join(format!("ncv2-tools-{}.png", std::process::id()));
        let pixels = vec![0x00ff_0000, 0x0000_ff00, 0x0000_00ff, 0x0012_3456];
        write_png(&path, 2, 2, &pixels).unwrap();
        let (w, h, back) = read_png(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!((w, h, back), (2, 2, pixels));
    }
}
