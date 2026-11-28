//! Software renderer for [`Ygv608State`].
//!
//! The composition order, tile lookup, page/bank arithmetic, scrolling,
//! sprite wrap-around and mosaic are transcribed from MAME 0.276
//! `ygv608_device::screen_update`, `get_tile_info_*`, `draw_sprites` and
//! `draw_mosaic`, including MAME's quirks, because MAME is the reference the
//! output is verified against pixel-for-pixel.  Deviations from real
//! hardware that MAME may have are tracked in `docs/accuracy.md`.

use crate::pattern::{PatternRom, PatternSize};
use crate::ygv608::{PlaneMode, Ygv608State};

/// A frame of palette indices or packed colours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame<T> {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<T>,
}

impl<T: Copy> Frame<T> {
    pub fn filled(width: usize, height: usize, value: T) -> Self {
        Frame {
            width,
            height,
            pixels: vec![value; width * height],
        }
    }

    pub fn get(&self, x: usize, y: usize) -> T {
        self.pixels[y * self.width + x]
    }

    /// Rotate 90 degrees clockwise (MAME `ROT90`, used by every ND-1
    /// Namco Classics title: the cabinet monitor is mounted vertically).
    pub fn rotate_cw(&self) -> Frame<T> {
        let mut pixels = Vec::with_capacity(self.pixels.len());
        for out_y in 0..self.width {
            for out_x in 0..self.height {
                pixels.push(self.get(out_y, self.height - 1 - out_x));
            }
        }
        Frame {
            width: self.height,
            height: self.width,
            pixels,
        }
    }
}

/// Non-fatal conditions where the output may not match the hardware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderWarning {
    /// R#7 ZRON is set; rotation/zoom is not implemented.
    RozIgnored,
    /// PTS selects 32x32 or 64x64 plane patterns; like MAME these are drawn
    /// as 16x16.
    LargePlanePatterns,
}

#[derive(Clone, Copy)]
struct TileInfo {
    code: u32,
    colour: u8,
    flip_x: bool,
    flip_y: bool,
    eight_bpp: bool,
}

const SPRITE_LIMITS: [i32; 4] = [512 - 8, 512 - 16, 512 - 32, 512 - 64];
const SPRITE_BANK_SIZE: [u32; 4] = [0x10000, 0x4000, 0x1000, 0x400];
const SPRITE_SHIFT: [u32; 4] = [8, 6, 4, 2];
const SPRITE_MASK: [u32; 4] = [0xff, 0xfc, 0xf0, 0xc0];
const SPF_SHIFT: [i32; 4] = [-1, 0, 1, 2];

struct Renderer<'a> {
    s: &'a Ygv608State,
    rom: PatternRom<'a>,
    large: bool,
}

