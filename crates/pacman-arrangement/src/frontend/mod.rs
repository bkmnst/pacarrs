//! Front end shared by the shipped binary and the development example.

use pacman_arrangement::core_api::input;
mod presentation;
mod storage;
mod wav;

use std::any::Any;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, anyhow, bail, ensure};
use ncv2_core::system::Tasks;
#[cfg(not(feature = "sdl3"))]
use ncv2_core::system::frame;
#[cfg(not(feature = "sdl3"))]
use ncv2_desktop::run_window_timed;
use ncv2_desktop::{Settings, write_png};
use ncv2_graphics::Frame;
use ncv2_rom::RomSet;
use pacman_arrangement::boot;

use self::input::Controls;
use self::storage::{Eeprom, read_eeprom, save_eeprom};
use pacman_arrangement::PacmanArrangementCore;

pub static FRAME: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

const USAGE: &str = "Usage: pacman-arrangement [--roms PATH] [--settings FILE] [--eeprom FILE]
                         [--headless N [--inputs FILE] [--snapshot FRAME FILE]...]

  --roms PATH        ncv2.zip or ROM directory (default: NCV2_ROM_PATH)
  --settings FILE    desktop config (also sets the default EEPROM directory)
  --eeprom FILE      override pacman-arrangement.eeprom beside the config
  --headless N       run N frames without a window
  --no-audio         disable device playback (sound still advances)
  --wav FILE         write 85,333 Hz stereo PCM (--headless required)
  --record FILE      record actual per-frame inputs for replay; the starting
                     EEPROM is written beside it as FILE.eeprom
  --free-play on|off set the operator free-play option (saved in the EEPROM);
                     windowed sessions default to settings.toml free_play (on),
                     headless runs leave the EEPROM unchanged
  --dumps DIR        hybrid mismatch dump directory
  --inputs FILE      script lines: FRAME P1_HEX P2_HEX COINS_HEX [SERVICE_0_OR_1]
  --snapshot N FILE  write a PNG after frame N (0 = boot state, repeatable)";

#[derive(Default)]
struct Options {
    no_audio: bool,
    wav: Option<PathBuf>,
    roms: Option<PathBuf>,
    settings: Option<PathBuf>,
    eeprom: Option<PathBuf>,
    frames: Option<u64>,
    inputs: Option<PathBuf>,
    record: Option<PathBuf>,
    dumps: Option<PathBuf>,
    snapshots: Vec<(u64, PathBuf)>,
    free_play: Option<bool>,
}

/// EEPROM byte of the operator free-play option, validated at reset.
const FREE_PLAY_EEPROM: usize = 0x2b;

fn parse_options() -> Result<Option<Options>> {
    let mut options = Options::default();
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        let name = arg.to_str().context("option must be valid UTF-8")?;
        let mut value = || args.next().with_context(|| format!("{name} needs a value"));
        match name {
            "--no-audio" => options.no_audio = true,
            "--wav" => options.wav = Some(value()?.into()),
            "--roms" => options.roms = Some(value()?.into()),
            "--settings" => options.settings = Some(value()?.into()),
            "--eeprom" => options.eeprom = Some(value()?.into()),
            "--headless" => options.frames = Some(frame_number(value()?)?),
            "--record" => options.record = Some(value()?.into()),
            "--free-play" => {
                options.free_play = Some(match value()?.to_str() {
                    Some("on") => true,
                    Some("off") => false,
                    _ => anyhow::bail!("--free-play takes on or off"),
                })
            }
            "--dumps" => options.dumps = Some(value()?.into()),
            "--inputs" => options.inputs = Some(value()?.into()),
            "--snapshot" => options
                .snapshots
                .push((frame_number(value()?)?, value()?.into())),
            "-h" | "--help" => {
                println!("{USAGE}");
                return Ok(None);
            }
            _ => bail!("unknown option {name:?}\n\n{USAGE}"),
        }
    }
    if let Some(frames) = options.frames {
        ensure!(
            options.snapshots.iter().all(|(at, _)| *at <= frames),
            "snapshot frame is past the end of the headless run"
        );
    } else {
        ensure!(
            options.inputs.is_none() && options.snapshots.is_empty() && options.wav.is_none(),
            "--inputs, --snapshot and --wav require --headless"
        );
    }
    Ok(Some(options))
}

fn frame_number(arg: OsString) -> Result<u64> {
    let n = arg
        .to_str()
        .and_then(|s| s.parse::<u64>().ok())
        .with_context(|| format!("expected a nonnegative frame number, got {arg:?}"))?;
    Ok(n)
}

pub struct Session {
    title: &'static str,
    options: Options,
    settings: Settings,
    writable_settings: Option<PathBuf>,
    #[cfg(feature = "sdl3")]
    data_directory: PathBuf,
    core: PacmanArrangementCore,
    frames: u64,
    program: pacman_arrangement::program::Program,
    enhancements: pacman_arrangement::enhancements::Enhancements,
    live_enhancements: bool,
    practice: bool,
    presentation: presentation::Presentation,
    committed_eeprom: Eeprom,
    recording: Option<fs::File>,
    crash_inputs: Vec<Controls>,
    boot_eeprom: Eeprom,
    crash_directory: PathBuf,
    dumps: PathBuf,
}

