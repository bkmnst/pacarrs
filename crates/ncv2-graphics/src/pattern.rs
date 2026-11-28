//! YGV608 pattern (character generator) ROM decoding.
//!
//! Layouts are transcribed from MAME 0.276 `ygv608.cpp` (`pts_*_layout`).
//! 4bpp patterns of every size share one swizzled bit layout: 8x8 blocks
//! are arranged in a Morton-like order inside larger patterns, so a 16x16
//! pattern is exactly four consecutive 8x8 patterns, and so on.  Each pixel
//! is one nibble, high nibble first (MAME plane 0 is the MSB).  8bpp
//! patterns use one byte per pixel.

/// Pattern size in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PatternSize {
    S8 = 0,
    S16 = 1,
    S32 = 2,
    S64 = 3,
}

impl PatternSize {
    pub const ALL: [PatternSize; 4] = [
        PatternSize::S8,
        PatternSize::S16,
        PatternSize::S32,
        PatternSize::S64,
    ];

    pub fn from_index(index: u8) -> PatternSize {
        PatternSize::ALL[usize::from(index & 3)]
    }

    pub fn pixels(self) -> usize {
        8 << (self as usize)
    }
}

const X_BLOCKS: [usize; 8] = [0, 1, 4, 5, 16, 17, 20, 21];
const Y_BLOCKS: [usize; 8] = [0, 2, 8, 10, 32, 34, 40, 42];

/// Bit offset of pixel (x, y) inside a 4bpp pattern of any size.
#[inline]
fn offset_4bpp(x: usize, y: usize) -> usize {
    X_BLOCKS[x >> 3] * 256 + (x & 7) * 4 + Y_BLOCKS[y >> 3] * 256 + (y & 7) * 32
}

#[inline]
fn wrap_code(code: u32, count: u32) -> u32 {
    if count.is_power_of_two() {
        code & (count - 1)
    } else {
        code % count
    }
}

/// A decoded tile row; wrapping and row addressing happen once per run.
pub(crate) struct PatternRow<'a> {
    data: &'a [u8],
    base: usize,
    eight_bpp: bool,
}

impl PatternRow<'_> {
    #[inline]
    pub(crate) fn pen(&self, x: usize) -> u8 {
        if self.data.is_empty() {
            return 0;
        }
        if self.eight_bpp {
            self.data[self.base + (x >> 3) * 64 + (x & 7)]
        } else {
            let byte = self.data[self.base + (x >> 3) * 32 + ((x & 7) >> 1)];
            if x & 1 == 0 { byte >> 4 } else { byte & 15 }
        }
    }
}

/// Read-only view of the 8 MiB YGV608 graphics region.
#[derive(Debug, Clone, Copy)]
pub struct PatternRom<'a> {
    data: &'a [u8],
    counts_4bpp: [u32; 4],
    counts_8bpp: [u32; 2],
}

