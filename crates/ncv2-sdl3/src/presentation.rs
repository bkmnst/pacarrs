//! Independent UI geometry: uniform scaling preserves font pixels on any window.
use sdl3::render::FRect;
pub struct Overlay {
    pub size: (usize, usize),
    pub rect: FRect,
}
pub fn overlay(w: u32, h: u32, smooth: bool) -> Overlay {
    let fit = (w as f32 / 320.0).min(h as f32 / 224.0);
    let scale = if smooth {
        fit.max(1.0)
    } else {
        fit.floor().max(1.0)
    };
    let lw = ((w as f32 / scale).floor() as usize).max(1);
    let lh = ((h as f32 / scale).floor() as usize).max(1);
    let width = lw as f32 * scale;
    let height = lh as f32 * scale;
    Overlay {
        size: (lw, lh),
        rect: FRect::new(
            (w as f32 - width) * 0.5,
            (h as f32 - height) * 0.5,
            width,
            height,
        ),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fullscreen_and_portrait_preserve_uniform_ui_scale() {
        for (w, h) in [(1920, 1080), (1080, 1920), (672, 864), (1279, 719)] {
            for smooth in [false, true] {
                let layout = overlay(w, h, smooth);
                let sx = layout.rect.w / layout.size.0 as f32;
                let sy = layout.rect.h / layout.size.1 as f32;
                assert!((sx - sy).abs() < 0.0001);
                if !smooth {
                    assert_eq!(sx, sx.floor());
                }
                assert!(layout.rect.w <= w as f32 && layout.rect.h <= h as f32);
            }
        }
    }
}
