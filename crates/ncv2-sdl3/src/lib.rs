//! SDL3 native texture frontend.
mod input;
mod startup;
pub use startup::{request_rom, show_fatal};
mod activity;
mod diagnostics;
mod presentation;
mod timing;
mod video;
use anyhow::{Result, anyhow, ensure};
use ncv2_audio::playback::{AudioBuffer, Playback};
use ncv2_audio::realtime::RealtimeEngine;
use ncv2_input::CabinetInputs;
use ncv2_osd::{MenuInputs, OsdAction, OsdMenu, RomFont, Setting, Surface, ToastQueue};
use sdl3::{
    audio::{AudioCallback, AudioFormat, AudioSpec, AudioStream},
    event::Event,
    keyboard::Scancode,
    pixels::PixelFormat,
    render::FRect,
};

enum Audio {
    Silent,
    Queued(Box<Playback>),
    Realtime(Box<RealtimeEngine>),
}
impl AudioCallback<i16> for Audio {
    fn callback(&mut self, stream: &mut AudioStream, requested: i32) {
        let mut samples = [0i16; 1024];
        let mut remaining = requested.max(0) as usize;
        while remaining > 0 {
            let count = remaining.min(samples.len()) & !1;
            if count == 0 {
                break;
            }
            match self {
                Self::Silent => samples[..count].fill(0),
                Self::Queued(playback) => playback.fill_interleaved(&mut samples[..count]),
                Self::Realtime(engine) => engine.fill_interleaved(&mut samples[..count]),
            }
            if stream.put_data_i16(&samples[..count]).is_err() {
                break;
            }
            remaining -= count;
        }
    }
}

// Pause the SDL device before its callback owner is destroyed on any exit,
// including a game-step error. The callback never outlives its owned engine.
struct DeviceAudio(sdl3::audio::AudioStreamWithCallback<Audio>);
impl std::ops::Deref for DeviceAudio {
    type Target = sdl3::audio::AudioStreamWithCallback<Audio>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl std::ops::DerefMut for DeviceAudio {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl Drop for DeviceAudio {
    fn drop(&mut self) {
        let _ = self.0.pause();
    }
}

/// Host callbacks keep the frontend independent of a particular game.
pub trait Game {
    /// Advance one frame and return its duration on the emulated board.
    fn step(&mut self, inputs: CabinetInputs) -> Result<std::time::Duration>;
    fn render(&mut self, pixels: &mut [u32]);
    /// Optional speculative presentation; ordinary games retain their renderer.
    fn render_with_lookahead(&mut self, pixels: &mut [u32], _run_ahead: bool) -> Result<()> {
        self.render(pixels);
        Ok(())
    }
    fn drain_audio(&mut self) -> Vec<[i16; 2]>;
    fn osd_font(&self) -> RomFont {
        RomFont::default()
    }
    fn osd_menu(&self) -> OsdMenu {
        OsdMenu::default()
    }
    fn osd_action(&mut self, _action: &OsdAction) -> Result<()> {
        Ok(())
    }
    fn presentation_ready(&self) -> bool {
        true
    }

    /// Native live games can transfer a booted H8/C352 to the device. Replays
    /// and hybrid dispatchers keep the deterministic queued path by default.
    fn take_realtime_audio(&mut self, _output_rate: f64) -> Option<RealtimeEngine> {
        None
    }
}

fn render_locked(
    game: &mut impl Game,
    bytes: &mut [u8],
    pitch: usize,
    run_ahead: bool,
) -> Result<()> {
    ensure!(
        pitch >= 288 * 4 && pitch % 4 == 0,
        "unsupported SDL texture pitch {pitch}"
    );
    let pixels: &mut [u32] = bytemuck::try_cast_slice_mut(bytes).map_err(|e| anyhow!("{e}"))?;
    ensure!(pixels.len() >= (pitch / 4) * 224, "short SDL texture lock");
    game.render_with_lookahead(&mut pixels[..288 * 224], run_ahead)?;
    // GPU staging textures may pad rows. Expand backwards inside the
    // locked texture so no intermediate frame allocation is needed.
    if pitch != 288 * 4 {
        for y in (1..224).rev() {
            pixels.copy_within(y * 288..(y + 1) * 288, y * (pitch / 4));
        }
    }
    Ok(())
}

/// SDL's wrapper does not yet expose SDL_SetRenderVSync.
#[allow(unsafe_code)]
fn configure_vsync(canvas: &sdl3::render::WindowCanvas, enabled: bool) -> Result<()> {
    // This renderer stays alive for the call and all changes run on its video
    // thread. VSync alone owns host pacing when enabled.
    let success = unsafe {
        if enabled {
            sdl3::sys::render::SDL_SetRenderVSync(canvas.raw(), -1)
                || sdl3::sys::render::SDL_SetRenderVSync(canvas.raw(), 1)
        } else {
            sdl3::sys::render::SDL_SetRenderVSync(canvas.raw(), 0)
        }
    };
    ensure!(success, "cannot change VSync: {}", sdl3::get_error());
    Ok(())
}

/// Platform display and control preferences.
#[derive(Debug, Clone)]
pub struct Settings {
    pub bindings: ncv2_input::Bindings,
    pub screenshots: std::path::PathBuf,
    pub bezel_path: Option<std::path::PathBuf>,
    pub rotation: u16,
    pub square_pixels: bool,
    pub smooth: bool,
    pub fullscreen: bool,
    pub vsync: bool,
    pub run_ahead: bool,
    pub stick_mode: ncv2_input::StickMode,
    pub stick_deadzone: f32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            bindings: ncv2_input::Bindings::default(),
            screenshots: "screenshots".into(),
            bezel_path: None,
            rotation: 90,
            square_pixels: true,
            smooth: false,
            fullscreen: false,
            vsync: !cfg!(target_os = "macos"),
            run_ahead: false,
            stick_mode: ncv2_input::StickMode::FourWay,
            stick_deadzone: 0.35,
        }
    }
}

