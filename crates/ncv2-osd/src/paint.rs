use ncv2_graphics::pattern::{PatternRom, PatternSize};
use ncv2_rom::RomSet;

/// Signed position and unsigned extent; every drawing operation clips.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Borrowed, tightly packed ARGB8888 pixels (straight alpha).
/// Short buffers are allowed: missing pixels are clipped, never indexed.
#[derive(Debug)]
pub struct Surface<'a> {
    pixels: &'a mut [u32],
    pub width: usize,
    pub height: usize,
}

impl<'a> Surface<'a> {
    pub fn new(pixels: &'a mut [u32], width: usize, height: usize) -> Self {
        Self {
            pixels,
            width,
            height,
        }
    }

    pub fn pixel(&mut self, x: i32, y: i32, argb: u32) {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        if x >= self.width || y >= self.height {
            return;
        }
        let Some(index) = y.checked_mul(self.width).and_then(|i| i.checked_add(x)) else {
            return;
        };
        if let Some(dst) = self.pixels.get_mut(index) {
            *dst = blend(*dst, argb);
        }
    }

    /// Alpha-composited fill; work is bounded by the available buffer.
    pub fn fill(&mut self, rect: Rect, argb: u32) {
        if self.width == 0 {
            return;
        }
        let x0 = i64::from(rect.x).max(0) as usize;
        let y0 = i64::from(rect.y).max(0) as usize;
        let x1 = (i64::from(rect.x) + i64::from(rect.width)).max(0) as usize;
        let y1 = (i64::from(rect.y) + i64::from(rect.height)).max(0) as usize;
        let rows = self.height.min(self.pixels.len().div_ceil(self.width));
        for y in y0..y1.min(rows) {
            let base = y * self.width;
            let available = self.width.min(self.pixels.len() - base);
            for x in x0..x1.min(available) {
                self.pixels[base + x] = blend(self.pixels[base + x], argb);
            }
        }
    }

    pub fn panel(&mut self, rect: Rect, fill: u32, border: u32) {
        self.fill(rect, fill);
        if rect.width == 0 || rect.height == 0 {
            return;
        }
        self.fill(Rect { height: 1, ..rect }, border);
        if rect.height > 1 {
            self.fill(
                Rect {
                    y: (i64::from(rect.y) + i64::from(rect.height) - 1)
                        .clamp(i64::from(i32::MIN), i64::from(i32::MAX))
                        as i32,
                    height: 1,
                    ..rect
                },
                border,
            );
        }
        if rect.height > 2 {
            let middle = Rect {
                y: rect.y.saturating_add(1),
                height: rect.height - 2,
                width: 1,
                ..rect
            };
            self.fill(middle, border);
            if rect.width > 1 {
                self.fill(
                    Rect {
                        x: (i64::from(rect.x) + i64::from(rect.width) - 1)
                            .clamp(i64::from(i32::MIN), i64::from(i32::MAX))
                            as i32,
                        ..middle
                    },
                    border,
                );
            }
        }
    }
}

fn blend(dst: u32, src: u32) -> u32 {
    let sa = src >> 24;
    if sa == 255 {
        return src;
    }
    if sa == 0 {
        return dst;
    }
    let da = dst >> 24;
    let a = sa * 255 + da * (255 - sa);
    let mut result = ((a + 127) / 255) << 24;
    for shift in [0, 8, 16] {
        let s = (src >> shift) & 255;
        let d = (dst >> shift) & 255;
        result |= ((s * sa * 255 + d * da * (255 - sa) + a / 2) / a) << shift;
    }
    result
}

/// Service font: ASCII tile codes in graphics bank 0, 4bpp 8×8.
/// `video::write_service_character` (0x18fd0) writes ASCII as tile codes.
/// Graphics are stored sideways; the cabinet output rotates clockwise.
/// Pen 1 is the letter; pen 2 is the original shaded extrusion, excluded
/// so callers can choose a clean 1px shadow. No graphics bytes are embedded.
#[derive(Debug, Clone)]
pub struct RomFont {
    rows: Option<[[u8; 8]; 95]>,
}

impl Default for RomFont {
    fn default() -> Self {
        Self::fallback()
    }
}

impl RomFont {
    /// Only use before a ROM set has been loaded.
    pub const fn fallback() -> Self {
        Self { rows: None }
    }

    pub fn new(roms: &RomSet) -> Self {
        Self::from_graphics(&roms.graphics)
    }

    /// Returns an empty native font for an incomplete graphics region;
    /// fallback is never silently substituted for loaded ROM data.
    pub fn from_graphics(graphics: &[u8]) -> Self {
        let rom = PatternRom::new(graphics);
        let mut rows = [[0; 8]; 95];
        if rom.count_4bpp(PatternSize::S8) >= 127 {
            for (i, glyph) in rows.iter_mut().enumerate() {
                for (y, row) in glyph.iter_mut().enumerate() {
                    for x in 0..8 {
                        if rom.pen_4bpp(PatternSize::S8, i as u32 + 32, y, 7 - x) == 1 {
                            *row |= 1 << x;
                        }
                    }
                }
            }
        }
        Self { rows: Some(rows) }
    }

    pub fn is_native(&self) -> bool {
        self.rows.is_some()
    }

    pub fn glyph(&self, ch: char) -> [u8; 8] {
        let ch = ch.to_ascii_uppercase();
        let ch = if (' '..='~').contains(&ch) {
            ch as usize
        } else {
            b'?' as usize
        };
        if let Some(rows) = &self.rows {
            return rows[ch - 32];
        }
        let mut rows = [0; 8];
        for (y, row) in rows.iter_mut().enumerate().take(7) {
            for x in 0..5 {
                if super::fallback::COLUMNS[(ch - 32) * 5 + x] & (1 << y) != 0 {
                    *row |= 1 << x;
                }
            }
        }
        rows
    }

    pub fn text(
        &self,
        surface: &mut Surface<'_>,
        x: i32,
        y: i32,
        text: &str,
        colour: u32,
        shadow: bool,
    ) {
        let mut at = x;
        let mut line = y;
        for ch in text.chars() {
            if ch == '\n' {
                at = x;
                line = line.saturating_add(10);
                continue;
            }
            let rows = self.glyph(ch);
            let passes = [(1, 1, 0xff000000), (0, 0, colour)];
            for &(dx, dy, ink) in &passes[usize::from(!shadow)..] {
                for (gy, row) in rows.iter().enumerate() {
                    for gx in 0..8 {
                        if row & (1 << gx) != 0 {
                            surface.pixel(
                                at.saturating_add(gx).saturating_add(dx),
                                line.saturating_add(gy as i32).saturating_add(dy),
                                ink,
                            );
                        }
                    }
                }
            }
            at = at.saturating_add(8);
        }
    }

    /// Native 8×8 service arrow icon (ASCII tile '>').
    pub fn cursor(&self, surface: &mut Surface<'_>, x: i32, y: i32, colour: u32) {
        self.text(surface, x, y, ">", colour, true);
    }
}
