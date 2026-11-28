//! Display-relevant YGV608 state.
//!
//! This is the *video semantics* the original game targets: two pattern
//! planes, 64 hardware sprites, scroll tables and a 256-entry palette.  The
//! native game code will eventually fill this structure directly; for now it
//! is also loaded from MAME reference captures (see [`crate::capture`]).
//! Field meanings follow MAME 0.276 `ygv608.cpp`, which is the only available
//! reference; Yamaha's datasheet has not been consulted (see
//! `docs/research.md`).

/// R#7 MD: pattern plane mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaneMode {
    /// Two planes, 8-bit pattern names.
    TwoPlane8Bit = 0,
    /// Two planes, 16-bit pattern names (32x32 pages).
    TwoPlane16Bit = 1,
    /// Plane A only, 16-colour patterns, 16-bit names.
    OnePlane16Colour = 2,
    /// Plane A only, 256-colour patterns, 16-bit names.
    OnePlane256Colour = 3,
}

impl PlaneMode {
    pub fn from_bits(bits: u8) -> PlaneMode {
        match bits & 3 {
            0 => PlaneMode::TwoPlane8Bit,
            1 => PlaneMode::TwoPlane16Bit,
            2 => PlaneMode::OnePlane16Colour,
            _ => PlaneMode::OnePlane256Colour,
        }
    }

    pub fn is_one_plane(self) -> bool {
        matches!(
            self,
            PlaneMode::OnePlane16Colour | PlaneMode::OnePlane256Colour
        )
    }

    pub fn uses_16bit_names(self) -> bool {
        self != PlaneMode::TwoPlane8Bit
    }
}

/// R#11 PRM: layer priority, back to front is reversed in the name
/// (`SABDEX` = sprites over A over B).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Priority {
    SpritesAboveA = 0,
    SpritesBelowA = 1,
    SpritesAboveAEx = 2,
    SpritesBelowAEx = 3,
}

impl Priority {
    pub fn from_bits(bits: u8) -> Priority {
        match bits & 3 {
            0 => Priority::SpritesAboveA,
            1 => Priority::SpritesBelowA,
            2 => Priority::SpritesAboveAEx,
            _ => Priority::SpritesBelowAEx,
        }
    }

    pub fn sprites_below_a(self) -> bool {
        matches!(self, Priority::SpritesBelowA | Priority::SpritesBelowAEx)
    }
}

/// Complete display state of the VDP for one frame.
#[derive(Debug, Clone)]
pub struct Ygv608State {
    pub pattern_names: [u8; 4096],
    pub sprite_attributes: [u8; 256],
    /// `[plane][byte]`; plane 0 is A.  Bytes `0x00..0x80` are vertical
    /// (per-column) scroll, `0x80..0xc0` horizontal (per-row) scroll,
    /// `0xc0..0xe0` the page-to-pattern-bank table.
    pub scroll: [[u8; 256]; 2],
    /// 6-bit R, G, B per entry.
    pub palette: [[u8; 3]; 256],
    /// `[plane][base]` pattern base addresses (R#17..R#24).
    pub base_addr: [[u8; 8]; 2],

    pub mode: PlaneMode,
    /// R#8 PGS: `false` = 64x32 pages, `true` = 32x64.
    pub page_size_32x64: bool,
    /// R#9 PTS: pattern size in the planes.
    pub pattern_size: u8,
    /// R#9 SLH / SLV: split-screen scroll division sizes.
    pub h_div_size: u8,
    pub v_div_size: u8,
    /// R#7 DSPE: display enable.
    pub display_enable: bool,
    /// R#7 FLIP: per-pattern flip bits are taken from the name's high byte.
    pub pattern_flip: bool,
    /// R#7 ZRON: rotation/zoom.  Not implemented (MAME also notes it is
    /// unused by ND-1 titles); rendering with it set reports a warning.
    pub roz_enable: bool,
    /// R#10: sprite control.
    pub sprite_disable: bool,
    /// SPAS: `true` = attribute bits select size, aux bits select flips.
    pub sprite_aux_selects_flip: bool,
    pub sprite_aux: u8,
    pub mosaic_a: u8,
    pub mosaic_b: u8,
    /// R#6: sprite pattern bank.
    pub sprite_bank: u8,
    /// R#11.
    pub plane_a_transparent: bool,
    pub plane_b_transparent: bool,
    pub priority: Priority,
    /// R#12: colour-fetch modes (0 = from attribute).
    pub plane_a_colour_fetch: u8,
    pub plane_b_colour_fetch: u8,
    pub sprite_colour_fetch: u8,
    /// R#13.
    pub border_colour: u8,
    /// ND-1 board latch (`0xc3ff0c`), selects a quarter of the 8 MiB region.
    pub gfx_bank: u8,
    /// Visible size in pixels (`display_width / 2`, `display_height`).
    pub width: usize,
    pub height: usize,
}

