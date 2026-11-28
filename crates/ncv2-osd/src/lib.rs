//! Pixel OSD in caller-owned ARGB8888 surfaces. No window, filesystem or audio APIs.
//!
//! Load [`RomFont`] and [`DipOptions`] from the already loaded ROM set. Call
//! [`OsdMenu::update`] with held controls and elapsed time, apply the returned
//! actions in the host, then render. All timers use caller-supplied durations.
#![forbid(unsafe_code)]

mod dips;
mod fallback;
mod menu;
mod overlays;
mod paint;

pub use dips::{DipError, DipOption, DipOptions, EepromChange};
pub use menu::{MenuInputs, MenuPage, OsdAction, OsdMenu, Setting, Settings};
pub use overlays::{HudSnapshot, SidePanels, ToastQueue};
pub use paint::{Rect, RomFont, Surface};

#[cfg(test)]
mod tests;