impl Session {
    #[allow(dead_code)] // Used by the dev hybrid example.
    pub fn dumps(&self) -> PathBuf {
        self.dumps.clone()
    }
    /// Native executable only. The hybrid example calls `run` and keeps
    /// synchronous sound even when built with the SDL frontend.
    #[allow(dead_code)] // Shared frontend is also compiled by the hybrid example.
    pub fn run_native(&mut self, tasks: &mut dyn Tasks, roms: &RomSet) -> Result<()> {
        self.run_inner(tasks, roms, true)
    }
    #[allow(dead_code)] // Hybrid example entry point.
    pub fn run(&mut self, tasks: &mut dyn Tasks, roms: &RomSet) -> Result<()> {
        self.run_inner(tasks, roms, false)
    }
    fn run_inner(&mut self, tasks: &mut dyn Tasks, roms: &RomSet, _realtime: bool) -> Result<()> {
        if let Some(frames) = self.options.frames {
            return self.run_headless(tasks, roms, frames);
        }
        self.live_enhancements = _realtime;
        #[cfg(feature = "sdl3")]
        {
            struct Adapter<'a> {
                session: &'a mut Session,
                tasks: &'a mut dyn Tasks,
                roms: &'a RomSet,
                realtime: bool,
            }
            impl ncv2_sdl3::Game for Adapter<'_> {
                fn osd_font(&self) -> ncv2_osd::RomFont {
                    ncv2_osd::RomFont::new(self.roms)
                }
                fn osd_menu(&self) -> ncv2_osd::OsdMenu {
                    use ncv2_osd::Setting::*;
                    let s = &self.session.settings;
                    let mut values = ncv2_osd::Settings::default();
                    for (setting, value) in [
                        (Aspect, u16::from(s.aspect_mode == "crt_3_4")),
                        (Scaling, u16::from(s.scaling == "smooth")),
                        (Rotation, s.rotation / 90),
                        (Crt, u16::from(s.crt)),
                        (VSync, u16::from(s.vsync)),
                        (RunAhead, u16::from(s.run_ahead)),
                        (Volume, s.volume),
                        (Mute, u16::from(s.muted)),
                        (
                            Pitch,
                            u16::from(s.audio_pitch == ncv2_audio::AudioPitch::ConsoleGba),
                        ),
                        (FixGhostNames, u16::from(s.fix_ghost_names)),
                        (SkipIntro, u16::from(s.skip_intro)),
                        (Rumble, u16::from(s.rumble)),
                    ] {
                        values.set(setting, value);
                    }
                    let mut menu = ncv2_osd::OsdMenu::new(values);
                    menu.set_track_count(677);
                    if let Ok(dips) = ncv2_osd::DipOptions::pacman_arrangement(self.roms) {
                        menu.set_dips(dips, self.session.core.eeprom());
                    }
                    menu
                }
                fn osd_action(&mut self, action: &ncv2_osd::OsdAction) -> Result<()> {
                    use ncv2_osd::{OsdAction, Setting};
                    match *action {
                        OsdAction::Restart => self.session.restart(self.roms)?,
                        OsdAction::SelectStage(stage) if self.realtime => {
                            ensure!(
                                matches!(stage, 1 | 3 | 7 | 11 | 15 | 19 | 23),
                                "invalid practice stage"
                            );
                            self.session.practice = true;
                            self.session.restart(self.roms)?;
                            self.session.enhancements.stage = Some(stage);
                            self.session.presentation.wait_for_round();
                        }
                        OsdAction::EepromChanged(change) => {
                            change
                                .apply(self.session.core.machine_mut().eeprom.as_mut())
                                .map_err(|e| anyhow!("invalid DIP: {e:?}"))?;
                            self.session.restart(self.roms)?;
                            if change.offset == 0x2a {
                                self.session.settings.free_play = change.value != 0;
                                if let Some(path) = &self.session.writable_settings {
                                    self.session.settings.save(path)?;
                                }
                            }
                        }
                        OsdAction::SettingChanged { setting, value } => {
                            let s = &mut self.session.settings;
                            match setting {
                                Setting::Aspect => {
                                    s.aspect_mode =
                                        if value == 0 { "pixel_7_9" } else { "crt_3_4" }.into()
                                }
                                Setting::Scaling => {
                                    s.scaling = if value == 0 { "integer" } else { "smooth" }.into()
                                }
                                Setting::Rotation => s.rotation = value * 90,
                                Setting::Crt => s.crt = value != 0,
                                Setting::VSync => s.vsync = value != 0,
                                Setting::RunAhead => s.run_ahead = value != 0,
                                Setting::Volume => s.volume = value,
                                Setting::Mute => s.muted = value != 0,
                                Setting::Pitch => {
                                    s.audio_pitch = if value == 0 {
                                        ncv2_audio::AudioPitch::Arcade
                                    } else {
                                        ncv2_audio::AudioPitch::ConsoleGba
                                    }
                                }
                                Setting::FixGhostNames => s.fix_ghost_names = value != 0,
                                Setting::SkipIntro => s.skip_intro = value != 0,
                                Setting::Rumble => s.rumble = value != 0,
                                _ => {}
                            }
                            if let Some(path) = &self.session.writable_settings {
                                s.save(path)?;
                            }
                        }
                        _ => {}
                    }
                    Ok(())
                }
                fn presentation_ready(&self) -> bool {
                    self.session.presentation.ready()
                }
                fn rumble(&mut self) -> bool {
                    std::mem::take(&mut self.session.enhancements.haptic)
                        && self.session.settings.rumble
                }

                fn step(
                    &mut self,
                    inputs: ncv2_input::CabinetInputs,
                ) -> Result<std::time::Duration> {
                    let clocks = self.session.step(self.tasks, inputs.into(), self.roms)?;
                    Ok(std::time::Duration::from_secs_f64(
                        clocks as f64 / 6_144_000.0,
                    ))
                }
                fn take_realtime_audio(
                    &mut self,
                    output_rate: f64,
                ) -> Option<ncv2_audio::realtime::RealtimeEngine> {
                    if self.realtime {
                        self.session.core.take_realtime_audio(output_rate)
                    } else {
                        None
                    }
                }
                fn render(&mut self, pixels: &mut [u32]) {
                    self.session.core.render_native(
                        self.roms,
                        ncv2_graphics::PixelFormat::Argb8888,
                        pixels,
                    );
                }
                fn render_with_lookahead(
                    &mut self,
                    pixels: &mut [u32],
                    run_ahead: bool,
                ) -> Result<()> {
                    self.session.core.render_native_with_policy(
                        self.roms,
                        ncv2_graphics::PixelFormat::Argb8888,
                        pixels,
                        run_ahead,
                        if self.realtime {
                            Some(&self.session.enhancements)
                        } else {
                            None
                        },
                    )
                }
                fn drain_audio(&mut self) -> Vec<[i16; 2]> {
                    self.session.core.drain_audio()
                }
            }
            let title = self.title;
            let enabled = self.settings.audio && !self.options.no_audio;
            let settings = ncv2_sdl3::Settings {
                bindings: self.settings.bindings.clone(),
                screenshots: self.data_directory.join("screenshots"),
                bezel_path: self.settings.bezel_path.as_ref().map(|path| {
                    if path.is_absolute() {
                        path.clone()
                    } else {
                        self.data_directory.join(path)
                    }
                }),
                rotation: self.settings.rotation,
                square_pixels: self.settings.aspect_mode == "pixel_7_9",
                smooth: self.settings.scaling == "smooth",
                crt: self.settings.crt,
                fullscreen: self.settings.fullscreen,
                vsync: self.settings.vsync,
                run_ahead: self.settings.run_ahead,
                stick_mode: self.settings.stick_mode,
                stick_deadzone: self.settings.stick_deadzone,
            };
            ncv2_sdl3::run(
                &mut Adapter {
                    session: self,
                    tasks,
                    roms,
                    realtime: _realtime,
                },
                title,
                enabled,
                &settings,
            )
        }
        #[cfg(not(feature = "sdl3"))]
        {
            #[cfg(feature = "audio")]
            let buffer = ncv2_desktop::audio::AudioBuffer::default();
            #[cfg(feature = "audio")]
            let _audio = if self.settings.audio && !self.options.no_audio {
                ncv2_desktop::audio::start(buffer.clone())
                    .map_err(|error| eprintln!("audio disabled: {error:#}"))
                    .ok()
            } else {
                None
            };
            let title = self.title;
            let settings_path = self.writable_settings.clone();
            run_window_timed(
                |_| title.to_owned(),
                Some(ncv2_desktop::WindowIdentity {
                    app_id: "pacman-arrangement",
                    icon_png: include_bytes!("../../assets/icon/icon-64.png"),
                }),
                self.render(roms)?,
                self.settings.clone(),
                settings_path.as_deref(),
                None,
                None,
                |inputs| {
                    self.step(tasks, inputs.into(), roms)?;
                    for fault in self.core.machine_mut().take_sound_faults() {
                        eprintln!("sound sequence silenced: {fault:?}");
                    }
                    let pcm = self.core.machine_mut().drain_audio();
                    #[cfg(feature = "audio")]
                    buffer.push(pcm);
                    #[cfg(not(feature = "audio"))]
                    drop(pcm);
                    Ok((
                        if self.presentation.ready() {
                            Some(self.render(roms)?)
                        } else {
                            None
                        },
                        std::time::Duration::from_secs_f64(
                            frame::pixel_clocks(self.core.machine()) as f64 / 6_144_000.0,
                        ),
                    ))
                },
            )
        }
    }

    #[cfg(feature = "sdl3")]
    fn restart(&mut self, roms: &RomSet) -> Result<()> {
        let image = *self.core.eeprom();
        self.core = PacmanArrangementCore::new(roms, Some(&image), None)?;
        self.core
            .machine_mut()
            .set_audio_pitch(self.settings.audio_pitch);
        self.enhancements.stage = None;
        self.enhancements.hide_intro = false;
        self.enhancements.round_ready = false;
        self.presentation = Default::default();
        if !self.practice {
            self.committed_eeprom = *self.core.eeprom();
        }
        Ok(())
    }

    fn step(&mut self, tasks: &mut dyn Tasks, inputs: Controls, roms: &RomSet) -> Result<u64> {
        if self.options.frames.is_none() {
            self.crash_inputs.push(inputs);
        }
        if let Some(file) = &mut self.recording {
            writeln!(
                file,
                "{} {:02x} {:02x} {:02x} {}",
                self.frames + 1,
                inputs.held[0],
                inputs.held[1],
                inputs.coins,
                u8::from(inputs.service)
            )?;
            file.flush()?;
        }
        FRAME.store(self.frames + 1, std::sync::atomic::Ordering::Relaxed);
        let step = panic::catch_unwind(AssertUnwindSafe(|| {
            if self.live_enhancements {
                self.enhancements.hide_intro = false;
                self.enhancements.fix_ghost_names = self.settings.fix_ghost_names;
                self.enhancements.skip_intro =
                    self.settings.skip_intro || self.enhancements.stage.is_some();
                let mut enhanced = pacman_arrangement::enhancements::EnhancedTasks {
                    tasks,
                    options: &mut self.enhancements,
                    program: &self.program,
                };
                let mut controls = inputs;
                if enhanced.options.stage.is_some() {
                    // A clean practice boot uses normal credit/start processing.
                    controls.coins |= 1;
                    if self.frames % 2 == 0 {
                        controls.held[0] |= 128;
                    }
                }
                self.core.step_with_tasks(&mut enhanced, controls, roms)
            } else {
                self.core.step_with_tasks(tasks, inputs, roms)
            }
        }))
        .map_err(|payload| {
            anyhow!(
                "frame {}: {}",
                self.frames + 1,
                panic_message(&*payload).unwrap_or("unknown panic")
            )
        })?
        .map_err(|error| anyhow!("frame {}: {error:?}", self.frames + 1))?;
        for fault in step.sound_faults {
            eprintln!("sound sequence silenced: {fault:?}");
        }
        if let Some(halt) = self.core.machine().halt {
            bail!("frame {}: CPU halted: {halt:?}", self.frames + 1);
        }
        self.presentation.update(
            self.core.machine(),
            self.live_enhancements && self.settings.skip_intro,
            self.enhancements.hide_intro,
            self.enhancements.round_ready,
        );
        self.frames += 1;
        if !self.practice {
            self.committed_eeprom = *self.core.machine_mut().eeprom;
        }
        Ok(step.pixel_clocks)
    }

    fn save_crash(&self, error: &anyhow::Error) -> Result<String> {
        let error = anyhow!(
            "{error:#}\nRuntime: frame={}, round={}, phase={}, practice={}, run_ahead={}, fix_ghost_names={}, skip_intro={}\nReplay note: pause-menu Stage Select and Restart actions are not recorded in the input file.",
            self.frames,
            self.core.machine().ram.w(0x406ee4),
            self.core.machine().ram.w(0x406ee2),
            self.practice,
            self.settings.run_ahead,
            self.settings.fix_ghost_names,
            self.settings.skip_intro,
        );
        write_crash(
            &self.crash_directory,
            &self.crash_inputs,
            &self.boot_eeprom,
            &error,
        )
    }

    fn render(&mut self, roms: &RomSet) -> Result<Frame<u32>> {
        let video = self
            .core
            .machine()
            .vdp
            .display_state(self.core.machine().gfx_bank);
        let mut native = Frame::filled(video.width, video.height, 0);
        self.core.render_native_with_lookahead(
            roms,
            ncv2_graphics::PixelFormat::Xrgb8888,
            &mut native.pixels,
            self.options.frames.is_none() && self.settings.run_ahead,
        )?;
        Ok(native.rotate_cw())
    }

    fn run_headless(&mut self, tasks: &mut dyn Tasks, roms: &RomSet, frames: u64) -> Result<()> {
        let mut wav = self
            .options
            .wav
            .as_deref()
            .map(wav::Writer::create)
            .transpose()?;
        let mut script = self
            .options
            .inputs
            .as_deref()
            .map(|path| read_script(path, frames))
            .transpose()?
            .unwrap_or_default();
        let snapshots = std::mem::take(&mut self.options.snapshots);
        let mut snapshots_by_frame = BTreeMap::<_, Vec<_>>::new();
        for (at, path) in snapshots {
            snapshots_by_frame.entry(at).or_default().push(path);
        }
        let mut controls = Controls::default();
        for at in 0..=frames {
            if let Some(change) = script.remove(&at) {
                controls = change;
            }
            if at != 0 {
                self.step(tasks, controls, roms)?;
                for fault in self.core.machine_mut().take_sound_faults() {
                    eprintln!("sound sequence silenced: {fault:?}");
                }
                let pcm = self.core.machine_mut().drain_audio();
                if let Some(wav) = &mut wav {
                    wav.write(&pcm)?;
                }
            }
            if let Some(paths) = snapshots_by_frame.remove(&at) {
                let frame = self.render(roms)?;
                for path in paths {
                    write_png(&path, &frame)
                        .with_context(|| format!("writing {}", path.display()))?;
                    println!("frame {at}: wrote {}", path.display());
                }
            }
        }
        if let Some(wav) = wav {
            wav.finish()?;
        }
        println!("ran {frames} frames");
        Ok(())
    }
}

