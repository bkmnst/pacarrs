//! Scaling the game frame into the window surface.

use ncv2_graphics::Frame;

/// Placement of the scaled image inside the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Viewport {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

/// Fit `src` into `dst` preserving the aspect ratio of the source pixels
/// (the arcade monitor's pixels are treated as square, as MAME does for
/// this driver).  With `integer` scaling the factor is a whole number; if
/// the window is smaller than 1x the image is shrunk instead.
pub fn fit(src: (usize, usize), dst: (usize, usize), integer: bool) -> Viewport {
    let (sw, sh) = src;
    let (dw, dh) = dst;
    let scale = (dw as f64 / sw as f64).min(dh as f64 / sh as f64);
    let scale = if integer && scale >= 1.0 {
        scale.floor()
    } else {
        scale
    };
    let width = ((sw as f64 * scale) as usize).clamp(1, dw.max(1));
    let height = ((sh as f64 * scale) as usize).clamp(1, dh.max(1));
    Viewport {
        x: (dw - width.min(dw)) / 2,
        y: (dh - height.min(dh)) / 2,
        width,
        height,
    }
}

/// Nearest-neighbour blit of `frame` into a `dst_width`-pixel-wide buffer,
/// clearing the letterbox to black.
pub fn blit(frame: &Frame<u32>, dst: &mut [u32], dst_width: usize, viewport: Viewport) {
    dst.fill(0);
    if dst_width == 0 {
        return;
    }
    let dst_height = dst.len() / dst_width;
    for y in 0..viewport.height.min(dst_height.saturating_sub(viewport.y)) {
        let sy = y * frame.height / viewport.height;
        let row = &frame.pixels[sy * frame.width..][..frame.width];
        let out = &mut dst[(viewport.y + y) * dst_width + viewport.x..]
            [..viewport.width.min(dst_width - viewport.x)];
        for (x, pixel) in out.iter_mut().enumerate() {
            *pixel = row[x * frame.width / viewport.width];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_fit_letterboxes() {
        assert_eq!(
            fit((224, 288), (1000, 900), true),
            Viewport {
                x: 164,
                y: 18,
                width: 672,
                height: 864
            }
        );
        let smooth = fit((224, 288), (1000, 900), false);
        assert_eq!(smooth.height, 900);
        // Smaller than 1x: shrink rather than overflow.
        let tiny = fit((224, 288), (112, 144), true);
        assert_eq!((tiny.width, tiny.height), (112, 144));
    }

    #[test]
    fn blit_scales_nearest() {
        let frame = Frame {
            width: 2,
            height: 1,
            pixels: vec![1, 2],
        };
        let mut dst = vec![9; 6 * 2];
        blit(
            &frame,
            &mut dst,
            6,
            Viewport {
                x: 1,
                y: 0,
                width: 4,
                height: 2,
            },
        );
        assert_eq!(dst, vec![0, 1, 1, 2, 2, 0, 0, 1, 1, 2, 2, 0]);
    }
}
