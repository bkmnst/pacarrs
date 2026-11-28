//! A pattern-plane tile map in the layout the original program uses.
//!
//! The ND-1 titles treat YGV608 plane A as game state: the original Pac-Man
//! code reads tiles back from the VDP to decide which dots remain (routine
//! `0x34ae8`).  The native port therefore keeps an explicit tile map that is
//! both game state and the source of the display.  Coordinates are the VDP's
//! native (unrotated) ones: `row` is the pattern-name Y pointer (R#0) and
//! `col` the X pointer (R#1).

use ncv2_graphics::{PlaneMode, Ygv608State};

/// One 16-bit pattern name: low byte = pattern code, high byte = attribute
/// (`cccc vhnn`: colour, flips when R#7 FLIP is set, pattern bits 8-9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tile {
    pub code: u8,
    pub attr: u8,
}

impl Tile {
    pub const fn new(code: u8, attr: u8) -> Tile {
        Tile { code, attr }
    }
}

/// Plane A of a one-plane, 16-bit-name, 64x32 page (the mode original
/// Pac-Man runs in: MD=2, PGS=0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileMap {
    tiles: Box<[Tile; TileMap::COLS * TileMap::ROWS]>,
}

impl Default for TileMap {
    fn default() -> Self {
        TileMap {
            tiles: Box::new([Tile::default(); TileMap::COLS * TileMap::ROWS]),
        }
    }
}

impl TileMap {
    pub const COLS: usize = 64;
    pub const ROWS: usize = 32;

    /// A map with every entry set to `tile`.
    pub fn filled(tile: Tile) -> TileMap {
        TileMap {
            tiles: Box::new([tile; TileMap::COLS * TileMap::ROWS]),
        }
    }

    /// Write at the VDP pointer position.  Like the hardware pointer
    /// registers, coordinates wrap to the page size.
    pub fn set(&mut self, row: usize, col: usize, tile: Tile) {
        self.tiles[(row % Self::ROWS) * Self::COLS + col % Self::COLS] = tile;
    }

    pub fn get(&self, row: usize, col: usize) -> Tile {
        self.tiles[(row % Self::ROWS) * Self::COLS + col % Self::COLS]
    }

    /// Store into plane A of a VDP state configured for MD=2, 64x32 pages.
    ///
    /// # Panics
    /// If `video` is not in that mode.
    pub fn store(&self, video: &mut Ygv608State) {
        assert_eq!(
            video.mode,
            PlaneMode::OnePlane16Colour,
            "tile map requires MD=2"
        );
        assert_eq!(
            video.page_dims(),
            (Self::COLS, Self::ROWS),
            "tile map requires 64x32 pages"
        );
        for (index, tile) in self.tiles.iter().enumerate() {
            video.pattern_names[index * 2] = tile.code;
            video.pattern_names[index * 2 + 1] = tile.attr;
        }
    }

    /// Read plane A from a VDP state in MD=2, 64x32 layout.
    pub fn load(video: &Ygv608State) -> Option<TileMap> {
        if video.mode != PlaneMode::OnePlane16Colour
            || video.page_dims() != (Self::COLS, Self::ROWS)
        {
            return None;
        }
        let mut map = TileMap::default();
        for (index, tile) in map.tiles.iter_mut().enumerate() {
            *tile = Tile::new(
                video.pattern_names[index * 2],
                video.pattern_names[index * 2 + 1],
            );
        }
        Some(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_and_load_round_trip() {
        let mut map = TileMap::filled(Tile::new(0x40, 0));
        map.set(3, 2, Tile::new(0x10, 0x10));
        map.set(31, 63, Tile::new(0xfc, 0x14));
        let mut video = Ygv608State {
            mode: PlaneMode::OnePlane16Colour,
            ..Default::default()
        };
        map.store(&mut video);
        // MAME's index: ((row << 6) + col) << 1.
        assert_eq!(video.pattern_names[((3 << 6) + 2) << 1], 0x10);
        assert_eq!(TileMap::load(&video), Some(map));
    }

    #[test]
    fn pointer_wraps() {
        let mut map = TileMap::default();
        map.set(32 + 1, 64 + 2, Tile::new(1, 2));
        assert_eq!(map.get(1, 2), Tile::new(1, 2));
    }
}