fn write_crash(
    dir: &Path,
    inputs_history: &[Controls],
    boot_eeprom: &Eeprom,
    error: &anyhow::Error,
) -> Result<String> {
    fs::create_dir_all(dir)?;
    let inputs = dir.join("crash.inputs");
    let eeprom = dir.join("crash.inputs.eeprom");
    let log = dir.join("crash.log");
    let mut file = fs::File::create(&inputs)?;
    for (index, input) in inputs_history.iter().enumerate() {
        writeln!(
            file,
            "{} {:02x} {:02x} {:02x} {}",
            index + 1,
            input.held[0],
            input.held[1],
            input.coins,
            u8::from(input.service)
        )?;
    }
    file.sync_all()?;
    save_eeprom(&eeprom, boot_eeprom)?;
    let message = format!(
        "Crash files: {}, {}, {}\nReplay with the same ROMs:\n--headless {} --inputs \"{}\" --eeprom \"{}\"",
        log.display(),
        inputs.display(),
        eeprom.display(),
        inputs_history.len(),
        inputs.display(),
        eeprom.display()
    );
    fs::write(log, format!("{error:#}\n{message}\n"))?;
    Ok(message)
}

fn read_script(path: &Path, frames: u64) -> Result<BTreeMap<u64, Controls>> {
    let source = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let mut script = BTreeMap::new();
    for (line, text) in source.lines().enumerate() {
        let text = text.split('#').next().unwrap_or_default().trim();
        if text.is_empty() {
            continue;
        }
        let parse = || -> Result<_> {
            let mut fields = text.split_whitespace();
            let at = frame_number(fields.next().unwrap_or_default().into())?;
            ensure!(
                (1..=frames).contains(&at),
                "input frame must be in 1..={frames}"
            );
            let mut byte = || {
                let hex = fields.next().context("expected P1, P2 and coin masks")?;
                u8::from_str_radix(hex, 16).with_context(|| format!("invalid hex byte {hex:?}"))
            };
            let held = [byte()?, byte()?];
            let coins = byte()?;
            let service = match fields.next() {
                None | Some("0") => false,
                Some("1") => true,
                _ => bail!("service must be 0 or 1"),
            };
            ensure!(
                coins <= 3 && fields.next().is_none(),
                "expected coin mask 00..03 and end of line"
            );
            Ok((
                at,
                Controls {
                    held,
                    coins,
                    service,
                },
            ))
        };
        let (at, controls) =
            parse().with_context(|| format!("{} line {}", path.display(), line + 1))?;
        ensure!(
            script.insert(at, controls).is_none(),
            "{} line {}: duplicate input frame {at}",
            path.display(),
            line + 1
        );
    }
    Ok(script)
}

