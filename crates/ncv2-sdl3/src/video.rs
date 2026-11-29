//! Host GPU presentation, independent of optional effects and game logic.
#![allow(unsafe_code)] // SDL calls stay on the window thread and borrow its canvas.
use anyhow::{Result, ensure};
use sdl3::{
    render::WindowCanvas,
    sys::{gpu::*, render::*},
};

pub fn canvas(window: sdl3::video::Window, gpu_available: bool) -> Result<WindowCanvas> {
    if gpu_available {
        // SDL borrows the live window here. On success its wrapper takes ownership.
        let renderer = unsafe { SDL_CreateGPURenderer(std::ptr::null_mut(), window.raw()) };
        if !renderer.is_null() {
            return Ok(unsafe { WindowCanvas::from_window_and_renderer(window, renderer) });
        }
        eprintln!("GPU renderer unavailable: {}", sdl3::get_error());
    }
    #[cfg(target_os = "macos")]
    let driver = Some(c"metal");
    #[cfg(not(target_os = "macos"))]
    let driver = None;
    Ok(sdl3::render::create_renderer(window, driver)?)
}

/// No owned SDL handles: the caller supplies the live canvas on each wait.
pub struct Output {
    gpu: bool,
}
impl Output {
    pub fn new(canvas: &WindowCanvas) -> Result<Self> {
        let device = unsafe { SDL_GetGPURendererDevice(canvas.raw()) };
        if device.is_null() {
            return Ok(Self { gpu: false });
        }
        // SDL's GPU renderer already requests one frame in 3.4.20. Make our
        // policy explicit as well, rather than relying on a renderer default.
        ensure!(
            unsafe { SDL_SetGPUAllowedFramesInFlight(device, 1) },
            "GPU queue limit: {}",
            sdl3::get_error()
        );
        let driver = unsafe { std::ffi::CStr::from_ptr(SDL_GetGPUDeviceDriver(device)) };
        eprintln!(
            "gpu: driver={}, frames_in_flight=1",
            driver.to_string_lossy()
        );
        Ok(Self { gpu: true })
    }
    pub fn wait_before_input(&self, canvas: &WindowCanvas) -> Result<()> {
        if self.gpu {
            let device = unsafe { SDL_GetGPURendererDevice(canvas.raw()) };
            // Wait for the preceding presenting command buffer before polling
            // controls. This is a GPU fence wait, not a display-scanout promise;
            // SDL may still wait for an image during RenderPresent.
            ensure!(
                unsafe { SDL_WaitForGPUSwapchain(device, canvas.window().raw()) },
                "GPU presentation wait: {}",
                sdl3::get_error()
            );
        }
        Ok(())
    }
}
