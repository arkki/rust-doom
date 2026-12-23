//! Desktop executable library: the windowed game loop core lives here
//! so the window tests pin the binary's behaviour.

#![forbid(unsafe_code)]

pub mod gameloop;

pub use gameloop::{GameEvent, GameLoop, LoopCommand, LoopError};
