//! Software world renderer and the 320x200 indexed framebuffer.
//!
//! Reads game state and writes pixels. It never mutates game state and
//! never uses floating point (ADR 0001, decisions 2 and 7).

#![forbid(unsafe_code)]

pub mod automap;
pub mod frame;
pub mod render;
pub mod status_bar;

pub use automap::{Automap, AutomapColours, MapLine};
pub use frame::{Frame, Palette};
pub use render::{DrawSeg, Textures, View, collect_drawsegs_debug, render};
pub use status_bar::{ST_HEIGHT, StatusBarSkin, StatusBarState, StatusBarView};

/// Palette parse failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteError {
    TooShort,
}
