//! The `Game` shell: level, tick counter, RNG state, serialisation.
//!
//! Time enters only through the tick count (ADR 0001, decisions 2 and 3):
//! the platform decides when a tick is due and hands over one
//! `TickCommand` per player. Everything mutable lives here; static level
//! data is rebuilt from the WAD on load and on restore, so the dynamic
//! serialisation stays small. The format below is the prototype for the
//! real save format (ADR 0003); it stores authored state only.

use crate::input::TickCommand;
use crate::level::{Level, LevelError, build_level};
use crate::rng::Rng;
use doom_wad::WadSet;

/// Serialisation failures of the dynamic-state prototype.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveError {
    /// The magic signature does not match this engine's format.
    BadMagic,
    /// The format version is not one this build reads.
    UnsupportedVersion(u8),
    /// The data ends before the payload is complete.
    Truncated,
}

/// Magic and version of the dynamic-state prototype.
const MAGIC: [u8; 4] = *b"DMD1";
const VERSION: u8 = 1;

/// Everything mutable in a running game. Grows with M3: players, mobjs,
/// thinkers, movers, sound commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameState {
    tick: u32,
    rng: Rng,
}

/// A loaded game: validated level plus mutable state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    level: Level,
    state: GameState,
}

impl Game {
    /// Builds the level from the WAD set and starts fresh state.
    pub fn load_level(set: &WadSet, map: &str) -> Result<Game, LevelError> {
        Ok(Game {
            level: build_level(set, map)?,
            state: GameState {
                tick: 0,
                rng: Rng::new(),
            },
        })
    }

    /// The tick counter since level start.
    pub fn tick_count(&self) -> u32 {
        self.state.tick
    }
    /// Advances the world one tick, consuming one command per player.
    ///
    /// In M2 there are no thinkers yet, so the tick advances the counter
    /// and leaves the commands unused (documented; M3 wires them into
    /// `G_Ticker`'s player think path). The RNG is gameplay state: any
    /// gameplay randomness consumed inside a tick is part of the
    /// serialised state, keeping runs reproducible.
    pub fn tick(&mut self, commands: &[TickCommand]) {
        let _ = commands; // wired into the simulation in M3
        self.state.tick = self.state.tick.wrapping_add(1);
    }

    /// Read-only access to the built level for renderers and UI.
    pub fn level(&self) -> &Level {
        &self.level
    }

    /// Appends the canonical serialisation of the dynamic state.
    pub fn save_dynamic(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&MAGIC);
        out.push(VERSION);
        out.extend_from_slice(&self.state.tick.to_le_bytes());
        let (prnd, rnd) = self.state.rng.state_bytes();
        out.push(prnd);
        out.push(rnd);
    }

    /// Restores dynamic state previously written by `save_dynamic`.
    pub fn restore_dynamic(&mut self, data: &[u8]) -> Result<(), SaveError> {
        if data.len() < 4 {
            return Err(SaveError::Truncated);
        }
        if data[0..4] != MAGIC {
            return Err(SaveError::BadMagic);
        }
        if data.len() < 5 {
            return Err(SaveError::Truncated);
        }
        if data[4] != VERSION {
            return Err(SaveError::UnsupportedVersion(data[4]));
        }
        if data.len() < 11 {
            return Err(SaveError::Truncated);
        }
        self.state.tick = u32::from_le_bytes(data[5..9].try_into().expect("4 bytes"));
        self.state.rng = Rng::from_byte_state(data[9], data[10]);
        Ok(())
    }
}

impl GameState {
    // RNG state is serialised directly through Rng::state_bytes /
    // from_byte_state; the indices are plain bytes (ADR decision 3).
}