/// Run a native 288x224 streaming texture, rotated by SDL at presentation.
pub fn run(
    game: &mut impl Game,
    title: &str,
    audio_enabled: bool,
    settings: &Settings,
) -> Result<()> {
    let mut settings = settings.clone();
    ensure!(
        matches!(settings.rotation, 0 | 90 | 180 | 270),
        "rotation must be 0, 90, 180 or 270"
    );
    let sdl = sdl3::init().map_err(|e| anyhow!("{e}"))?;
    let video = sdl.video().map_err(|e| anyhow!("{e}"))?;
    #[cfg(target_os = "macos")]
    sdl3::hint::set("SDL_VIDEO_MAC_FULLSCREEN_SPACES", "0");
    let window = video
        .window(title, 672, 864)
        .high_pixel_density()
        .resizable()
        .build()?;
    let mut canvas = video::canvas(window, video.current_video_driver() != "dummy")?;
    let output = video::Output::new(&canvas)?;
    let mut vsync = settings.vsync;
    configure_vsync(&canvas, vsync)?;
    // The SDL wrapper does not expose SDL_GetRendererName yet. The returned
    // string is SDL-owned and valid for the lifetime of this renderer.
    #[allow(unsafe_code)]
    let renderer = unsafe {
        let name = sdl3::sys::render::SDL_GetRendererName(canvas.raw());
        if name.is_null() {
            "unknown".to_owned()
        } else {
            std::ffi::CStr::from_ptr(name)
                .to_string_lossy()
                .into_owned()
        }
    };
    let creator = canvas.texture_creator();
    let make_texture = || -> Result<_> {
        let mut texture = creator.create_texture_streaming(PixelFormat::ARGB8888, 288, 224)?;
        texture.set_blend_mode(sdl3::render::BlendMode::None);
        texture.set_scale_mode(if settings.smooth {
            sdl3::render::ScaleMode::Linear
        } else {
            sdl3::render::ScaleMode::Nearest
        });
        Ok(texture)
    };
    // Alternate native textures so the CPU does not immediately overwrite the
    // texture most recently queued for display. No frame-sized CPU copy.
    let mut textures = [make_texture()?, make_texture()?];
    let mut texture_index = 0usize;
    let font = game.osd_font();
    let mut menu = game.osd_menu();
    let mut toasts = ToastQueue::default();
    let mut overlay_size = (320usize, 224usize);
    let mut overlay = creator.create_texture_streaming(PixelFormat::ARGB8888, 320, 224)?;
    overlay.set_blend_mode(sdl3::render::BlendMode::Blend);
    let mut overlay_pixels = vec![0u32; 320 * 224];
    let mut overlay_visible = false;
    let mut menu_keys = MenuInputs::default();
    let mut last_ui = std::time::Instant::now();
    let mut pad_pause_held = false;
    let mut open_requested = false;
    let mut bezel = None;
    if let Some(path) = &settings.bezel_path {
        let mut decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path)?));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info()?;
        let mut data = vec![
            0;
            reader
                .output_buffer_size()
                .ok_or_else(|| anyhow!("PNG too large"))?
        ];
        let info = reader.next_frame(&mut data)?;
        let rgba: Vec<u8> = match info.color_type {
            png::ColorType::Rgba => data[..info.buffer_size()].to_vec(),
            png::ColorType::Grayscale => data[..info.buffer_size()]
                .iter()
                .flat_map(|&v| [v, v, v, 255])
                .collect(),
            png::ColorType::GrayscaleAlpha => data[..info.buffer_size()]
                .chunks_exact(2)
                .flat_map(|p| [p[0], p[0], p[0], p[1]])
                .collect(),
            png::ColorType::Rgb => data[..info.buffer_size()]
                .chunks_exact(3)
                .flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255])
                .collect(),
            _ => return Err(anyhow!("bezel must be an RGB or RGBA PNG")),
        };
        let mut tex =
            creator.create_texture_streaming(PixelFormat::RGBA32, info.width, info.height)?;
        tex.update(None, &rgba, info.width as usize * 4)?;
        tex.set_blend_mode(sdl3::render::BlendMode::Blend);
        bezel = Some(tex);
    }
    let gamepads = sdl.gamepad().map_err(|e| anyhow!("{e}"))?;
    let mut pads = Vec::new();
    for id in gamepads.gamepads()?.into_iter().take(2) {
        if let Ok(pad) = gamepads.open(id) {
            pads.push((pads.len(), pad));
        }
    }
    let mut gates = [
        ncv2_input::StickGate::default(),
        ncv2_input::StickGate::default(),
    ];
    let mut events = sdl.event_pump().map_err(|e| anyhow!("{e}"))?;
    let mut buffer = None;
    let mut realtime = None;
    let mut stream = if audio_enabled {
        let start = || -> Result<_> {
            let audio = sdl.audio().map_err(|e| anyhow!("{e}"))?;
            let spec = AudioSpec {
                freq: Some(48_000),
                channels: Some(2),
                format: Some(AudioFormat::s16_sys()),
            };
            Ok(DeviceAudio(
                audio.open_playback_stream(&spec, Audio::Silent)?,
            ))
        };
        match start() {
            Ok(stream) => Some(stream),
            Err(error) => {
                eprintln!("audio disabled: {error:#}");
                None
            }
        }
    } else {
        None
    };
    if let Some(stream) = &mut stream {
        {
            let mut callback = stream
                .lock()
                .ok_or_else(|| anyhow!("cannot lock audio stream"))?;
            if let Some(engine) = game.take_realtime_audio(48_000.0) {
                realtime = Some(engine.control());
                *callback = Audio::Realtime(Box::new(engine));
            } else {
                let queue = AudioBuffer::default();
                *callback = Audio::Queued(Box::new(Playback::new(queue.clone(), 48_000.0)));
                buffer = Some(queue);
            }
        }
        // If resume fails after ownership transfer, stop the session rather
        // than leave the game attached to an audio engine that cannot run.
        stream.resume()?;
    }
    let audio_backend = if realtime.is_some() {
        "device_h8"
    } else if stream.is_some() {
        "queued"
    } else {
        "disabled"
    };
    eprintln!("audio: {audio_backend}");
    let mut device_paused = false;
    let mouse = sdl.mouse();
    let mut cursor_visible = mouse.is_cursor_showing();
    let mut game_activity = activity::GameActivity::new();
    game_activity.set_active(true);
    let mut keys = std::collections::HashSet::new();
    let mut paused = false;
    let mut fullscreen = settings.fullscreen;
    canvas.window_mut().set_fullscreen(fullscreen)?;
    let mut mouse_activity = std::time::Instant::now();
    let mut clock = timing::FrameClock::new(std::time::Instant::now());
    eprintln!("video: SDL3 renderer={renderer}, vsync={vsync}");
    let mut diagnostics = if std::env::var_os("NCV2_PERF").is_some_and(|v| v != "0") {
        let path = settings.screenshots.with_file_name("performance.csv");
        eprintln!("performance log: {}", path.display());
        Some(diagnostics::Diagnostics::open(
            &path,
            &renderer,
            vsync,
            clock.rate(),
            audio_backend,
        )?)
    } else {
        None
    };
    let mut previous_present = std::time::Instant::now();
    let mut texture_ready = false;
    let mut reported_period = None;
    'running: loop {
        let start = std::time::Instant::now();
        output.wait_before_input(&canvas)?;
        let output_wait = start.elapsed();
        let mut menu_pulses = MenuInputs::default();
        for event in events.poll_iter() {
            match event {
                Event::Window {
                    win_event: sdl3::event::WindowEvent::FocusLost,
                    ..
                } => {
                    keys.clear();
                    menu_keys = MenuInputs::default();
                }
                Event::KeyDown {
                    scancode: Some(Scancode::Return),
                    keymod,
                    repeat: false,
                    ..
                } if keymod
                    .intersects(sdl3::keyboard::Mod::LALTMOD | sdl3::keyboard::Mod::RALTMOD) =>
                {
                    fullscreen = !fullscreen;
                    canvas.window_mut().set_fullscreen(fullscreen)?;
                }
                Event::MouseMotion { .. } => {
                    mouse_activity = std::time::Instant::now();
                }
                Event::GamepadRemoved { .. } => {
                    toasts.push(
                        "GAMEPAD DISCONNECTED",
                        std::time::Duration::from_millis(900),
                    );
                    pads.retain(|(_, pad)| pad.connected());
                }
                Event::GamepadAdded { which, .. } => {
                    toasts.push("GAMEPAD CONNECTED", std::time::Duration::from_millis(900));
                    pads.retain(|(_, pad)| pad.connected());
                    if !pads.iter().any(|(_, pad)| pad.id().ok() == Some(which))
                        && let Some(player) =
                            (0..2).find(|slot| !pads.iter().any(|(player, _)| player == slot))
                        && let Ok(pad) = gamepads.open(which)
                    {
                        gates[player] = ncv2_input::StickGate::default();
                        pads.push((player, pad));
                    }
                }
                Event::Quit { .. } => break 'running,
                Event::KeyDown {
                    scancode: Some(Scancode::F9),
                    repeat: false,
                    ..
                } => {
                    configure_vsync(&canvas, !vsync)?;
                    vsync = !vsync;
                    settings.vsync = vsync;
                    menu.settings.set(Setting::VSync, u16::from(vsync));
                    game.osd_action(&OsdAction::SettingChanged {
                        setting: Setting::VSync,
                        value: u16::from(vsync),
                    })?;
                    toasts.push(
                        format!("VSYNC {}", if vsync { "ON" } else { "OFF" }),
                        std::time::Duration::from_millis(900),
                    );
                    if let Some(log) = &mut diagnostics {
                        log.change_vsync(vsync)?;
                    } else {
                        let path = settings.screenshots.with_file_name("performance.csv");
                        diagnostics = Some(diagnostics::Diagnostics::open(
                            &path,
                            &renderer,
                            vsync,
                            clock.rate(),
                            audio_backend,
                        )?);
                        eprintln!("performance log: {}", path.display());
                    }
                    eprintln!("VSync: {vsync}");
                    canvas.window_mut().set_title(&if vsync {
                        title.to_owned()
                    } else {
                        format!("{title} (VSync off)")
                    })?;
                }
                Event::KeyDown {
                    scancode: Some(Scancode::F12),
                    repeat: false,
                    ..
                } => {
                    std::fs::create_dir_all(&settings.screenshots)?;
                    let stamp = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)?
                        .as_millis();
                    let mut pixels = vec![0; 288 * 224];
                    game.render_with_lookahead(&mut pixels, settings.run_ahead)?;
                    let native = ncv2_graphics::Frame {
                        width: 288,
                        height: 224,
                        pixels,
                    };
                    let mut frame = native;
                    for _ in 0..settings.rotation / 90 {
                        frame = frame.rotate_cw();
                    }
                    let rgb: Vec<u8> = frame
                        .pixels
                        .iter()
                        .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
                        .collect();
                    let file = std::fs::File::create(
                        settings.screenshots.join(format!("pacman-{stamp}.png")),
                    )?;
                    let mut encoder =
                        png::Encoder::new(file, frame.width as u32, frame.height as u32);
                    encoder.set_color(png::ColorType::Rgb);
                    encoder.set_depth(png::BitDepth::Eight);
                    encoder.write_header()?.write_image_data(&rgb)?;
                    toasts.push("SCREENSHOT SAVED", std::time::Duration::from_millis(900));
                }
                Event::KeyDown {
                    scancode: Some(Scancode::Q),
                    keymod,
                    ..
                } if keymod
                    .intersects(sdl3::keyboard::Mod::LGUIMOD | sdl3::keyboard::Mod::RGUIMOD) =>
                {
                    break 'running;
                }
                Event::KeyDown {
                    scancode: Some(Scancode::F4),
                    keymod,
                    ..
                } if keymod
                    .intersects(sdl3::keyboard::Mod::LALTMOD | sdl3::keyboard::Mod::RALTMOD) =>
                {
                    break 'running;
                }
                Event::KeyDown {
                    scancode: Some(Scancode::Escape),
                    repeat: false,
                    ..
                } if !menu.is_open() => {
                    menu_keys.back = true;
                    menu_pulses.back = true;
                    open_requested = true;
                }
                Event::KeyDown {
                    scancode: Some(Scancode::F11),
                    repeat: false,
                    ..
                } => {
                    fullscreen = !fullscreen;
                    canvas.window_mut().set_fullscreen(fullscreen)?;
                }
                Event::KeyDown {
                    scancode: Some(key),
                    ..
                }
                | Event::KeyUp {
                    scancode: Some(key),
                    ..
                } => {
                    let down = matches!(event, Event::KeyDown { .. });
                    let name = input::scancode_name(key);
                    menu_keys.set_key(&name, down);
                    if down {
                        menu_pulses.set_key(&name, true);
                    }
                    let host = ncv2_input::HostInput::Key(name);
                    if down {
                        keys.insert(host);
                    } else {
                        keys.remove(&host);
                    }
                }
                _ => {}
            }
        }
        let want_cursor = !fullscreen && mouse_activity.elapsed().as_secs() < 2;
        if want_cursor != cursor_visible {
            mouse.show_cursor(want_cursor);
            cursor_visible = want_cursor;
        }
        pads.retain(|(_, pad)| pad.connected());
        let mut directions = [[0; 2]; 2];
        for (player, pad) in &pads {
            use sdl3::gamepad::Axis;
            directions[*player] = gates[*player].update(
                f32::from(pad.axis(Axis::LeftX)) / 32768.0,
                f32::from(pad.axis(Axis::LeftY)) / 32768.0,
                settings.stick_mode,
                settings.stick_deadzone,
            );
        }
        let cabinet = input::resolve(&settings.bindings, &keys, &pads, &directions);
        let pad_pause = pads
            .iter()
            .any(|(_, pad)| input::pause_button(|b| pad.button(b)));
        let mut held = MenuInputs::from(cabinet);
        held.up |= menu_keys.up || menu_pulses.up;
        held.down |= menu_keys.down || menu_pulses.down;
        held.left |= menu_keys.left || menu_pulses.left;
        held.right |= menu_keys.right || menu_pulses.right;
        held.confirm |= menu_keys.confirm || menu_pulses.confirm;
        held.back |= menu_keys.back || menu_pulses.back || pad_pause;
        if (open_requested || (pad_pause && !pad_pause_held)) && !menu.is_open() {
            menu.open(held);
        }
        open_requested = false;
        pad_pause_held = pad_pause;
        let ui_now = std::time::Instant::now();
        let elapsed = ui_now.duration_since(last_ui);
        last_ui = ui_now;
        let had_toast = !toasts.is_empty();
        toasts.update(elapsed);
        for action in menu.update(held, elapsed) {
            match action {
                OsdAction::Quit => break 'running,
                OsdAction::SettingChanged { setting, value } => {
                    match setting {
                        Setting::Aspect => settings.square_pixels = value == 0,
                        Setting::Scaling => {
                            settings.smooth = value != 0;
                            for texture in &mut textures {
                                texture.set_scale_mode(if settings.smooth {
                                    sdl3::render::ScaleMode::Linear
                                } else {
                                    sdl3::render::ScaleMode::Nearest
                                });
                            }
                        }
                        Setting::Rotation => settings.rotation = value * 90,
                        Setting::VSync => {
                            configure_vsync(&canvas, value != 0)?;
                            vsync = value != 0;
                            settings.vsync = vsync;
                        }
                        Setting::RunAhead => settings.run_ahead = value != 0,
                        Setting::Volume => {
                            if let Some(control) = &realtime {
                                control.set_master_volume(f32::from(value) / 100.0);
                            }
                        }
                        Setting::Mute => {
                            if let Some(control) = &realtime {
                                control.set_muted(value != 0);
                            }
                        }
                        Setting::Pitch => {
                            if let Some(control) = &realtime {
                                control.set_audio_pitch(if value == 0 {
                                    ncv2_audio::AudioPitch::Arcade
                                } else {
                                    ncv2_audio::AudioPitch::ConsoleGba
                                });
                            }
                        }
                        _ => {}
                    }
                    toasts.push(
                        format!("{}: {}", setting.name(), setting.label(value)),
                        std::time::Duration::from_millis(900),
                    );
                }
                OsdAction::SelectStage(_) => toasts.push(
                    "PRACTICE - EEPROM PROTECTED",
                    std::time::Duration::from_secs(3),
                ),
                OsdAction::EepromChanged(_) => toasts.push(
                    "ARCADE DIPS APPLIED - RESTARTED",
                    std::time::Duration::from_millis(900),
                ),
                OsdAction::Restart => {
                    toasts.push("RESTARTED", std::time::Duration::from_millis(900))
                }
                _ => {}
            }
            game.osd_action(&action)?;
            if matches!(
                action,
                OsdAction::Restart | OsdAction::EepromChanged(_) | OsdAction::SelectStage(_)
            ) {
                // A reset replaces the board and its H8; replace callback ownership too.
                if let Some(stream) = &mut stream {
                    stream.pause()?;
                    if let Some(engine) = game.take_realtime_audio(48_000.0) {
                        realtime = Some(engine.control());
                        if let Some(control) = &realtime {
                            control.set_paused(menu.is_open());
                        }
                        *stream
                            .lock()
                            .ok_or_else(|| anyhow!("cannot lock audio stream"))? =
                            Audio::Realtime(Box::new(engine));
                    }
                    stream.resume()?;
                    device_paused = false;
                }
                // Keep the last complete frame until the restarted game is ready.
            }
        }
        if paused != menu.is_open() {
            paused = menu.is_open();
            game_activity.set_active(!paused);
            clock.reset(ui_now);
            if let Some(control) = &realtime {
                control.set_paused(paused);
                if !paused && let Some(stream) = &stream {
                    stream.resume()?;
                    device_paused = false;
                }
            } else if let Some(stream) = &stream {
                if paused {
                    stream.pause()?;
                } else {
                    stream.resume()?;
                }
            }
        }
        if let Some(control) = &realtime {
            control.set_master_volume(f32::from(menu.settings.get(Setting::Volume)) / 100.0);
            control.set_muted(menu.settings.get(Setting::Mute) != 0);
        }
        if realtime.is_none()
            && let Some(stream) = &mut stream
            && let Some(mut callback) = stream.lock()
            && let Audio::Queued(playback) = &mut *callback
        {
            playback.set_master_volume(f32::from(menu.settings.get(Setting::Volume)) / 100.0);
            playback.set_muted(menu.settings.get(Setting::Mute) != 0);
        }
        if paused
            && !device_paused
            && realtime.as_ref().is_some_and(|control| control.is_silent())
            && let Some(stream) = &stream
        {
            stream.pause()?;
            device_paused = true;
        }
        let now = std::time::Instant::now();
        let steps = if paused {
            clock.pause(now);
            0
        } else {
            clock.steps_due(now)
        };
        if steps == 0 && !paused && clock.sleep_delay(vsync, paused, now).is_some() {
            clock.wait(vsync, paused);
            continue;
        }
        let step_start = std::time::Instant::now();
        let mut board_time = std::time::Duration::ZERO;
        for _ in 0..steps {
            board_time += game.step(cabinet)?;
            if let Some(buffer) = &buffer {
                buffer.push(game.drain_audio());
            } else if realtime.is_none() {
                drop(game.drain_audio());
            }
        }
        if steps > 0 {
            clock.complete_steps(board_time, steps);
            let period = board_time / steps;
            if reported_period != Some(period) {
                eprintln!(
                    "timing: board_hz={:.5}, board_frame_ms={:.5}",
                    clock.rate(),
                    period.as_secs_f64() * 1000.0
                );
                reported_period = Some(period);
            }
            if let Some(log) = &mut diagnostics {
                log.change_game_rate(clock.rate())?;
            }
        }
        let step_time = step_start.elapsed();
        let upload_start = std::time::Instant::now();
        if (steps > 0 || !texture_ready) && game.presentation_ready() {
            let next = if texture_ready {
                texture_index ^ 1
            } else {
                texture_index
            };
            textures[next].with_lock(None, |bytes, pitch| {
                render_locked(game, bytes, pitch, settings.run_ahead)
            })??;
            texture_index = next;
            texture_ready = true;
        }
        let upload_time = upload_start.elapsed();
        let present_start = std::time::Instant::now();
        let (w, h) = canvas.output_size()?;
        if w == 0 || h == 0 {
            std::thread::sleep(std::time::Duration::from_millis(16));
            continue;
        }
        let vertical = settings.rotation % 180 == 90;
        let aspect = if settings.square_pixels {
            224.0 / 288.0
        } else {
            3.0 / 4.0
        };
        let aspect = if vertical { aspect } else { 1.0 / aspect };
        let mut height = (h as f32).min(w as f32 / aspect);
        let native_height = if vertical { 288.0 } else { 224.0 };
        if !settings.smooth && height >= native_height {
            height = (height / native_height).floor() * native_height;
        }
        let width = height * aspect;
        let (rw, rh) = if vertical {
            (height, width)
        } else {
            (width, height)
        };
        canvas.set_draw_color(sdl3::pixels::Color::RGB(0, 0, 0));
        canvas.clear();
        if texture_ready {
            canvas.copy_ex(
                &textures[texture_index],
                None,
                FRect::new((w as f32 - rw) / 2.0, (h as f32 - rh) / 2.0, rw, rh),
                f64::from(settings.rotation),
                None,
                false,
                false,
            )?;
        }
        if let Some(bezel) = &bezel {
            canvas.copy(bezel, None, None)?;
        }
        let layout = presentation::overlay(w, h, settings.smooth);
        if overlay_size != layout.size {
            overlay = creator.create_texture_streaming(
                PixelFormat::ARGB8888,
                layout.size.0 as u32,
                layout.size.1 as u32,
            )?;
            overlay.set_blend_mode(sdl3::render::BlendMode::Blend);
            overlay_size = layout.size;
            overlay_pixels.resize(overlay_size.0 * overlay_size.1, 0);
        }
        overlay.set_scale_mode(if settings.smooth {
            sdl3::render::ScaleMode::Linear
        } else {
            sdl3::render::ScaleMode::Nearest
        });
        if menu.is_open() || had_toast || !toasts.is_empty() || overlay_visible {
            overlay_pixels.fill(0);
            let mut surface = Surface::new(&mut overlay_pixels, overlay_size.0, overlay_size.1);
            menu.render(&mut surface, &font);
            toasts.render(&mut surface, &font);
            overlay.update(
                None,
                bytemuck::cast_slice(&overlay_pixels),
                overlay_size.0 * 4,
            )?;
            overlay_visible = menu.is_open() || !toasts.is_empty();
        }
        if overlay_visible {
            canvas.copy(&overlay, None, layout.rect)?;
        }
        canvas.present();
        let present_time = present_start.elapsed();
        let now = std::time::Instant::now();
        let interval = now.saturating_duration_since(previous_present);
        previous_present = now;
        if let Some(diagnostics) = &mut diagnostics {
            diagnostics.record(
                std::time::Instant::now(),
                (w, h),
                diagnostics::Sample {
                    steps,
                    output_wait,
                    step: step_time,
                    upload: upload_time,
                    present: present_time,
                    frame: start.elapsed(),
                    interval,
                    late: u32::from(interval.as_secs_f64() * clock.rate() > 1.5),
                    audio: realtime
                        .as_ref()
                        .map(|control| control.stats())
                        .or_else(|| buffer.as_ref().map(AudioBuffer::stats))
                        .unwrap_or_default(),
                },
            )?;
        }
        clock.wait(vsync, paused);
    }
    if let Some(diagnostics) = &mut diagnostics {
        diagnostics.flush(std::time::Instant::now())?;
    }
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    static SDL_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());
    #[test]
    fn padded_texture_rows_preserve_native_pixels() {
        struct Pattern;
        impl Game for Pattern {
            fn step(&mut self, _: CabinetInputs) -> Result<std::time::Duration> {
                Ok(std::time::Duration::from_secs_f64(1.0 / 60.0))
            }
            fn render(&mut self, pixels: &mut [u32]) {
                for (i, pixel) in pixels.iter_mut().enumerate() {
                    *pixel = 0xff00_0000 | i as u32;
                }
            }
            fn drain_audio(&mut self) -> Vec<[i16; 2]> {
                Vec::new()
            }
        }
        for stride in [288, 320] {
            let mut pixels = vec![0u32; stride * 224];
            render_locked(
                &mut Pattern,
                bytemuck::cast_slice_mut(&mut pixels),
                stride * 4,
                false,
            )
            .unwrap();
            for y in 0..224 {
                for x in 0..288 {
                    assert_eq!(pixels[y * stride + x], 0xff00_0000 | (y * 288 + x) as u32);
                }
            }
        }
    }

    #[test]
    fn streaming_renderer_is_paced_without_speculation() {
        let _guard = SDL_TEST.lock().unwrap();
        struct Frames {
            steps: usize,
            renders: usize,
        }
        impl Game for Frames {
            fn step(&mut self, _: CabinetInputs) -> Result<std::time::Duration> {
                // Catch-up may advance multiple board frames per present.
                // Finish after exercising three uploads, independently of host load.
                if self.renders == 3 {
                    return Err(anyhow!("finished"));
                }
                self.steps += 1;
                Ok(std::time::Duration::from_secs_f64(1.0 / 60.0))
            }
            fn render(&mut self, pixels: &mut [u32]) {
                assert_eq!(pixels.len(), 288 * 224);
                pixels.fill(0xff12_3456);
                self.renders += 1;
            }
            fn render_with_lookahead(&mut self, pixels: &mut [u32], run_ahead: bool) -> Result<()> {
                ensure!(!run_ahead, "default presentation must not speculate");
                self.render(pixels);
                Ok(())
            }
            fn drain_audio(&mut self) -> Vec<[i16; 2]> {
                Vec::new()
            }
        }
        for vsync in [true, false] {
            let driver = std::env::var("NCV2_SDL_TEST_VIDEO").unwrap_or_else(|_| "dummy".into());
            sdl3::hint::set("SDL_VIDEO_DRIVER", &driver);
            let mut game = Frames {
                steps: 0,
                renders: 0,
            };
            let start = std::time::Instant::now();
            let result = run(
                &mut game,
                "SDL smoke",
                false,
                &Settings {
                    vsync,
                    ..Settings::default()
                },
            );
            assert_eq!(result.unwrap_err().to_string(), "finished");
            assert_eq!(game.renders, 3);
            assert!(game.steps >= 3);
            assert!(
                start.elapsed() >= std::time::Duration::from_millis(40),
                "game must remain paced with vsync={vsync}"
            );
        }
    }
    #[test]
    fn pause_menu_freezes_frames_and_q_keeps_playing() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        let _guard = SDL_TEST.lock().unwrap();
        sdl3::hint::set("SDL_VIDEO_DRIVER", "dummy");
        let sdl = sdl3::init().unwrap();
        let sender = sdl.event().unwrap().event_sender();
        let frames = Arc::new(AtomicUsize::new(0));
        struct Counter(Arc<AtomicUsize>);
        impl Game for Counter {
            fn step(&mut self, _: CabinetInputs) -> Result<std::time::Duration> {
                self.0.fetch_add(1, Ordering::SeqCst);
                Ok(std::time::Duration::from_secs_f64(1.0 / 60.0))
            }
            fn render(&mut self, pixels: &mut [u32]) {
                pixels.fill(0xff000000);
            }
            fn drain_audio(&mut self) -> Vec<[i16; 2]> {
                vec![]
            }
        }
        let count = frames.clone();
        let driver = std::thread::spawn(move || {
            // The wrapper cannot serialize keyboard events yet. SDL copies this
            // fully initialized event synchronously; no pointers cross threads.
            #[allow(unsafe_code)]
            let tap = |key: Scancode| {
                for down in [true, false] {
                    let mut event: sdl3::sys::events::SDL_Event = unsafe { std::mem::zeroed() };
                    event.key = sdl3::sys::events::SDL_KeyboardEvent {
                        r#type: if down {
                            sdl3::sys::events::SDL_EVENT_KEY_DOWN
                        } else {
                            sdl3::sys::events::SDL_EVENT_KEY_UP
                        },
                        scancode: key.into(),
                        down,
                        ..Default::default()
                    };
                    assert!(unsafe { sdl3::sys::events::SDL_PushEvent(&mut event) });
                }
            };
            let wait = || std::thread::sleep(std::time::Duration::from_millis(150));
            wait();
            tap(Scancode::Escape);
            wait();
            let frozen = count.load(Ordering::SeqCst);
            wait();
            let still_frozen = count.load(Ordering::SeqCst);
            tap(Scancode::Escape);
            wait();
            let resumed = count.load(Ordering::SeqCst);
            tap(Scancode::Q);
            wait();
            let after_q = count.load(Ordering::SeqCst);
            sender.push_event(Event::Quit { timestamp: 0 }).unwrap();
            (frozen, still_frozen, resumed, after_q)
        });
        run(
            &mut Counter(frames),
            "menu smoke",
            false,
            &Settings {
                vsync: false,
                ..Default::default()
            },
        )
        .unwrap();
        let (frozen, still_frozen, resumed, after_q) = driver.join().unwrap();
        assert!(frozen > 0);
        assert_eq!(frozen, still_frozen);
        assert!(resumed > frozen);
        assert!(after_q > resumed);
    }

    #[test]
    fn physical_key_survives_foreign_symbols_and_layout_change_on_release() {
        use std::sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        };
        let _guard = SDL_TEST.lock().unwrap();
        sdl3::hint::set("SDL_VIDEO_DRIVER", "dummy");
        let sdl = sdl3::init().unwrap();
        let sender = sdl.event().unwrap().event_sender();
        let pressed = Arc::new(AtomicBool::new(false));
        let ready = Arc::new(AtomicBool::new(false));
        struct Controls(Arc<AtomicBool>, Arc<AtomicBool>);
        impl Game for Controls {
            fn step(&mut self, input: CabinetInputs) -> Result<std::time::Duration> {
                self.1.store(true, Ordering::SeqCst);
                self.0.store(
                    input.is_down(ncv2_input::Action::P1Button1),
                    Ordering::SeqCst,
                );
                Ok(std::time::Duration::from_secs_f64(1.0 / 60.0))
            }
            fn render(&mut self, pixels: &mut [u32]) {
                pixels.fill(0xff000000);
            }
            fn drain_audio(&mut self) -> Vec<[i16; 2]> {
                vec![]
            }
        }
        let observed = pressed.clone();
        let ready_for_events = ready.clone();
        let driver = std::thread::spawn(move || {
            let result = std::panic::catch_unwind(|| {
                let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
                while !ready_for_events.load(Ordering::SeqCst) {
                    assert!(std::time::Instant::now() < until, "frontend did not start");
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                #[allow(unsafe_code)]
                let send = |symbol: u32, down: bool| {
                    let mut event: sdl3::sys::events::SDL_Event = unsafe { std::mem::zeroed() };
                    event.key = sdl3::sys::events::SDL_KeyboardEvent {
                        r#type: if down {
                            sdl3::sys::events::SDL_EVENT_KEY_DOWN
                        } else {
                            sdl3::sys::events::SDL_EVENT_KEY_UP
                        },
                        scancode: Scancode::Z.into(),
                        key: sdl3::sys::keycode::SDL_Keycode(symbol),
                        down,
                        ..Default::default()
                    };
                    assert!(unsafe { sdl3::sys::events::SDL_PushEvent(&mut event) });
                };
                let wait_for = |down: bool| {
                    let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
                    while observed.load(Ordering::SeqCst) != down {
                        assert!(
                            std::time::Instant::now() < until,
                            "physical Z state did not become {down}"
                        );
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                };
                // QWERTY, QWERTZ and Cyrillic Я: the physical key is unchanged.
                for symbol in [b'z' as u32, b'y' as u32, 0x044f] {
                    send(symbol, true);
                    wait_for(true);
                    send(0x044f, false);
                    wait_for(false);
                }
            });
            sender.push_event(Event::Quit { timestamp: 0 }).unwrap();
            result.unwrap();
        });
        let result = run(
            &mut Controls(pressed, ready),
            "physical keyboard test",
            false,
            &Settings {
                vsync: false,
                ..Default::default()
            },
        );
        driver.join().unwrap();
        result.unwrap();
    }

    #[test]
    fn live_sdl_audio_advances_while_video_step_is_stalled() {
        let _guard = SDL_TEST.lock().unwrap();
        let Some(path) = std::env::var_os("NCV2_ROM_PATH") else {
            return;
        };
        let roms = ncv2_rom::RomSet::load(std::path::Path::new(&path))
            .unwrap()
            .0;
        let mut image = Box::new([0; ncv2_audio::shared::LEN]);
        let mut driver = ncv2_audio::driver::SoundDriver::owned(
            &roms,
            &mut ncv2_audio::shared::SharedRam::new(&mut image[..]),
        );
        let cycle = driver.next_tick();
        driver
            .advance_to(
                cycle,
                &mut ncv2_audio::shared::SharedRam::new(&mut image[..]),
            )
            .unwrap();
        let (engine, control) = RealtimeEngine::from_booted(driver, &image[..], cycle, 48_000.0);
        struct Live {
            engine: Option<RealtimeEngine>,
            control: ncv2_audio::realtime::RealtimeControl,
            steps: u32,
        }
        impl Game for Live {
            fn step(&mut self, _: CabinetInputs) -> Result<std::time::Duration> {
                self.steps += 1;
                if self.steps == 2 {
                    let before = self.control.generated_frames();
                    std::thread::sleep(std::time::Duration::from_millis(120));
                    assert!(
                        self.control.generated_frames() > before + 4000,
                        "SDL must generate audio while the video thread is stalled"
                    );
                }
                if self.steps == 3 {
                    return Err(anyhow!("finished"));
                }
                Ok(std::time::Duration::from_secs_f64(
                    384.0 * 264.0 / 6_144_000.0,
                ))
            }
            fn render(&mut self, pixels: &mut [u32]) {
                pixels.fill(0xff00_0000);
            }
            fn drain_audio(&mut self) -> Vec<[i16; 2]> {
                panic!("live SDL must not consume a video-generated PCM queue")
            }
            fn take_realtime_audio(&mut self, _: f64) -> Option<RealtimeEngine> {
                self.engine.take()
            }
        }
        sdl3::hint::set("SDL_VIDEO_DRIVER", "dummy");
        sdl3::hint::set("SDL_AUDIO_DRIVER", "dummy");
        let mut game = Live {
            engine: Some(engine),
            control,
            steps: 0,
        };
        let result = run(
            &mut game,
            "SDL live audio",
            true,
            &Settings {
                vsync: false,
                ..Settings::default()
            },
        );
        assert_eq!(result.unwrap_err().to_string(), "finished");
        assert!(game.engine.is_none());
        assert_eq!(game.control.stats().underruns, 0);
        assert_eq!(game.control.stats().dropped_frames, 0);
    }
}