/// Places searched when no ROM path is configured: `roms/` in the working
/// directory, then `roms/` and the folder itself beside the executable (and
/// beside a macOS `.app`), then `roms/` beside `settings.toml`.
fn default_rom_paths(settings_path: Option<&Path>) -> Vec<PathBuf> {
    let mut paths = vec![PathBuf::from("roms")];
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    {
        let mut dirs = vec![exe_dir.clone()];
        // pacman-arrangement.app/Contents/MacOS/pacman-arrangement
        if let Some(app) = exe_dir.ancestors().nth(2)
            && app
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("app"))
            && let Some(outside) = app.parent()
        {
            dirs.push(outside.to_path_buf());
        }
        for dir in dirs {
            paths.push(dir.join("roms"));
            paths.push(dir);
        }
    }
    if let Some(config) = settings_path.and_then(Path::parent) {
        paths.push(config.join("roms"));
    }
    paths
}

fn load_default_roms(settings_path: Option<&Path>) -> Result<(RomSet, ncv2_rom::ValidationReport)> {
    let paths = default_rom_paths(settings_path);
    let mut errors = Vec::new();
    for path in paths.iter().filter(|path| path.exists()) {
        match RomSet::load(path) {
            Ok(loaded) => return Ok(loaded),
            // The first line names the problem; the full report is long.
            Err(error) => errors.push(format!(
                "  {}: {}",
                path.display(),
                error.to_string().lines().next().unwrap_or_default()
            )),
        }
    }
    let searched: Vec<_> = paths.iter().map(|p| format!("  {}", p.display())).collect();
    bail!(
        "no complete ncv2 ROM set found. Put ncv2.zip in one of these folders, \
         pass --roms PATH, or set rom_path in settings.toml:\n{}{}",
        searched.join("\n"),
        if errors.is_empty() {
            String::new()
        } else {
            format!("\nrejected:\n{}", errors.join("\n"))
        }
    )
}

