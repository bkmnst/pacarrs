//! Shared window, frame pacing, display scaling and cabinet input bindings.

use std::collections::HashSet;
use std::num::NonZeroU32;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use ncv2_graphics::Frame;
use ncv2_input::{CabinetInputs, HostInput};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

#[cfg(feature = "gamepad")]
use crate::gamepad;
use crate::{Settings, present};

/// ND-1 vertical refresh measured on hardware (MAME driver notes).
const REFRESH_HZ: f64 = 59.9648;

/// How a game window presents itself to the desktop.
#[derive(Clone, Copy, Debug)]
pub struct WindowIdentity {
    /// Wayland app id and X11 class; matches the game's `.desktop` file.
    pub app_id: &'static str,
    /// 8-bit RGBA PNG shown as the window and taskbar icon.
    pub icon_png: &'static [u8],
}

/// Decode an 8-bit RGBA PNG into a window icon.
fn window_icon(png_bytes: &[u8]) -> Result<winit::window::Icon> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(png_bytes)).read_info()?;
    let size = reader
        .output_buffer_size()
        .context("icon PNG is too large")?;
    let mut rgba = vec![0; size];
    let info = reader.next_frame(&mut rgba)?;
    anyhow::ensure!(
        info.color_type == png::ColorType::Rgba && info.bit_depth == png::BitDepth::Eight,
        "icon PNG must be 8-bit RGBA"
    );
    rgba.truncate(info.buffer_size());
    Ok(winit::window::Icon::from_rgba(
        rgba,
        info.width,
        info.height,
    )?)
}

struct App<T, F> {
    title: T,
    identity: Option<WindowIdentity>,
    inputs: CabinetInputs,
    tick: F,
    settings: Settings,
    frame: Frame<u32>,
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    held: HashSet<HostInput>,
    alt_down: bool,
    next_tick: Instant,
    period: Duration,
    error: Option<anyhow::Error>,
    #[cfg(feature = "gamepad")]
    pads: Option<gamepad::Gamepads>,
}

impl<T, F> App<T, F>
where
    T: Fn(CabinetInputs) -> String,
    F: FnMut(CabinetInputs) -> Result<(Option<Frame<u32>>, Duration)>,
{
    fn set_fullscreen(&mut self, on: bool) {
        self.settings.fullscreen = on;
        if let Some(window) = &self.window {
            window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        }
    }

    fn create_window(&mut self, event_loop: &ActiveEventLoop) -> Result<()> {
        let scale = f64::from(self.settings.window_scale.clamp(1, 8));
        let attributes = Window::default_attributes()
            .with_title((self.title)(self.inputs))
            .with_inner_size(LogicalSize::new(
                self.frame.width as f64 * scale,
                self.frame.height as f64 * scale,
            ))
            .with_min_inner_size(LogicalSize::new(
                self.frame.width as f64,
                self.frame.height as f64,
            ));
        let mut attributes = attributes;
        if let Some(identity) = self.identity {
            match window_icon(identity.icon_png) {
                Ok(icon) => attributes = attributes.with_window_icon(Some(icon)),
                Err(error) => eprintln!("window icon disabled: {error:#}"),
            }
            // Wayland takes the icon from the `.desktop` file named by the app id.
            #[cfg(target_os = "linux")]
            {
                use winit::platform::x11::WindowAttributesExtX11;
                attributes = attributes.with_name(identity.app_id, identity.app_id);
            }
        }
        let window = Rc::new(event_loop.create_window(attributes)?);
        let context =
            softbuffer::Context::new(window.clone()).map_err(|e| anyhow::anyhow!("{e}"))?;
        let surface = softbuffer::Surface::new(&context, window.clone())
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        self.window = Some(window);
        self.surface = Some(surface);
        if self.settings.fullscreen {
            self.set_fullscreen(true);
        }
        Ok(())
    }

    fn redraw(&mut self) -> Result<()> {
        let (Some(window), Some(surface)) = (&self.window, &mut self.surface) else {
            return Ok(());
        };
        let size = window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return Ok(());
        };
        surface
            .resize(width, height)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let mut buffer = surface.buffer_mut().map_err(|e| anyhow::anyhow!("{e}"))?;
        let (w, h) = (width.get() as usize, height.get() as usize);
        let viewport = present::fit(
            (self.frame.width, self.frame.height),
            (w, h),
            self.settings.integer_scaling,
        );
        present::blit(&self.frame, &mut buffer, w, viewport);
        buffer.present().map_err(|e| anyhow::anyhow!("{e}"))?;
        Ok(())
    }

    fn host_input(&mut self, input: HostInput, down: bool) {
        if down {
            self.held.insert(input);
        } else {
            self.held.remove(&input);
        }
    }

    fn step(&mut self) -> Result<()> {
        #[cfg(feature = "gamepad")]
        if let Some(pads) = &mut self.pads {
            pads.poll(&mut self.held);
        }
        let inputs = self.settings.bindings.resolve(&self.held);
        if inputs != self.inputs {
            self.inputs = inputs;
            if let Some(window) = &self.window {
                window.set_title(&(self.title)(inputs));
            }
        }
        let (frame, period) = (self.tick)(inputs)?;
        self.period = period;
        if let Some(frame) = frame {
            self.frame = frame;
        }
        Ok(())
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: anyhow::Error) {
        self.error = Some(error);
        event_loop.exit();
    }
}