impl Default for Ygv608State {
    fn default() -> Self {
        Ygv608State {
            pattern_names: [0; 4096],
            sprite_attributes: [0; 256],
            scroll: [[0; 256]; 2],
            palette: [[0; 3]; 256],
            base_addr: [[0; 8]; 2],
            mode: PlaneMode::TwoPlane8Bit,
            page_size_32x64: false,
            pattern_size: 0,
            h_div_size: 0,
            v_div_size: 0,
            display_enable: false,
            pattern_flip: false,
            roz_enable: false,
            sprite_disable: false,
            sprite_aux_selects_flip: false,
            sprite_aux: 0,
            mosaic_a: 0,
            mosaic_b: 0,
            sprite_bank: 0,
            plane_a_transparent: false,
            plane_b_transparent: false,
            priority: Priority::SpritesAboveA,
            plane_a_colour_fetch: 0,
            plane_b_colour_fetch: 0,
            sprite_colour_fetch: 0,
            border_colour: 0,
            gfx_bank: 0,
            width: 288,
            height: 224,
        }
    }
}

impl Ygv608State {
    /// Page dimensions in patterns (MAME `pattern_mode_setup`).
    pub fn page_dims(&self) -> (usize, usize) {
        if self.mode == PlaneMode::TwoPlane16Bit {
            (32, 32)
        } else if self.page_size_32x64 {
            (32, 64)
        } else {
            (64, 32)
        }
    }

    pub(crate) fn pny_shift(&self) -> u32 {
        if self.page_dims().0 == 32 { 5 } else { 6 }
    }

    pub(crate) fn base_y_shift(&self) -> u32 {
        if self.page_dims().1 == 32 { 2 } else { 3 }
    }

    pub(crate) fn na8_mask(&self) -> u32 {
        if self.pattern_flip { 0x03 } else { 0x0f }
    }

    /// MAME `m_col_shift`, derived from SLV and PTS.
    pub(crate) fn col_shift(&self) -> i32 {
        if self.v_div_size == 0 {
            return 8;
        }
        let shift = i32::from(self.v_div_size) - if self.pattern_size == 0 { 4 } else { 5 };
        if shift < 0 { 8 } else { shift }
    }

    /// RGB888 of a palette entry (MAME `pal6bit`).
    pub fn rgb(&self, index: u8) -> [u8; 3] {
        self.palette[usize::from(index)].map(pal6bit)
    }
}

/// Expand a 6-bit colour component to 8 bits.
pub fn pal6bit(value: u8) -> u8 {
    let v = value & 0x3f;
    (v << 2) | (v >> 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pal6bit_matches_mame() {
        assert_eq!(pal6bit(0), 0);
        assert_eq!(pal6bit(0x3f), 0xff);
        assert_eq!(pal6bit(0x20), 0x82);
        assert_eq!(pal6bit(0xff), 0xff); // upper bits ignored
    }

    #[test]
    fn page_geometry() {
        let mut s = Ygv608State::default();
        assert_eq!(s.page_dims(), (64, 32));
        assert_eq!((s.pny_shift(), s.base_y_shift()), (6, 2));
        s.page_size_32x64 = true;
        assert_eq!(s.page_dims(), (32, 64));
        assert_eq!((s.pny_shift(), s.base_y_shift()), (5, 3));
        s.mode = PlaneMode::TwoPlane16Bit;
        assert_eq!(s.page_dims(), (32, 32));
    }
}