impl Renderer<'_> {
    /// MAME `get_col_division`.
    fn col_division(&self, raw_col: usize) -> usize {
        if self.s.v_div_size & 4 == 0 {
            return 0;
        }
        ((raw_col >> self.s.col_shift()) * 2) & 0x7f
    }

    /// MAME `get_row_division`.
    fn row_division(&self, raw_row: usize) -> usize {
        if self.s.h_div_size == 0 {
            return 0;
        }
        (raw_row & (self.s.page_dims().1 / 2 - 1)) * 2
    }

    /// MAME `get_tile_info_{A,B}_{8,16}`.
    fn tile_info(&self, plane: usize, col: usize, row: usize) -> TileInfo {
        let s = self.s;
        let (page_x, page_y) = s.page_dims();
        let eight_bpp = plane == 0 && s.mode == PlaneMode::OnePlane256Colour;
        let blank = TileInfo {
            code: 0,
            colour: 0,
            flip_x: false,
            flip_y: false,
            eight_bpp,
        };
        if col >= page_x || row >= page_y {
            return blank;
        }
        let bits16 = u32::from(s.mode.uses_16bit_names());
        let name_base = if plane == 0 {
            0
        } else {
            (page_y << s.pny_shift()) << bits16
        };
        let i = name_base + (((row << s.pny_shift()) + col) << bits16);
        let mut code = u32::from(s.pattern_names[i]);
        let mut colour = 0u8;
        let (mut flip_x, mut flip_y) = (false, false);
        if bits16 != 0 {
            let high = s.pattern_names[i + 1];
            code += (u32::from(high) & s.na8_mask()) << 8;
            // The attribute colour is only meaningful for 16-colour patterns.
            if !eight_bpp {
                colour = high >> 4;
            }
            if s.pattern_flip {
                flip_x = high & 0x08 != 0;
                flip_y = high & 0x04 != 0;
            }
        }

        let page = if s.v_div_size != 0 {
            0
        } else {
            let scroll = &s.scroll[plane];
            let tc = self.col_division(col);
            let sy = usize::from(scroll[tc]) + ((usize::from(scroll[tc + 1]) & 0x0f) << 8);
            let sx = usize::from(scroll[0x80]) + ((usize::from(scroll[0x81]) & 0x0f) << 8);
            if !self.large {
                let (x, y) = (sx + col * 8, sy + row * 8);
                match (s.mode, s.page_size_32x64) {
                    (PlaneMode::TwoPlane16Bit, _) => (x % 1024) / 256 + ((y % 2048) / 256) * 4,
                    (_, true) => (x % 2048) / 512 + ((y % 2048) / 256) * 4,
                    (_, false) => (x % 2048) / 256 + ((y % 2048) / 512) * 8,
                }
            } else {
                let (x, y) = (sx + col * 16, sy + row * 16);
                match (s.mode, s.page_size_32x64) {
                    (PlaneMode::TwoPlane16Bit, _) => (x % 2048) / 512 + (y / 512) * 4,
                    (_, true) => x / 512 + (y / 1024) * 8,
                    (_, false) => x / 1024 + (y / 512) * 4,
                }
            }
        } & 0x1f;

        let page_shift = if self.large { 8 } else { 10 };
        code += u32::from(s.scroll[plane][0xc0 + page]) << page_shift;
        code += u32::from(s.base_addr[plane][row >> s.base_y_shift()]) << 8;

        let elements = match (eight_bpp, self.large) {
            (false, false) => self.rom.count_4bpp(PatternSize::S8),
            (false, true) => self.rom.count_4bpp(PatternSize::S16),
            (true, large) => self.rom.count_8bpp(large),
        };
        if code >= elements {
            code = 0;
        }

        let fetch = if plane == 0 {
            s.plane_a_colour_fetch
        } else {
            s.plane_b_colour_fetch
        };
        if fetch != 0 && !eight_bpp {
            let shift = if self.large {
                u32::from(fetch) * 2
            } else {
                (u32::from(fetch) - 1) * 2
            };
            colour = ((code >> shift) & 0x0f) as u8;
        }

        let bank = u32::from(s.gfx_bank);
        code += bank
            * match (eight_bpp, self.large) {
                (false, false) => 0x10000,
                (true, false) => 0x8000,
                (false, true) => 0x4000,
                (true, true) => 0x2000,
            };
        TileInfo {
            code,
            colour: colour & 0x0f,
            flip_x,
            flip_y,
            eight_bpp,
        }
    }

    /// Draw a plane, mapping its transparent raw pen to index zero.
    /// When compositing directly, transparent layers preserve the destination
    /// at index zero, matching the cleared work buffer followed by `copy`.
    fn draw_plane(
        &self,
        plane: usize,
        work: &mut Frame<u8>,
        transparent_pen: Option<u8>,
        transparent: bool,
    ) {
        let s = self.s;
        let tile = if self.large { 16 } else { 8 };
        let (page_x, page_y) = s.page_dims();
        let (map_w, map_h) = (page_x * tile, page_y * tile);
        let scroll = &s.scroll[plane];
        let word =
            |offset: usize| usize::from(scroll[offset]) + (usize::from(scroll[offset + 1]) << 8);

        // Per-source-column vertical scroll and per-source-row horizontal
        // scroll, as configured by MAME (one of the two is a single value).
        let column_mode = s.h_div_size == 0;
        let mut col_scroll = [0usize; 64];
        let mut row_scroll = [0usize; 64];
        if column_mode {
            for (c, value) in col_scroll.iter_mut().enumerate().take(page_x) {
                *value = word(self.col_division(c)) & (map_h - 1);
            }
            row_scroll[0] = word(0x80) & (map_w - 1);
        } else {
            col_scroll[0] = word(0) & (map_h - 1);
            for (r, value) in row_scroll.iter_mut().enumerate().take(page_y) {
                *value = word(0x80 + self.row_division(r)) & (map_w - 1);
            }
        }

        let shift = if self.large { 4 } else { 3 };
        for y in 0..work.height {
            let mut x = 0;
            while x < work.width {
                let (src_x, src_y) = if column_mode {
                    let src_x = (x + row_scroll[0]) & (map_w - 1);
                    (src_x, (y + col_scroll[src_x >> shift]) & (map_h - 1))
                } else {
                    let src_y = (y + col_scroll[0]) & (map_h - 1);
                    ((x + row_scroll[src_y >> shift]) & (map_w - 1), src_y)
                };
                let info = self.tile_info(plane, src_x >> shift, src_y >> shift);
                let tx = src_x & (tile - 1);
                let ty = src_y & (tile - 1);
                let ty = if info.flip_y { tile - 1 - ty } else { ty };
                let row = self.rom.row(self.large, info.eight_bpp, info.code, ty);
                let run = (tile - tx).min(work.width - x);
                let dest = &mut work.pixels[y * work.width + x..y * work.width + x + run];
                for (offset, dest) in dest.iter_mut().enumerate() {
                    let px = tx + offset;
                    let px = if info.flip_x { tile - 1 - px } else { px };
                    let pen = row.pen(px);
                    let index = if transparent_pen == Some(pen) {
                        0
                    } else if info.eight_bpp {
                        pen
                    } else {
                        info.colour * 16 + pen
                    };
                    if !transparent || index != 0 {
                        *dest = index;
                    }
                }
                x += run;
            }
        }
    }

    #[cfg(test)]
    fn draw_plane_reference(
        &self,
        plane: usize,
        work: &mut Frame<u8>,
        transparent_pen: Option<u8>,
    ) {
        let s = self.s;
        let tile = if self.large { 16 } else { 8 };
        let (page_x, page_y) = s.page_dims();
        let (map_w, map_h) = (page_x * tile, page_y * tile);
        let scroll = &s.scroll[plane];
        let word =
            |offset: usize| usize::from(scroll[offset]) + (usize::from(scroll[offset + 1]) << 8);

        // Per-source-column vertical scroll and per-source-row horizontal
        // scroll, as configured by MAME (one of the two is a single value).
        let column_mode = s.h_div_size == 0;
        let mut col_scroll = [0usize; 64];
        let mut row_scroll = [0usize; 64];
        if column_mode {
            for (c, value) in col_scroll.iter_mut().enumerate().take(page_x) {
                *value = word(self.col_division(c)) % map_h;
            }
            row_scroll[0] = word(0x80) % map_w;
        } else {
            col_scroll[0] = word(0) % map_h;
            for (r, value) in row_scroll.iter_mut().enumerate().take(page_y) {
                *value = word(0x80 + self.row_division(r)) % map_w;
            }
        }

        let size = if self.large {
            PatternSize::S16
        } else {
            PatternSize::S8
        };
        for y in 0..work.height {
            // Scroll selects the same tile for a run of 8 or 16 pixels.
            // Keep the complete lookup key: column scroll can change source Y
            // between runs, and row scroll can wrap source X mid-scanline.
            let mut cached: Option<((usize, usize), TileInfo)> = None;
            for x in 0..work.width {
                let (src_x, src_y) = if column_mode {
                    let src_x = (x + row_scroll[0]) % map_w;
                    (src_x, (y + col_scroll[src_x / tile]) % map_h)
                } else {
                    let src_y = (y + col_scroll[0]) % map_h;
                    ((x + row_scroll[src_y / tile]) % map_w, src_y)
                };
                let key = (src_x / tile, src_y / tile);
                let info = match cached {
                    Some((previous, info)) if previous == key => info,
                    _ => {
                        let info = self.tile_info(plane, key.0, key.1);
                        cached = Some((key, info));
                        info
                    }
                };
                let mut tx = src_x % tile;
                let mut ty = src_y % tile;
                if info.flip_x {
                    tx = tile - 1 - tx;
                }
                if info.flip_y {
                    ty = tile - 1 - ty;
                }
                let (pen, index) = if info.eight_bpp {
                    let pen = self.rom.pen_8bpp(self.large, info.code, tx, ty);
                    (pen, pen)
                } else {
                    let pen = self.rom.pen_4bpp(size, info.code, tx, ty);
                    (pen, info.colour * 16 + pen)
                };
                if transparent_pen != Some(pen) {
                    work.pixels[y * work.width + x] = index;
                }
            }
        }
    }

    fn draw_sprites(&self, out: &mut Frame<u8>) {
        let s = self.s;
        if !s.display_enable || s.sprite_disable {
            return;
        }
        for sprite in (0..64).rev() {
            let a = &s.sprite_attributes[sprite * 4..sprite * 4 + 4];
            let (raw_sy, raw_sx, attr, name) = (a[0], a[1], a[2], a[3]);
            let mut colour = (attr >> 4) & 0x0f;
            let sx = (i32::from(attr & 0x02) << 7) | i32::from(raw_sx);
            let sy = (((i32::from(attr & 0x01) << 8) | i32::from(raw_sy)) + 1) & 0x1ff;
            let attr_bits = (attr & 0x0c) >> 2;
            let aux = s.sprite_aux & 3;
            let (size, flip_x, flip_y) = if s.sprite_aux_selects_flip {
                (attr_bits, aux & 2 != 0, aux & 1 != 0)
            } else {
                (aux, attr_bits & 2 != 0, attr_bits & 1 != 0)
            };
            let size_index = usize::from(size);
            let pattern_size = PatternSize::from_index(size);
            let mut code = ((u32::from(s.sprite_bank) & SPRITE_MASK[size_index])
                << SPRITE_SHIFT[size_index])
                | u32::from(name);
            if s.sprite_colour_fetch != 0 {
                let shift = (i32::from(s.sprite_colour_fetch) + SPF_SHIFT[size_index]) * 2;
                colour = ((code >> shift) & 0x0f) as u8;
            }
            if code >= self.rom.count_4bpp(pattern_size) {
                code = 0;
            }
            code += u32::from(s.gfx_bank) * SPRITE_BANK_SIZE[size_index];

            let positions = [
                (sx, sy),
                (sx - 512, sy),
                (sx, sy - 512),
                (sx - 512, sy - 512),
            ];
            let mut count = 1;
            if sx > SPRITE_LIMITS[size_index] || sy > SPRITE_LIMITS[size_index] {
                count = 4;
            }
            let side = pattern_size.pixels();
            for &(px, py) in &positions[..count] {
                self.blit_sprite(
                    out,
                    pattern_size,
                    code,
                    colour,
                    flip_x,
                    flip_y,
                    px,
                    py,
                    side,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn blit_sprite(
        &self,
        out: &mut Frame<u8>,
        size: PatternSize,
        code: u32,
        colour: u8,
        flip_x: bool,
        flip_y: bool,
        px: i32,
        py: i32,
        side: usize,
    ) {
        // Sprites are clipped to the 512x512 sprite space and the screen.
        let clip_w = out.width.min(512) as i32;
        let clip_h = out.height.min(512) as i32;
        for y in 0..side {
            let dy = py + y as i32;
            if dy < 0 || dy >= clip_h {
                continue;
            }
            let ty = if flip_y { side - 1 - y } else { y };
            for x in 0..side {
                let dx = px + x as i32;
                if dx < 0 || dx >= clip_w {
                    continue;
                }
                let tx = if flip_x { side - 1 - x } else { x };
                let pen = self.rom.pen_4bpp(size, code, tx, ty);
                if pen != 0 {
                    out.pixels[dy as usize * out.width + dx as usize] = colour * 16 + pen;
                }
            }
        }
    }
}

/// MAME `draw_mosaic`.
fn mosaic(frame: &mut Frame<u8>, n: u8) {
    if n == 0 {
        return;
    }
    let mask = !((1usize << n) - 1);
    for y in 0..frame.height {
        for x in 0..frame.width {
            let value = frame.get(x & mask, y & mask);
            frame.pixels[y * frame.width + x] = value;
        }
    }
}

fn copy(dest: &mut Frame<u8>, src: &Frame<u8>, transparent: bool) {
    for (d, &s) in dest.pixels.iter_mut().zip(&src.pixels) {
        if !transparent || s != 0 {
            *d = s;
        }
    }
}

/// Render a frame of palette indices in native (unrotated) orientation.
pub fn render_indexed(state: &Ygv608State, graphics: &[u8]) -> (Frame<u8>, Vec<RenderWarning>) {
    let mut scratch = RenderScratch::default();
    render_indexed_into(state, graphics, &mut scratch);
    (
        Frame {
            width: state.width,
            height: state.height,
            pixels: scratch.indexed_out,
        },
        scratch.warnings,
    )
}

/// Reusable storage for native rendering. Warm rendering does not allocate.
#[derive(Debug)]
pub struct RenderScratch {
    pub indexed_out: Vec<u8>,
    pub work: Vec<u8>,
    pub warnings: Vec<RenderWarning>,
}

impl Default for RenderScratch {
    fn default() -> Self {
        Self {
            indexed_out: Vec::new(),
            work: Vec::new(),
            warnings: Vec::with_capacity(2),
        }
    }
}

/// Packed destination pixel layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    Xrgb8888,
    Argb8888,
    Rgb565,
}

/// Render without rotating or allocating after storage has warmed up.
pub fn render_indexed_into<'a>(
    state: &Ygv608State,
    graphics: &[u8],
    scratch: &'a mut RenderScratch,
) -> &'a [u8] {
    scratch.warnings.clear();
    if state.roz_enable {
        scratch.warnings.push(RenderWarning::RozIgnored);
    }
    if state.pattern_size >= 2 {
        scratch.warnings.push(RenderWarning::LargePlanePatterns);
    }
    let r = Renderer {
        s: state,
        rom: PatternRom::new(graphics),
        large: state.pattern_size != 0,
    };
    let (w, h) = (state.width, state.height);
    let mut out = Frame {
        width: w,
        height: h,
        pixels: std::mem::take(&mut scratch.indexed_out),
    };
    out.pixels.resize(w * h, 0);
    out.pixels.fill(state.border_colour);
    let mut work = Frame {
        width: w,
        height: h,
        pixels: std::mem::take(&mut scratch.work),
    };
    work.pixels.resize(w * h, 0);
    if !state.mode.is_one_plane() {
        if state.mosaic_b == 0 {
            if state.display_enable {
                r.draw_plane(1, &mut out, None, state.plane_b_transparent);
            } else if !state.plane_b_transparent {
                out.pixels.fill(0);
            }
        } else {
            work.pixels.fill(0);
            if state.display_enable {
                r.draw_plane(1, &mut work, None, false);
            }
            mosaic(&mut work, state.mosaic_b);
            copy(&mut out, &work, state.plane_b_transparent);
        }
    }
    if state.priority.sprites_below_a() {
        r.draw_sprites(&mut out);
    }
    if state.mosaic_a == 0 {
        if state.display_enable {
            r.draw_plane(
                0,
                &mut out,
                Some(state.border_colour),
                state.plane_a_transparent,
            );
        } else if !state.plane_a_transparent {
            out.pixels.fill(0);
        }
    } else {
        work.pixels.fill(0);
        if state.display_enable {
            r.draw_plane(0, &mut work, Some(state.border_colour), false);
        }
        mosaic(&mut work, state.mosaic_a);
        copy(&mut out, &work, state.plane_a_transparent);
    }
    if !state.priority.sprites_below_a() {
        r.draw_sprites(&mut out);
    }
    scratch.indexed_out = out.pixels;
    scratch.work = work.pixels;
    &scratch.indexed_out
}

