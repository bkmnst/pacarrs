//! Platform-independent game logic for the Namco Classic Collection Vol. 2
//! native port.
//!
//! Game systems are reimplemented from the original 68000 program.  Each
//! module documents the original routines it replaces; nothing here runs
//! original machine code.

pub mod program;
pub mod ram;
pub mod sound;
pub mod system;
pub mod tilemap;

pub use ram::Ram;
pub use tilemap::{Tile, TileMap};
