//! Graphics for the ND-1 port: YGV608 pattern decoding, display state, and
//! a software renderer verified pixel-for-pixel against MAME captures.

pub mod capture;
pub mod pattern;
pub mod ports;
pub mod render;
pub mod ygv608;

pub use pattern::{PatternRom, PatternSize};
pub use ports::VdpPorts;
pub use render::{
    Frame, PixelFormat, RenderScratch, RenderWarning, render_indexed, render_indexed_into,
    render_native_into, render_screen, to_rgb,
};
pub use ygv608::{PlaneMode, Priority, Ygv608State};

/// Native (unrotated) ND-1 display size used by the Namco Classics titles.
pub const NATIVE_WIDTH: usize = 288;
pub const NATIVE_HEIGHT: usize = 224;
