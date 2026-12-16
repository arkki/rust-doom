//! Software world renderer and the 320x200 indexed framebuffer.
//!
//! Reads game state and writes pixels. It never mutates game state and never
//! uses floating point (ADR 0001, decisions 2 and 7).

#![forbid(unsafe_code)]

// Architecture dependency graph, see Cargo.toml (ADR 0001, decision 2).
use doom_core as _;
