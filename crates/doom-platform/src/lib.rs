//! Platform trait, engine-neutral event types and configuration.
//!
//! The only layer allowed to depend on a windowing or audio backend. Backends
//! live in separate crates (the first is `doom-platform-sdl`, added at
//! milestone M7) (ADR 0001, decisions 2, 7 and 8).

#![forbid(unsafe_code)]

// Architecture dependency graph, see Cargo.toml (ADR 0001, decision 2).
pub mod audio;
pub mod config;
pub mod sfx;
pub mod x11;

use doom_core as _;
use doom_render as _;
use doom_ui as _;
