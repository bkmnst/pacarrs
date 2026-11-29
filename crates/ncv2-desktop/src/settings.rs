//! Portable user settings beside the application.

use std::path::{Path, PathBuf};

use ncv2_input::Bindings;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// ROM zip or directory; `None` uses `./roms` (Pac-Man Arrangement also
    /// searches beside its executable).
    pub rom_path: Option<PathBuf>,
    pub fullscreen: bool,
    pub vsync: bool,
    pub aspect_mode: String,
    pub scaling: String,
    pub rotation: u16,
    pub scanlines: f32,
    /// Optional frontend CRT postprocessing.
    pub crt: bool,
    pub bezel_path: Option<PathBuf>,
    pub stick_mode: ncv2_input::StickMode,
    pub stick_deadzone: f32,
    /// Only scale by whole multiples (sharp pixels, may letterbox more).
    pub integer_scaling: bool,
    /// Initial window size as a multiple of the 224x288 display.
    pub window_scale: u32,
    pub audio: bool,
    pub audio_pitch: ncv2_audio::AudioPitch,
    /// Present one speculative frame ahead; headless runs always disable it.
    pub run_ahead: bool,
    pub bindings: Bindings,
    pub fix_ghost_names: bool,
    pub skip_intro: bool,
    pub rumble: bool,
    pub volume: u16,
    pub muted: bool,
    /// Operator free-play option applied when a game window opens.
    pub free_play: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            rom_path: None,
            fullscreen: false,
            vsync: !cfg!(target_os = "macos"),
            aspect_mode: "pixel_7_9".into(),
            scaling: "integer".into(),
            rotation: 90,
            scanlines: 0.0,
            crt: false,
            bezel_path: None,
            stick_mode: ncv2_input::StickMode::FourWay,
            stick_deadzone: 0.35,
            integer_scaling: true,
            window_scale: 3,
            audio: true,
            audio_pitch: ncv2_audio::AudioPitch::Arcade,
            run_ahead: false,
            bindings: Bindings::default(),
            fix_ghost_names: true,
            skip_intro: false,
            rumble: true,
            volume: 100,
            muted: false,
            free_play: true,
        }
    }
}

impl Settings {
    /// Beside the executable, or outside its macOS `.app` bundle.
    pub fn default_path() -> Option<PathBuf> {
        let executable = std::env::current_exe().ok()?;
        Some(data_directory(&executable)?.join("settings.toml"))
    }

    /// Load settings; a missing file yields defaults.  A malformed file is
    /// reported and replaced by defaults, and the returned flag is `false` so
    /// the caller does not overwrite the user's file.
    pub fn load(path: &Path) -> (Settings, bool) {
        match std::fs::read_to_string(path) {
            Ok(text) => match toml::from_str(&text) {
                Ok(settings) => (settings, true),
                Err(e) => {
                    eprintln!("warning: ignoring malformed {}: {e}", path.display());
                    (Settings::default(), false)
                }
            },
            Err(_) => (Settings::default(), true),
        }
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, toml::to_string_pretty(self)?)?;
        Ok(())
    }
}

fn data_directory(executable: &Path) -> Option<&Path> {
    let directory = executable.parent()?;
    if directory.file_name().is_some_and(|name| name == "MacOS")
        && let Some(contents) = directory.parent()
        && contents.file_name().is_some_and(|name| name == "Contents")
        && let Some(bundle) = contents.parent()
        && bundle
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("app"))
    {
        return bundle.parent();
    }
    Some(directory)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_defaults_and_explicit_enhancements_round_trip() {
        let settings: Settings = toml::from_str("").unwrap();
        assert!(settings.fix_ghost_names);
        assert!(!settings.run_ahead);
        assert!(!settings.skip_intro);
        assert!(settings.rumble);
        let configured = Settings {
            fix_ghost_names: false,
            run_ahead: true,
            skip_intro: true,
            rumble: false,
            ..settings
        };
        assert_eq!(
            toml::from_str::<Settings>(&toml::to_string(&configured).unwrap()).unwrap(),
            configured
        );
    }

    #[test]
    fn audio_pitch_defaults_and_round_trips() {
        use ncv2_audio::AudioPitch;
        assert_eq!(AudioPitch::default(), AudioPitch::Arcade);
        assert_eq!(
            toml::from_str::<Settings>("").unwrap().audio_pitch,
            AudioPitch::Arcade
        );
        for (name, pitch) in [
            ("arcade", AudioPitch::Arcade),
            ("gba", AudioPitch::ConsoleGba),
        ] {
            let settings: Settings = toml::from_str(&format!("audio_pitch = \"{name}\"")).unwrap();
            assert_eq!(settings.audio_pitch, pitch);
            let saved = toml::to_string(&settings).unwrap();
            assert!(saved.contains(&format!("audio_pitch = \"{name}\"")));
            assert_eq!(
                toml::from_str::<Settings>(&saved).unwrap().audio_pitch,
                pitch
            );
        }
        assert!(toml::from_str::<Settings>("audio_pitch = \"unknown\"").is_err());
    }

    #[test]
    fn portable_paths_stay_outside_the_bundle_and_ignore_working_directory() {
        assert_eq!(
            data_directory(Path::new(
                "/games/Pac-Man Arrangement.app/Contents/MacOS/pacman-arrangement"
            )),
            Some(Path::new("/games"))
        );
        assert_eq!(
            data_directory(Path::new(
                "/games/Pac-Man Arrangement.APP/Contents/MacOS/pacman-arrangement"
            )),
            Some(Path::new("/games"))
        );
        assert_eq!(
            data_directory(Path::new("/games/pacman-arrangement")),
            Some(Path::new("/games"))
        );
        assert_eq!(
            data_directory(Path::new("/games/not-a-bundle.app/bin/pacman-arrangement")),
            Some(Path::new("/games/not-a-bundle.app/bin"))
        );
    }

    #[test]
    fn vsync_defaults_are_platform_specific_and_explicit_values_win() {
        let default = !cfg!(target_os = "macos");
        assert_eq!(Settings::default().vsync, default);
        assert_eq!(toml::from_str::<Settings>("").unwrap().vsync, default);
        for value in [true, false] {
            let settings: Settings = toml::from_str(&format!("vsync = {value}")).unwrap();
            assert_eq!(settings.vsync, value);
            let saved = toml::to_string(&settings).unwrap();
            assert_eq!(toml::from_str::<Settings>(&saved).unwrap().vsync, value);
        }
    }

    #[test]
    fn round_trip_and_partial_files() {
        let path = std::env::temp_dir().join(format!("ncv2-settings-{}.toml", std::process::id()));
        let settings = Settings {
            fullscreen: true,
            window_scale: 2,
            run_ahead: true,
            ..Default::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(Settings::load(&path), (settings, true));
        std::fs::write(&path, "fullscreen = true\n").unwrap();
        let (partial, _) = Settings::load(&path);
        assert!(partial.fullscreen && partial.integer_scaling);
        assert!(!partial.run_ahead);
        std::fs::write(&path, "fullscreen = [").unwrap();
        assert_eq!(Settings::load(&path), (Settings::default(), false));
        std::fs::remove_file(&path).unwrap();
    }
}