fn run(title: &'static str, play: impl FnOnce(&mut Session, &RomSet) -> Result<()>) -> Result<()> {
    let Some(options) = parse_options()? else {
        return Ok(());
    };
    let settings_path = options.settings.clone().or_else(Settings::default_path);
    #[allow(unused_mut)]
    let (mut settings, writable) = settings_path
        .as_deref()
        .map(Settings::load)
        .unwrap_or_default();
    #[cfg(feature = "sdl3")]
    let data_directory = settings_path
        .as_deref()
        .and_then(Path::parent)
        .unwrap_or(Path::new("."))
        .to_owned();
    let eeprom_path = options
        .eeprom
        .clone()
        .or_else(|| {
            settings_path
                .as_ref()
                .map(|path| path.with_file_name("pacman-arrangement.eeprom"))
        })
        .context("no config directory; specify --eeprom FILE")?;
    let explicit_roms = options
        .roms
        .clone()
        .or_else(ncv2_rom::rom_path_from_env)
        .or_else(|| settings.rom_path.clone());
    let loaded = match explicit_roms {
        Some(rom_path) => RomSet::load(&rom_path)
            .with_context(|| format!("loading ROMs from {} (use --roms PATH)", rom_path.display())),
        None => load_default_roms(settings_path.as_deref()),
    };
    #[cfg(feature = "sdl3")]
    let loaded = match loaded {
        Err(_) if options.frames.is_none() => {
            let Some(loaded) = ncv2_sdl3::request_rom(title, |path| {
                let loaded = RomSet::load(&path)?;
                let config = settings_path
                    .as_deref()
                    .context("no config directory; specify --settings FILE")?;
                ensure!(writable, "settings file is not writable");
                settings.rom_path = Some(fs::canonicalize(&path)?);
                settings.save(config)?;
                Ok(loaded)
            })?
            else {
                return Ok(());
            };
            Ok(loaded)
        }
        other => other,
    };
    let (roms, report) = loaded?;
    eprint!("{report}");
    let saved_eeprom = read_eeprom(&eeprom_path)?;
    // A missing file boots exactly like an erased EEPROM.
    let mut boot_eeprom: Eeprom = saved_eeprom.unwrap_or([0xff; 0x800]);
    let mut machine = boot::boot_with_sound(&roms, Some(&boot_eeprom))?;
    // The game seeds its RNG from the EEPROM, so headless replays keep the
    // file as recorded unless --free-play is given explicitly.
    let free_play = options
        .free_play
        .or(options.frames.is_none().then_some(settings.free_play));
    if let Some(on) = free_play
        && (machine.eeprom[FREE_PLAY_EEPROM] != 0) != on
    {
        // Change the option as the operator menu would, then reset so the
        // original reset code validates it and repairs the checksum.
        boot_eeprom = *machine.eeprom;
        boot_eeprom[FREE_PLAY_EEPROM] = u8::from(on);
        machine = boot::boot_with_sound(&roms, Some(&boot_eeprom))?;
    }
    if let Some(path) = &options.record {
        // Replaying FILE with --eeprom FILE.eeprom reproduces the session.
        let mut name = path.as_os_str().to_owned();
        name.push(".eeprom");
        save_eeprom(Path::new(&name), &boot_eeprom)?;
    }
    machine.set_sound_strict(false);
    machine.set_audio_pitch(settings.audio_pitch);
    let recording = options
        .record
        .as_deref()
        .map(fs::File::create)
        .transpose()?;
    if options.frames.is_none()
        && writable
        && let Some(path) = settings_path.as_deref().filter(|path| !path.exists())
    {
        settings.save(path)?;
    }
    let dumps = options
        .dumps
        .clone()
        .unwrap_or_else(|| eeprom_path.with_file_name("ncv2-mismatches"));
    let mut session = Session {
        recording,
        crash_inputs: Vec::new(),
        boot_eeprom,
        crash_directory: settings_path
            .as_deref()
            .and_then(Path::parent)
            .unwrap_or(Path::new("."))
            .to_owned(),
        dumps,
        title,
        options,
        settings,
        writable_settings: settings_path.filter(|_| writable),
        #[cfg(feature = "sdl3")]
        data_directory,
        committed_eeprom: *machine.eeprom,
        core: PacmanArrangementCore::from_machine(machine, &roms)?,
        frames: 0,
        program: pacman_arrangement::program::Program::new(&roms)?,
        enhancements: Default::default(),
        live_enhancements: false,
        practice: false,
        presentation: Default::default(),
    };
    let result = panic::catch_unwind(AssertUnwindSafe(|| play(&mut session, &roms)))
        .unwrap_or_else(|payload| {
            Err(anyhow!(
                "{}",
                panic_message(&*payload).unwrap_or("unknown panic")
            ))
        });
    let result = result.map_err(|error| {
        if session.options.frames.is_some() {
            return error;
        }
        match session.save_crash(&error) {
            Ok(paths) => error.context(paths),
            Err(save) => error.context(format!("Could not save crash replay: {save:#}")),
        }
    });
    // On a failed frame, retain only the EEPROM state from completed frames.
    if session.frames != 0 && saved_eeprom.as_ref() != Some(&session.committed_eeprom) {
        let save = save_eeprom(&eeprom_path, &session.committed_eeprom);
        if result.is_ok() {
            save?;
        } else if let Err(error) = save {
            eprintln!("error: {error:#}");
        }
    }
    result
}