impl<'a> PatternRom<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        PatternRom {
            data,
            counts_4bpp: std::array::from_fn(|i| (data.len() >> (5 + 2 * i)) as u32),
            counts_8bpp: std::array::from_fn(|i| (data.len() >> (6 + 2 * i)) as u32),
        }
    }

    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    /// Number of 4bpp patterns of the given size (MAME `gfx->elements()`).
    pub fn count_4bpp(&self, size: PatternSize) -> u32 {
        self.counts_4bpp[size as usize]
    }

    /// Number of 8bpp patterns: 8x8 when `large` is false, else 16x16.
    pub fn count_8bpp(&self, large: bool) -> u32 {
        self.counts_8bpp[usize::from(large)]
    }

    pub(crate) fn row(&self, large: bool, eight_bpp: bool, code: u32, y: usize) -> PatternRow<'a> {
        let shift = 3 + usize::from(large);
        let bytes_shift = shift * 2 - usize::from(!eight_bpp);
        let count = if eight_bpp {
            self.count_8bpp(large)
        } else {
            self.count_4bpp(if large {
                PatternSize::S16
            } else {
                PatternSize::S8
            })
        };
        let base = if count == 0 {
            0
        } else {
            ((wrap_code(code, count) as usize) << bytes_shift)
                + if eight_bpp {
                    (y >> 3) * 128 + (y & 7) * 8
                } else {
                    (y >> 3) * 64 + (y & 7) * 4
                }
        };
        PatternRow {
            data: if count == 0 { &[] } else { self.data },
            base,
            eight_bpp,
        }
    }

    /// 4bpp pen (0..=15) at (x, y) of `code`, which is wrapped modulo the
    /// pattern count exactly as MAME's `drawgfx`/tilemap code does.
    #[inline]
    pub fn pen_4bpp(&self, size: PatternSize, code: u32, x: usize, y: usize) -> u8 {
        let count = self.count_4bpp(size);
        if count == 0 {
            return 0;
        }
        let side = size.pixels();
        let base_bits = wrap_code(code, count) as usize * side * side * 4;
        let bit = base_bits + offset_4bpp(x, y);
        let byte = self.data[bit >> 3];
        if bit & 4 == 0 { byte >> 4 } else { byte & 0x0f }
    }

    /// 8bpp pen at (x, y) of an 8x8 (`large == false`) or 16x16 pattern.
    #[inline]
    pub fn pen_8bpp(&self, large: bool, code: u32, x: usize, y: usize) -> u8 {
        let count = self.count_8bpp(large);
        if count == 0 {
            return 0;
        }
        let (side, offset) = if large {
            // STEP8(0,8),STEP8(512,8) / STEP8(0,64),STEP8(1024,64), in bits.
            (
                16,
                ((x >> 3) * 64 + (x & 7)) + ((y >> 3) * 128 + (y & 7) * 8),
            )
        } else {
            (8, x + y * 8)
        };
        self.data[wrap_code(code, count) as usize * side * side + offset]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offsets_cover_every_nibble_exactly_once() {
        for size in PatternSize::ALL {
            let side = size.pixels();
            let mut seen = vec![false; side * side];
            for y in 0..side {
                for x in 0..side {
                    let nibble = offset_4bpp(x, y) / 4;
                    assert!(!seen[nibble], "{size:?} ({x},{y}) collides");
                    seen[nibble] = true;
                }
            }
            assert!(seen.iter().all(|&s| s));
        }
    }

    #[test]
    fn larger_patterns_are_composed_of_8x8_blocks() {
        // A 16x16 pattern's top-right 8x8 quadrant is the 2nd 8x8 pattern.
        let mut data = vec![0u8; 4096];
        data[32] = 0xa0; // 8x8 pattern #1, pixel (0,0), high nibble
        let rom = PatternRom::new(&data);
        assert_eq!(rom.pen_4bpp(PatternSize::S8, 1, 0, 0), 0xa);
        assert_eq!(rom.pen_4bpp(PatternSize::S16, 0, 8, 0), 0xa);
        // ...and the bottom-left quadrant is the 3rd.
        data[64] = 0x0b;
        let rom = PatternRom::new(&data);
        assert_eq!(rom.pen_4bpp(PatternSize::S16, 0, 1, 8), 0xb);
    }

    #[test]
    fn codes_wrap_modulo_pattern_count() {
        let mut data = vec![0u8; 64];
        data[0] = 0x70;
        let rom = PatternRom::new(&data);
        assert_eq!(rom.count_4bpp(PatternSize::S8), 2);
        assert_eq!(rom.pen_4bpp(PatternSize::S8, 2, 0, 0), 7);
    }

    #[test]
    fn eight_bpp_16x16_quadrants() {
        let mut data = vec![0u8; 256];
        data[64] = 1; // second 8x8 block -> top-right quadrant
        data[128 + 9] = 2; // third block, (1,1) -> bottom-left quadrant (1,9)
        let rom = PatternRom::new(&data);
        assert_eq!(rom.pen_8bpp(true, 0, 8, 0), 1);
        assert_eq!(rom.pen_8bpp(true, 0, 1, 9), 2);
        assert_eq!(rom.pen_8bpp(false, 1, 0, 0), 1);
    }
}