impl<T, F> ApplicationHandler for App<T, F>
where
    T: Fn(CabinetInputs) -> String,
    F: FnMut(CabinetInputs) -> Result<(Option<Frame<u32>>, Duration)>,
{
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            if let Err(error) = self.create_window(event_loop) {
                self.fail(event_loop, error);
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(_) => {
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = self.redraw() {
                    self.fail(event_loop, error);
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => self.alt_down = modifiers.state().alt_key(),
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                let down = event.state == ElementState::Pressed;
                match code {
                    KeyCode::Escape if down => event_loop.exit(),
                    KeyCode::F11 if down && !event.repeat => {
                        self.set_fullscreen(!self.settings.fullscreen)
                    }
                    KeyCode::Enter if down && self.alt_down && !event.repeat => {
                        self.set_fullscreen(!self.settings.fullscreen);
                    }
                    _ => self.host_input(HostInput::Key(format!("{code:?}")), down),
                }
            }
            WindowEvent::Focused(false) => self.held.retain(|i| !matches!(i, HostInput::Key(_))),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() || self.error.is_some() {
            return;
        }
        let now = Instant::now();
        if now >= self.next_tick {
            if let Err(error) = self.step() {
                self.fail(event_loop, error);
                return;
            }
            if let Some(window) = &self.window {
                window.request_redraw();
            }
            let period = self.period;
            self.next_tick += period;
            if self.next_tick < now {
                self.next_tick = now + period; // fell behind; do not spiral
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_tick));
    }
}

/// Tick once per board VBlank. The callback may supply a new frame for display.
pub fn run_window(
    title: impl Fn(CabinetInputs) -> String,
    frame: Frame<u32>,
    file_settings: Settings,
    settings_path: Option<&Path>,
    fullscreen: Option<bool>,
    scale: Option<u32>,
    mut tick: impl FnMut(CabinetInputs) -> Result<Option<Frame<u32>>>,
) -> Result<()> {
    run_window_timed(
        title,
        None,
        frame,
        file_settings,
        settings_path,
        fullscreen,
        scale,
        move |inputs| Ok((tick(inputs)?, Duration::from_secs_f64(1.0 / REFRESH_HZ))),
    )
}

/// Present frames using the emulated screen duration supplied by the runner.
#[allow(clippy::too_many_arguments)]
pub fn run_window_timed(
    title: impl Fn(CabinetInputs) -> String,
    identity: Option<WindowIdentity>,
    frame: Frame<u32>,
    file_settings: Settings,
    settings_path: Option<&Path>,
    fullscreen: Option<bool>,
    scale: Option<u32>,
    tick: impl FnMut(CabinetInputs) -> Result<(Option<Frame<u32>>, Duration)>,
) -> Result<()> {
    let mut settings = file_settings.clone();
    if let Some(fullscreen) = fullscreen {
        settings.fullscreen = fullscreen;
    }
    if let Some(scale) = scale {
        settings.window_scale = scale;
    }
    let baseline_fullscreen = settings.fullscreen;
    let event_loop = EventLoop::new().context("cannot open a window (is a display available?)")?;
    let mut app = App {
        title,
        identity,
        inputs: CabinetInputs::default(),
        tick,
        settings,
        frame,
        window: None,
        surface: None,
        held: HashSet::new(),
        alt_down: false,
        next_tick: Instant::now(),
        period: Duration::from_secs_f64(1.0 / REFRESH_HZ),
        error: None,
        #[cfg(feature = "gamepad")]
        pads: gamepad::Gamepads::new(file_settings.stick_mode, file_settings.stick_deadzone),
    };
    event_loop.run_app(&mut app)?;

    // Persist only what the player changed in the session (the fullscreen
    // toggle), not one-off command-line overrides.
    if app.settings.fullscreen != baseline_fullscreen {
        if let Some(path) = settings_path {
            let updated = Settings {
                fullscreen: app.settings.fullscreen,
                ..file_settings
            };
            if let Err(e) = updated.save(path) {
                eprintln!("could not save settings: {e:#}");
            }
        }
    }
    app.error.map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::window_icon;

    fn png(colour: png::ColorType, pixels: &[u8], width: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, width, 1);
        encoder.set_color(colour);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(pixels)
            .unwrap();
        bytes
    }

    #[test]
    fn icon_accepts_rgba_and_rejects_other_formats() {
        assert!(window_icon(&png(png::ColorType::Rgba, &[255, 0, 0, 255, 0, 0, 0, 0], 2)).is_ok());
        assert!(window_icon(&png(png::ColorType::Rgb, &[255, 0, 0, 0, 0, 0], 2)).is_err());
        assert!(window_icon(b"not a png").is_err());
    }
}
