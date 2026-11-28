//! Time native rendering against local captures without including ROM loading.
use ncv2_graphics::{PixelFormat, RenderScratch, capture::Capture, render_native_into};
use std::{
    hint::black_box,
    path::{Path, PathBuf},
    time::Instant,
};

fn captures(root: &Path, paths: &mut Vec<PathBuf>) -> std::io::Result<()> {
    if root.join("video-state.txt").is_file() {
        paths.push(root.to_owned());
        return Ok(());
    }
    for entry in std::fs::read_dir(root)? {
        let path = entry?.path();
        if path.is_dir() {
            captures(&path, paths)?;
        }
    }
    Ok(())
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let rom_path = ncv2_rom::rom_path_from_env().ok_or("set NCV2_ROM_PATH")?;
    let root = std::env::var_os("NCV2_CAPTURES").ok_or("set NCV2_CAPTURES")?;
    let rounds: usize = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "20".into())
        .parse()?;
    let (roms, _) = ncv2_rom::RomSet::load(&rom_path)?;
    let mut paths = Vec::new();
    captures(Path::new(&root), &mut paths)?;
    paths.sort();
    let states = paths
        .iter()
        .map(|p| Capture::load(p).map(|c| c.video))
        .collect::<Result<Vec<_>, _>>()?;
    if states.is_empty() || rounds == 0 {
        return Err("need captures and at least one round".into());
    }
    let mut scratch = RenderScratch::default();
    let mut pixels = Vec::new();
    for state in &states {
        pixels.resize(state.width * state.height, 0);
        render_native_into(
            state,
            &roms.graphics,
            &mut scratch,
            PixelFormat::Argb8888,
            &mut pixels,
        );
    }
    let start = Instant::now();
    for _ in 0..rounds {
        for state in &states {
            pixels.resize(state.width * state.height, 0);
            render_native_into(
                state,
                black_box(&roms.graphics),
                &mut scratch,
                PixelFormat::Argb8888,
                black_box(&mut pixels),
            );
            black_box(&pixels);
        }
    }
    let frames = rounds * states.len();
    println!(
        "{frames} frames, {:.3} s, {:.3} ms/frame",
        start.elapsed().as_secs_f64(),
        start.elapsed().as_secs_f64() * 1000.0 / frames as f64
    );
    Ok(())
}
