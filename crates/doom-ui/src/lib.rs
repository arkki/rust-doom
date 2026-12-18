//! Status bar, HUD, menus, automap, intermission and finale.
//!
//! Draws the 2D layer into the framebuffer owned by `doom-render`. It reads
//! game state and never mutates it (ADR 0001, decision 2).

#![forbid(unsafe_code)]

// Architecture dependency graph, see Cargo.toml (ADR 0001, decision 2).
pub mod hu;
pub mod menu;
pub mod wi;

use doom_core as _;
use doom_render as _;
