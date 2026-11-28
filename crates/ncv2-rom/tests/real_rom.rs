//! Integration tests against the user's real ROM set.
//!
//! These run only when `NCV2_ROM_PATH` points at an `ncv2.zip` (or a
//! directory containing the set); otherwise they print a notice and pass.

use ncv2_rom::{RomSet, rom_path_from_env};

fn load() -> Option<RomSet> {
    let Some(path) = rom_path_from_env() else {
        eprintln!("NCV2_ROM_PATH not set; skipping real-ROM test");
        return None;
    };
    let (roms, report) = RomSet::load(&path).expect("ROM set loads");
    assert!(report.is_complete());
    Some(roms)
}

#[test]
fn identifies_world_set_and_reset_vectors() {
    let Some(roms) = load() else { return };
    assert_eq!(roms.spec.name, "ncv2");
    // Verified: SSP at the top of shared RAM, entry point 0x2000.
    assert_eq!(roms.reset_vectors(), (0x0041_0000, 0x0000_2000));
    // Verified: the boot code at 0x2000 is `lea (pc,0x200a),a0; jmp 0x17894`.
    assert_eq!(roms.main_u16(0x2000), Some(0x41fa));
    assert_eq!(roms.main_u16(0x2004), Some(0x4ef9));
    assert_eq!(roms.main_u32(0x2006), Some(0x0001_7894));
}

#[test]
fn graphics_reloads_mirror_each_chip() {
    let Some(roms) = load() else { return };
    let g = &roms.graphics;
    assert_eq!(g.len(), 0x80_0000);
    assert_eq!(g[0x00_0000..0x20_0000], g[0x20_0000..0x40_0000]);
    assert_eq!(g[0x40_0000..0x60_0000], g[0x60_0000..0x80_0000]);
    assert_ne!(g[0x00_0000..0x20_0000], g[0x40_0000..0x60_0000]);
}

#[test]
fn program_contains_collection_strings() {
    let Some(roms) = load() else { return };
    let find = |needle: &[u8]| roms.maincpu.windows(needle.len()).any(|w| w == needle);
    for title in [
        &b"ORG \"PACMAN\" OPTIONS"[..],
        b"ARG \"DIGDUG\" OPTIONS",
        b"NEW RALLY-X",
        b"GAME SELECT",
    ] {
        assert!(find(title), "missing {}", String::from_utf8_lossy(title));
    }
}
