//! Optional GPU CRT pass. Texture sampling follows the selected game filter.
//! SDL 3.4 GPU renderer interfaces: COLOR0/location 0, TEXCOORD0/location 1.
#![allow(unsafe_code)] // SDL owns the device; handles are released before its canvas.
use anyhow::{Result, anyhow, ensure};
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

#[derive(Debug)]
pub struct Crt {
    renderer: *mut SDL_Renderer,
    device: *mut SDL_GPUDevice,
    shader: *mut SDL_GPUShader,
    state: *mut SDL_GPURenderState,
}
impl Crt {
    pub fn new(canvas: &WindowCanvas) -> Result<Self> {
        let renderer = canvas.raw();
        let device = unsafe { SDL_GetGPURendererDevice(renderer) };
        ensure!(!device.is_null(), "renderer has no GPU shader support");
        #[cfg(target_os = "windows")]
        let (code, format, entry) = (windows::compile()?, SDL_GPU_SHADERFORMAT_DXBC, c"main");
        #[cfg(target_os = "macos")]
        let (code, format, entry) = (
            include_bytes!("../shaders/crt.metal").as_slice(),
            SDL_GPU_SHADERFORMAT_MSL,
            c"main0",
        );
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let (code, format, entry) = (
            include_bytes!("../shaders/crt.spv").as_slice(),
            SDL_GPU_SHADERFORMAT_SPIRV,
            c"main",
        );
        let info = SDL_GPUShaderCreateInfo {
            code_size: code.len(),
            code: code.as_ptr(),
            entrypoint: entry.as_ptr(),
            format,
            stage: SDL_GPU_SHADERSTAGE_FRAGMENT,
            num_samplers: 1,
            num_uniform_buffers: 1,
            ..Default::default()
        };
        let shader = unsafe { SDL_CreateGPUShader(device, &info) };
        ensure!(!shader.is_null(), "CRT shader: {}", sdl3::get_error());
        let state = unsafe {
            SDL_CreateGPURenderState(
                renderer,
                &SDL_GPURenderStateCreateInfo {
                    fragment_shader: shader,
                    ..Default::default()
                },
            )
        };
        if state.is_null() {
            unsafe { SDL_ReleaseGPUShader(device, shader) };
            return Err(anyhow!("CRT state: {}", sdl3::get_error()));
        }
        Ok(Self {
            renderer,
            device,
            shader,
            state,
        })
    }
    pub fn begin(&self, rotation: u16, height: f32) -> Result<()> {
        let vertical = rotation % 180 == 90;
        let lines = if vertical { 288.0 } else { 224.0 };
        let data = [
            lines,
            if vertical { 0.0 } else { 1.0 },
            if height >= lines * 1.5 { 0.14 } else { 0.0 },
            0.10f32,
        ];
        // Both APIs copy/queue data on this renderer's video thread.
        ensure!(
            unsafe {
                SDL_SetGPURenderStateFragmentUniforms(self.state, 0, data.as_ptr().cast(), 16)
            },
            "CRT uniforms: {}",
            sdl3::get_error()
        );
        ensure!(
            unsafe { SDL_SetGPURenderState(self.renderer, self.state) },
            "CRT activation: {}",
            sdl3::get_error()
        );
        Ok(())
    }
    pub fn end(&self) -> Result<()> {
        ensure!(
            unsafe { SDL_SetGPURenderState(self.renderer, std::ptr::null_mut()) },
            "CRT deactivation: {}",
            sdl3::get_error()
        );
        Ok(())
    }
}
impl Drop for Crt {
    fn drop(&mut self) {
        // The caller declares the pass after its canvas, so this runs first.
        unsafe {
            SDL_SetGPURenderState(self.renderer, std::ptr::null_mut());
            SDL_FlushRenderer(self.renderer);
            SDL_DestroyGPURenderState(self.state);
            SDL_ReleaseGPUShader(self.device, self.shader);
        }
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::*;
    use std::ffi::{c_char, c_void};
    #[repr(C)]
    struct Blob {
        vtable: *const BlobVtable,
    }
    #[repr(C)]
    struct BlobVtable {
        query_interface: *const c_void,
        add_ref: *const c_void,
        release: unsafe extern "system" fn(*mut Blob) -> u32,
        buffer: unsafe extern "system" fn(*mut Blob) -> *mut c_void,
        size: unsafe extern "system" fn(*mut Blob) -> usize,
    }
    #[link(name = "d3dcompiler")]
    unsafe extern "system" {
        fn D3DCompile(
            source: *const c_void,
            size: usize,
            name: *const c_char,
            defines: *const c_void,
            include: *mut c_void,
            entry: *const c_char,
            target: *const c_char,
            flags: u32,
            flags2: u32,
            code: *mut *mut Blob,
            errors: *mut *mut Blob,
        ) -> i32;
    }
    // ID3DBlob buffers remain valid until Release; copy them before freeing.
    unsafe fn take(blob: *mut Blob) -> Vec<u8> {
        if blob.is_null() {
            return vec![];
        }
        unsafe {
            let v = &*(*blob).vtable;
            let bytes =
                std::slice::from_raw_parts((v.buffer)(blob).cast::<u8>(), (v.size)(blob)).to_vec();
            (v.release)(blob);
            bytes
        }
    }
    pub fn compile() -> Result<Vec<u8>> {
        let source = include_bytes!("../shaders/crt.hlsl");
        let mut code = std::ptr::null_mut();
        let mut errors = std::ptr::null_mut();
        let result = unsafe {
            D3DCompile(
                source.as_ptr().cast(),
                source.len(),
                c"crt.hlsl".as_ptr(),
                std::ptr::null(),
                std::ptr::null_mut(),
                c"main".as_ptr(),
                c"ps_5_1".as_ptr(),
                1 << 15,
                0,
                &mut code,
                &mut errors,
            )
        };
        let bytes = unsafe { take(code) };
        let errors = unsafe { take(errors) };
        ensure!(
            result >= 0 && !bytes.is_empty(),
            "CRT HLSL: {}",
            String::from_utf8_lossy(&errors)
        );
        Ok(bytes)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    #[test]
    fn gpu_pass_changes_game_pixels_and_leaves_subsequent_ui_unfiltered() {
        let _guard = crate::tests::SDL_TEST.lock().unwrap();
        sdl3::hint::set("SDL_VIDEO_DRIVER", "offscreen");
        let sdl = sdl3::init().unwrap();
        let video = sdl.video().unwrap();
        let window = video.window("offscreen CRT", 64, 64).build().unwrap();
        let renderer = unsafe { SDL_CreateGPURenderer(std::ptr::null_mut(), std::ptr::null_mut()) };
        if renderer.is_null() {
            eprintln!("offscreen GPU unavailable: {}", sdl3::get_error());
            return;
        }
        let mut canvas = unsafe { WindowCanvas::from_window_and_renderer(window, renderer) };
        let crt = Crt::new(&canvas).unwrap();
        let creator = canvas.texture_creator();
        let mut white = creator
            .create_texture_streaming(sdl3::pixels::PixelFormat::ARGB8888, 16, 16)
            .unwrap();
        white.update(None, &[128u8; 16 * 16 * 4], 16 * 4).unwrap();
        let mut target = creator
            .create_texture_target(sdl3::pixels::PixelFormat::ARGB8888, 64, 64)
            .unwrap();
        canvas
            .with_texture_canvas(&mut target, |c| {
                crt.begin(90, 576.0).unwrap();
                c.copy(&white, None, None).unwrap();
                crt.end().unwrap();
                c.set_draw_color(sdl3::pixels::Color::RGB(17, 33, 65));
                c.fill_rect(sdl3::rect::Rect::new(0, 0, 16, 16)).unwrap();
                let surface = c.read_pixels(None).unwrap();
                surface.with_lock(|bytes| {
                    let pitch = surface.pitch() as usize;
                    let color = &bytes[4 * pitch + 4 * 4..4 * pitch + 4 * 4 + 4];
                    assert_eq!(color[..3], [65, 33, 17]); // BGRA target; no CRT mask on UI.
                    let row = &bytes[32 * pitch..32 * pitch + 64 * 4];
                    let values: std::collections::HashSet<_> =
                        row.chunks_exact(4).map(|p| p[..3].to_vec()).collect();
                    assert!(values.len() >= 3, "CRT RGB mask was not applied");
                });
            })
            .unwrap();
    }
}

#[cfg(all(test, target_os = "windows"))]
mod windows_tests {
    #[test]
    fn hlsl_compiles_to_dxbc_without_a_gpu() {
        let code = super::windows::compile().unwrap();
        assert_eq!(&code[..4], b"DXBC");
    }
}