pub fn main(
    title: &'static str,
    expected_panic: fn(&str) -> bool,
    play: impl FnOnce(&mut Session, &RomSet) -> Result<()>,
) -> ExitCode {
    // Each executable owns its panic hook. Ordinary panics keep their
    // diagnostics, while known task-dispatch failures are reported below.
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        if !panic_message(info.payload()).is_some_and(expected_panic) {
            previous(info);
        }
    }));
    match run(title, play) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            #[cfg(feature = "sdl3")]
            if !std::env::args_os().any(|arg| arg == "--headless") {
                ncv2_sdl3::show_fatal(title, &format!("{error:#}"));
            }
            ExitCode::FAILURE
        }
    }
}

#[allow(dead_code)] // The hybrid example uses its own panic classifier.
pub fn missing_handler(message: &str) -> bool {
    (message.starts_with("task handler 0x") || message.starts_with("VBlank hook 0x"))
        && message.ends_with("is not reconstructed")
}

fn panic_message(payload: &(dyn Any + Send)) -> Option<&str> {
    payload
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| payload.downcast_ref::<&str>().copied())
}

#[allow(dead_code)] // Used by the development hybrid example.
pub fn catch_reported<T>(matches: fn(&str) -> bool, f: impl FnOnce() -> T) -> Result<T, String> {
    panic::catch_unwind(AssertUnwindSafe(f)).map_err(|payload| {
        if let Some(message) = panic_message(&*payload).filter(|message| matches(message)) {
            return message.to_owned();
        }
        panic::resume_unwind(payload);
    })
}

