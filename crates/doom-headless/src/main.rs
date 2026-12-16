//! No-window binary for tests and servers (ADR 0001, decision 2).

#![forbid(unsafe_code)]

// Architecture dependency graph, see Cargo.toml (ADR 0001, decision 2).
use doom_core as _;
use doom_platform as _;
use doom_render as _;
use doom_ui as _;

fn main() {
    println!("doom-headless: not implemented yet (milestone M6)");
}
