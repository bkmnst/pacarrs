//! Pixel-exact comparison of the native renderer against MAME screenshots.
//!
//! Requires `NCV2_ROM_PATH` (the ROM set) and `NCV2_CAPTURES` (a directory
//! tree of captures from `tools/mame/capture.lua`).  Without them the test
//! prints a notice and passes.

use std::path::{Path, PathBuf};

use ncv2_graphics::capture::Capture;
use ncv2_graphics::render_screen;

fn find_captures(root: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut entries: Vec<_> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            if path.join("video-state.txt").exists() && path.join("mame-reference.png").exists() {
                out.push(path);
            } else {
                find_captures(&path, out);
            }
        }
    }
}

fn decode_png(path: &Path) -> (usize, usize, Vec<u32>) {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    let channels = info.color_type.samples();
    assert_eq!(info.bit_depth, png::BitDepth::Eight);
    let pixels = buf[..info.buffer_size()]
        .chunks_exact(channels)
        .map(|p| (u32::from(p[0]) << 16) | (u32::from(p[1]) << 8) | u32::from(p[2]))
        .collect();
    (info.width as usize, info.height as usize, pixels)
}

#[test]
fn native_render_matches_mame_screenshots() {
    let (Some(rom_path), Some(capture_root)) = (
        ncv2_rom::rom_path_from_env(),
        std::env::var_os("NCV2_CAPTURES").map(PathBuf::from),
    ) else {
        eprintln!("NCV2_ROM_PATH / NCV2_CAPTURES not set; skipping");
        return;
    };
    let (roms, _) = ncv2_rom::RomSet::load(&rom_path).unwrap();
    let mut dirs = Vec::new();
    find_captures(&capture_root, &mut dirs);
    assert!(
        !dirs.is_empty(),
        "no captures under {}",
        capture_root.display()
    );

    let mut failures = Vec::new();
    for dir in &dirs {
        let capture = Capture::load(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
        let (frame, warnings) = render_screen(&capture.video, &roms.graphics);
        let (w, h, reference) = decode_png(&capture.reference_png());
        assert_eq!((w, h), (frame.width, frame.height), "{}", dir.display());
        let diff = frame
            .pixels
            .iter()
            .zip(&reference)
            .filter(|(a, b)| a != b)
            .count();
        eprintln!(
            "{}: {diff} / {} pixels differ {warnings:?}",
            dir.display(),
            reference.len()
        );
        if diff != 0 {
            failures.push(format!("{} ({diff} px)", dir.display()));
        }
    }
    assert!(failures.is_empty(), "mismatching captures: {failures:#?}");
}
