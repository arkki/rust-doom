//! Demo record/playback: the tick command sequence stored verbatim.
//!
//! Prototype of the own demo format (ADR 0003 will finalise it): magic,
//! version, then one 5-byte `TickCommand` per tick. Playback drives the
//! simulation through the public `Game::tick` path, so replay
//! determinism is the same property the golden ticks pin.

use crate::input::TickCommand;
use std::fmt;

const MAGIC: [u8; 4] = *b"DDEM";
const VERSION: u8 = 1;
/// forward i8 + side i8 + angle i16 + chat u8 + buttons u8.
const COMMAND_SIZE: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemoError {
    BadMagic,
    UnsupportedVersion(u8),
    Truncated,
}

impl fmt::Display for DemoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DemoError::BadMagic => write!(f, "not a demo file"),
            DemoError::UnsupportedVersion(version) => {
                write!(f, "demo format version {version} is not supported")
            }
            DemoError::Truncated => write!(f, "demo data ends mid-command"),
        }
    }
}

impl std::error::Error for DemoError {}

/// A recorded command sequence.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Demo {
    commands: Vec<TickCommand>,
}

impl Demo {
    /// Wraps an already-collected command sequence.
    pub fn new(commands: Vec<TickCommand>) -> Demo {
        Demo { commands }
    }

    /// The recorded commands, in tick order.
    pub fn commands(&self) -> &[TickCommand] {
        &self.commands
    }

    /// Appends the canonical serialisation.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.push(VERSION);
        for command in &self.commands {
            out.push(command.forward_move as u8);
            out.push(command.side_move as u8);
            out.extend_from_slice(&command.angle_turn.to_le_bytes());
            out.push(command.chat_char);
            out.push(command.buttons);
        }
        out
    }

    /// Parses a demo file.
    pub fn from_bytes(data: &[u8]) -> Result<Demo, DemoError> {
        if data.len() < 5 {
            return Err(DemoError::BadMagic);
        }
        if data[0..4] != MAGIC {
            return Err(DemoError::BadMagic);
        }
        if data[4] != VERSION {
            return Err(DemoError::UnsupportedVersion(data[4]));
        }
        let body = &data[5..];
        if !body.len().is_multiple_of(COMMAND_SIZE) {
            return Err(DemoError::Truncated);
        }
        let mut commands = Vec::with_capacity(body.len() / COMMAND_SIZE);
        for record in body.as_chunks::<COMMAND_SIZE>().0 {
            commands.push(TickCommand {
                forward_move: record[0] as i8,
                side_move: record[1] as i8,
                angle_turn: i16::from_le_bytes([record[2], record[3]]),
                chat_char: record[4],
                buttons: record[5],
            });
        }
        Ok(Demo { commands })
    }
}