/// Convert the native frame directly into caller-owned packed pixels.
pub fn render_native_into(
    state: &Ygv608State,
    graphics: &[u8],
    scratch: &mut RenderScratch,
    format: PixelFormat,
    dst: &mut [u32],
) {
    let indices = render_indexed_into(state, graphics, scratch);
    assert_eq!(dst.len(), indices.len());
    let lut: [u32; 256] = std::array::from_fn(|i| {
        let [r, g, b] = state.rgb(i as u8);
        let rgb = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
        match format {
            PixelFormat::Xrgb8888 => rgb,
            PixelFormat::Argb8888 => rgb | 0xff00_0000,
            PixelFormat::Rgb565 => {
                ((u32::from(r) >> 3) << 11) | ((u32::from(g) >> 2) << 5) | (u32::from(b) >> 3)
            }
        }
    });
    for (out, &index) in dst.iter_mut().zip(indices) {
        *out = lut[usize::from(index)];
    }
}

/// Convert palette indices to packed `0x00RRGGBB`.
pub fn to_rgb(state: &Ygv608State, frame: &Frame<u8>) -> Frame<u32> {
    let lut: [u32; 256] = std::array::from_fn(|i| {
        let [r, g, b] = state.rgb(i as u8);
        (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
    });
    Frame {
        width: frame.width,
        height: frame.height,
        pixels: frame.pixels.iter().map(|&i| lut[usize::from(i)]).collect(),
    }
}

/// Render the display as the player sees it: RGB, rotated for the
/// vertically mounted monitor.
pub fn render_screen(state: &Ygv608State, graphics: &[u8]) -> (Frame<u32>, Vec<RenderWarning>) {
    let (indexed, warnings) = render_indexed(state, graphics);
    (to_rgb(state, &indexed).rotate_cw(), warnings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_runs_and_direct_composition_match_pixel_reference() {
        let mut seed = 123u32;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as u8
        };
        for case in 0..256 {
            // Include empty and non-power-of-two synthetic pattern regions.
            let len = [0, 256 * 3, 4096][case % 3];
            let graphics: Vec<u8> = (0..len).map(|_| random()).collect();
            let mut state = Ygv608State {
                width: 73,
                height: 35,
                display_enable: case % 17 != 0,
                mode: PlaneMode::from_bits((case / 2) as u8),
                pattern_size: (case & 1) as u8,
                pattern_flip: true,
                page_size_32x64: case & 8 != 0,
                h_div_size: if case & 16 != 0 { 1 } else { 0 },
                v_div_size: if case & 32 != 0 { 4 } else { 0 },
                plane_a_transparent: case & 64 != 0,
                plane_b_transparent: case & 128 != 0,
                mosaic_a: if case % 3 == 0 { 2 } else { 0 },
                mosaic_b: if case % 5 == 0 { 1 } else { 0 },
                border_colour: (case % 17) as u8,
                gfx_bank: (case & 3) as u8,
                ..Default::default()
            };
            for name in &mut state.pattern_names {
                *name = random();
            }
            for scroll in &mut state.scroll {
                for byte in scroll {
                    *byte = random();
                }
            }
            let renderer = Renderer {
                s: &state,
                rom: PatternRom::new(&graphics),
                large: state.pattern_size != 0,
            };
            let mut expected = Frame::filled(state.width, state.height, state.border_colour);
            let mut work = Frame::filled(state.width, state.height, 0);
            if !state.mode.is_one_plane() {
                if state.display_enable {
                    renderer.draw_plane_reference(1, &mut work, None);
                }
                mosaic(&mut work, state.mosaic_b);
                copy(&mut expected, &work, state.plane_b_transparent);
            }
            work.pixels.fill(0);
            if state.priority.sprites_below_a() {
                renderer.draw_sprites(&mut expected);
            }
            if state.display_enable {
                renderer.draw_plane_reference(0, &mut work, Some(state.border_colour));
            }
            mosaic(&mut work, state.mosaic_a);
            copy(&mut expected, &work, state.plane_a_transparent);
            if !state.priority.sprites_below_a() {
                renderer.draw_sprites(&mut expected);
            }
            assert_eq!(render_indexed(&state, &graphics).0, expected, "case {case}");
        }
    }

    #[test]
    fn native_conversion_matches_rotated_screen_and_reuses_storage() {
        let mut state = Ygv608State {
            width: 288,
            height: 224,
            display_enable: true,
            ..Default::default()
        };

        for (i, colour) in state.palette.iter_mut().enumerate() {
            *colour = [(i & 63) as u8, ((i * 3) & 63) as u8, ((i * 7) & 63) as u8];
        }
        for (i, name) in state.pattern_names.iter_mut().enumerate() {
            *name = (i & 15) as u8;
        }
        let graphics = solid_patterns(16);
        let mut scratch = RenderScratch::default();
        let mut pixels = vec![0; state.width * state.height];
        render_native_into(
            &state,
            &graphics,
            &mut scratch,
            PixelFormat::Xrgb8888,
            &mut pixels,
        );
        let capacities = (
            scratch.indexed_out.capacity(),
            scratch.work.capacity(),
            scratch.warnings.capacity(),
        );
        let native = Frame {
            width: state.width,
            height: state.height,
            pixels: pixels.clone(),
        };
        assert_eq!(native.rotate_cw(), render_screen(&state, &graphics).0);
        render_native_into(
            &state,
            &graphics,
            &mut scratch,
            PixelFormat::Argb8888,
            &mut pixels,
        );
        for (&argb, &rgb) in pixels.iter().zip(&native.pixels) {
            assert_eq!(argb, rgb | 0xff00_0000);
        }
        assert_eq!(
            capacities,
            (
                scratch.indexed_out.capacity(),
                scratch.work.capacity(),
                scratch.warnings.capacity()
            )
        );
    }

    #[test]
    fn rotation_is_clockwise() {
        // 3x2 frame:  a b c      rotated:  d a
        //             d e f                e b
        //                                  f c
        let f = Frame {
            width: 3,
            height: 2,
            pixels: vec!['a', 'b', 'c', 'd', 'e', 'f'],
        };
        let r = f.rotate_cw();
        assert_eq!((r.width, r.height), (2, 3));
        assert_eq!(r.pixels, vec!['d', 'a', 'e', 'b', 'f', 'c']);
    }

    #[test]
    fn mosaic_replicates_block_origin() {
        let mut f = Frame {
            width: 4,
            height: 1,
            pixels: vec![1, 2, 3, 4],
        };
        mosaic(&mut f, 1);
        assert_eq!(f.pixels, vec![1, 1, 3, 3]);
    }

    /// Graphics where 8x8 4bpp pattern `n` is filled with pen `n & 15`.
    fn solid_patterns(count: usize) -> Vec<u8> {
        (0..count)
            .flat_map(|n| std::iter::repeat_n(((n & 15) as u8) * 0x11, 32))
            .collect()
    }

    #[test]
    fn border_shows_through_disabled_display() {
        let gfx = solid_patterns(16);
        let state = Ygv608State {
            border_colour: 7,
            width: 16,
            height: 8,
            ..Default::default()
        };
        let (frame, _) = render_indexed(&state, &gfx);
        // Plane B (two-plane mode) is copied opaquely even when disabled.
        assert!(frame.pixels.iter().all(|&p| p == 0));
        let one_plane = Ygv608State {
            mode: PlaneMode::OnePlane16Colour,
            plane_a_transparent: true,
            ..state
        };
        let (frame, _) = render_indexed(&one_plane, &gfx);
        assert!(frame.pixels.iter().all(|&p| p == 7));
    }

    #[test]
    fn plane_a_over_b_with_scroll() {
        let gfx = solid_patterns(16);
        let mut s = Ygv608State {
            width: 16,
            height: 8,
            display_enable: true,
            plane_a_transparent: true,
            sprite_disable: true,
            ..Default::default()
        };
        let (_, page_y) = s.page_dims();
        // Plane B, 8-bit names: every pattern is #3 (solid pen 3, colour 0).
        let b_base = page_y << 6;
        s.pattern_names[b_base..b_base + 2048].fill(3);
        // Plane A: pattern #0 (transparent) except column 1 -> pattern #5.
        s.pattern_names[1] = 5;
        let (frame, _) = render_indexed(&s, &gfx);
        assert_eq!(frame.get(0, 0), 3);
        assert_eq!(frame.get(8, 0), 5);
        // Scroll plane A left by 8 pixels: column 1 now appears at x=0.
        s.scroll[0][0x80] = 8;
        let (frame, _) = render_indexed(&s, &gfx);
        assert_eq!(frame.get(0, 0), 5);
        assert_eq!(frame.get(8, 0), 3);
    }

    #[test]
    fn sprites_draw_with_wraparound() {
        let gfx = solid_patterns(16);
        let mut s = Ygv608State {
            width: 16,
            height: 16,
            display_enable: true,
            ..Default::default()
        };
        s.mode = PlaneMode::OnePlane16Colour;
        // Sprite 0: 8x8 (aux=0 selects size 8), pattern #9, colour 2,
        // at x = 510 (wraps to -2), y = 0xff + 1 = 256 -> no.  Use y=3.
        s.sprite_attributes[0..4].copy_from_slice(&[2, 0xfe, 0x22, 9]);
        let (frame, _) = render_indexed(&s, &gfx);
        // y = 2 + 1 = 3; x = 0x1fe = 510 -> drawn at -2, covering x 0..=5.
        assert_eq!(frame.get(0, 3), 2 * 16 + 9);
        assert_eq!(frame.get(5, 10), 2 * 16 + 9);
        assert_eq!(frame.get(6, 3), 0);
        assert_eq!(frame.get(0, 2), 0);
    }
}
