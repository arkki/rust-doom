//! No-window shell library: the binary's `run` entry point lives here so
//! the shell tests pin the binary's behaviour (ADR 0001, decision 2).

#![forbid(unsafe_code)]

mod run;

pub use run::{Args, Summary, run};