#[cfg(test)]
mod crash_tests {
    use super::*;

    #[test]
    fn crash_files_can_be_read_by_the_replay_loader() -> Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "pacarrs-crash-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        let inputs = [
            Controls {
                held: [0x80, 0x12],
                coins: 3,
                service: true,
            },
            Controls::default(),
            Controls {
                held: [1, 8],
                coins: 0,
                service: false,
            },
        ];
        let eeprom = std::array::from_fn(|i| (i ^ (i >> 8)) as u8);
        let result = (|| -> Result<()> {
            let message = write_crash(&dir, &inputs, &eeprom, &anyhow!("frame 3: CPU halted"))?;
            let script = read_script(&dir.join("crash.inputs"), 3)?;
            for (index, expected) in inputs.iter().enumerate() {
                let actual = &script[&(index as u64 + 1)];
                assert_eq!(actual.held, expected.held);
                assert_eq!(actual.coins, expected.coins);
                assert_eq!(actual.service, expected.service);
            }
            assert_eq!(read_eeprom(&dir.join("crash.inputs.eeprom"))?, Some(eeprom));
            let log = fs::read_to_string(dir.join("crash.log"))?;
            assert!(log.contains("frame 3: CPU halted"));
            assert!(message.contains("--headless 3"));
            // A later report replaces all prior inputs, including a longer tail.
            write_crash(&dir, &inputs[..1], &eeprom, &anyhow!("second failure"))?;
            assert_eq!(read_script(&dir.join("crash.inputs"), 1)?.len(), 1);
            Ok(())
        })();
        fs::remove_dir_all(dir)?;
        result
    }
}

#[cfg(all(test, feature = "sdl3"))]
mod enhancement_tests {
    use super::*;
    fn session(roms: &RomSet) -> Session {
        let core = PacmanArrangementCore::new(roms, None, Some(true)).unwrap();
        let image = *core.eeprom();
        Session {
            title: "test",
            options: Options::default(),
            settings: Settings::default(),
            writable_settings: None,
            data_directory: PathBuf::new(),
            core,
            frames: 0,
            program: pacman_arrangement::program::Program::new(roms).unwrap(),
            enhancements: Default::default(),
            live_enhancements: true,
            practice: false,
            presentation: Default::default(),
            committed_eeprom: image,
            boot_eeprom: image,
            recording: None,
            crash_inputs: vec![],
            crash_directory: PathBuf::new(),
            dumps: PathBuf::new(),
        }
    }
    #[test]
    fn dip_reset_commits_even_when_quitting_while_paused() {
        let Some(roms) = ncv2_testkit::roms() else {
            return;
        };
        let mut s = session(&roms);
        let options = ncv2_osd::DipOptions::pacman_arrangement(&roms).unwrap();
        for option in options.options() {
            let old = u16::from_be_bytes([
                s.core.eeprom()[option.offset],
                s.core.eeprom()[option.offset + 1],
            ]);
            let value = (old + 1) % option.choices.len() as u16;
            ncv2_osd::EepromChange {
                offset: option.offset,
                value,
            }
            .apply(s.core.machine_mut().eeprom.as_mut())
            .unwrap();
            s.restart(&roms).unwrap();
            assert_eq!(
                &s.committed_eeprom[option.offset..option.offset + 2],
                &value.to_be_bytes()
            );
            assert_eq!(&s.committed_eeprom, s.core.eeprom());
            if option.offset == 0x2a {
                assert_eq!(
                    s.core
                        .machine()
                        .ram
                        .w(ncv2_core::system::credits::vars::FREE_PLAY),
                    value
                );
            }
        }
    }

