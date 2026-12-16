//! Desktop executable and command line (ADR 0001, decision 10).
//!
//! Until milestone M7, this runs headless and writes rendered frames to
//! files; there is no window.

#![forbid(unsafe_code)]

// Architecture dependency graph, see Cargo.toml (ADR 0001, decision 2).
use doom_core as _;
use doom_platform as _;
use doom_render as _;
use doom_ui as _;

fn main() {
    println!("doom: not implemented yet (milestone M6)");
}
