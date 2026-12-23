//! DOOM simulation: world, players, thinkers, game loop.
//!
//! The simulation depends only on `doom-wad` and the standard library. It has
//! no window, no clock and no platform code; time enters only through the
//! tick count (ADR 0001, decisions 2 and 3).

#![forbid(unsafe_code)]

// The architecture dependency graph is declared in Cargo.toml (ADR 0001,
// decision 2). This keeps it visible while the crate bodies are still empty.

pub mod arena;
pub mod demo;
pub mod mus;
pub mod opl;
pub mod opl_tables;

pub use doom_wad;
pub use opl_tables::{FREQUENCY_CURVE, VOLUME_MAPPING_TABLE};
pub mod fixed;
pub mod game;
pub mod input;
pub mod keys;
pub mod level;
pub mod mobj;
pub mod rng;
pub mod tables;