    #[test]
    fn stage_select_clean_boot_and_practice_eeprom() {
        let Some(roms) = ncv2_testkit::roms() else {
            return;
        };
        for stage in [1, 3, 7, 11, 15, 19, 23] {
            let mut s = session(&roms);
            let saved = s.committed_eeprom;
            s.practice = true;
            s.restart(&roms).unwrap();
            s.enhancements.stage = Some(stage);
            s.presentation.wait_for_round();
            let mut tasks =
                ncv2_core::system::Complete(pacman_arrangement::Game::new(&roms).unwrap());
            let mut reached = false;
            let mut saw_ready_event = false;
            for _ in 0..1400 {
                s.step(&mut tasks, Controls::default(), &roms).unwrap();
                if s.enhancements.round_ready && !saw_ready_event {
                    assert!(
                        !s.presentation.ready(),
                        "must wait for the first upload after setup"
                    );
                    saw_ready_event = true;
                }
                if s.presentation.ready() {
                    assert!(
                        s.enhancements.round_ready,
                        "practice exposed boot/tutorial before map setup"
                    );
                }
                if s.enhancements.stage.is_none() && s.core.machine().ram.w(0x406ee4) == stage {
                    reached = true;
                    // Exercise map, palette, object and music setup after the handoff.
                    for _ in 0..180 {
                        s.step(&mut tasks, Controls::default(), &roms).unwrap();
                    }
                    break;
                }
            }
            assert!(
                s.presentation.ready(),
                "stage {stage} did not reveal its ready frame"
            );
            assert!(
                reached,
                "stage {stage} never reached, round {}",
                s.core.machine().ram.w(0x406ee4)
            );
            assert_eq!(
                s.core.machine().ram.l(0x406ea8),
                s.program.l(s.program.l(0x9f3b4 + 4 * u32::from(stage)) + 4),
                "wrong stage descriptor"
            );
            s.core.machine_mut().eeprom[0x200] ^= 0xff;
            s.step(&mut tasks, Controls::default(), &roms).unwrap();
            assert_eq!(
                s.committed_eeprom, saved,
                "practice changed persistent EEPROM"
            );
        }
    }
    #[test]
    fn skip_intro_and_restart_hide_initialization_and_speculative_tutorial() {
        let Some(roms) = ncv2_testkit::roms() else {
            return;
        };
        let mut s = session(&roms);
        s.settings.skip_intro = true;
        let mut tasks = ncv2_core::system::Complete(pacman_arrangement::Game::new(&roms).unwrap());
        let mut hidden = 0;
        let mut visible = 0;
        let mut pixels = vec![0; 288 * 224];
        let mut base = pixels.clone();
        for frame in 0..500 {
            let mut controls = Controls::default();
            if frame == 150 {
                controls.held[0] = 128;
            }
            s.step(&mut tasks, controls, &roms).unwrap();
            if s.enhancements.hide_intro {
                hidden += 1;
                assert!(!s.presentation.ready(), "tutorial was exposed");
                s.core
                    .render_native_with_policy(
                        &roms,
                        ncv2_graphics::PixelFormat::Argb8888,
                        &mut pixels,
                        true,
                        Some(&s.enhancements),
                    )
                    .unwrap();
                s.core
                    .render_native(&roms, ncv2_graphics::PixelFormat::Argb8888, &mut base);
                assert_eq!(pixels, base, "look-ahead exposed the tutorial");
            }
            visible += usize::from(s.presentation.ready());
        }
        assert!(hidden > 0 && visible > 0 && s.enhancements.round_ready);
        s.restart(&roms).unwrap();
        assert!(!s.presentation.ready());
        assert!(!s.enhancements.round_ready);
    }

    #[test]
    fn headless_and_oracle_dispatch_ignore_enhancements() {
        let Some(roms) = ncv2_testkit::roms() else {
            return;
        };
        let mut original = session(&roms);
        let mut opted = session(&roms);
        original.settings.fix_ghost_names = false;
        original.settings.run_ahead = false;
        opted.settings.fix_ghost_names = true;
        opted.settings.skip_intro = true;
        original.live_enhancements = false;
        opted.live_enhancements = false;
        original.options.frames = Some(500);
        opted.options.frames = Some(500);
        let mut a = ncv2_core::system::Complete(pacman_arrangement::Game::new(&roms).unwrap());
        let mut b = ncv2_core::system::Complete(pacman_arrangement::Game::new(&roms).unwrap());
        for _ in 0..500 {
            original.step(&mut a, Controls::default(), &roms).unwrap();
            opted.step(&mut b, Controls::default(), &roms).unwrap();
            assert_eq!(original.core.machine().ram, opted.core.machine().ram);
            assert_eq!(original.core.machine().vdp, opted.core.machine().vdp);
            assert_eq!(original.core.eeprom(), opted.core.eeprom());
        }
    }
}
