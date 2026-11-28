//! Exercise real CLI storage resolution from a copied .app-shaped binary.
#![cfg(feature = "frontend")]
use std::{
    fs,
    path::PathBuf,
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn headless_eeprom_lives_beside_bundle_independently_of_working_directory() {
    let Some(roms) = ncv2_rom::rom_path_from_env() else {
        return;
    };
    let roms = fs::canonicalize(roms).expect("NCV2_ROM_PATH must exist");
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let fixture = Fixture(
        std::env::temp_dir().join(format!("ncv2-portable-{}-{unique}", std::process::id())),
    );
    let app_folder = fixture.0.join("application");
    let bundle_bin = app_folder.join("Pac-Man Arrangement.app/Contents/MacOS");
    let working = fixture.0.join("unrelated-working-directory");
    fs::create_dir_all(&bundle_bin).unwrap();
    fs::create_dir_all(&working).unwrap();
    let executable = bundle_bin.join(format!(
        "pacman-arrangement{}",
        std::env::consts::EXE_SUFFIX
    ));
    fs::copy(env!("CARGO_BIN_EXE_pacman-arrangement"), &executable).unwrap();
    let eeprom = app_folder.join("pacman-arrangement.eeprom");
    // Prove default READ resolution before running anything that can save.
    // If it regresses to an OS config directory, frame zero cannot write there.
    fs::write(&eeprom, [0]).unwrap();
    let output = Command::new(&executable)
        .current_dir(&working)
        .args(["--headless", "0", "--roms"])
        .arg(&roms)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains(&eeprom.display().to_string()), "{stderr}");
    assert!(stderr.contains("expected a 2048-byte EEPROM"), "{stderr}");
    // Now allow one complete board frame and verify the save stays portable.
    fs::write(&eeprom, [0xff; 0x800]).unwrap();
    let output = Command::new(&executable)
        .current_dir(&working)
        .args(["--headless", "1", "--roms"])
        .arg(&roms)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::metadata(&eeprom).unwrap().len(), 0x800);
    assert!(!bundle_bin.join("pacman-arrangement.eeprom").exists());
    assert!(!working.join("pacman-arrangement.eeprom").exists());
    assert!(!working.join("settings.toml").exists());
}
