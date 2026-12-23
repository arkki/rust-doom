//! The MUS lump sequencer: a port of the reading half of
//! `mus2mid.c` — the header, the descriptor decoding and the 7-bit
//! delays — emitting sequencer events instead of MIDI bytes
//! (MUS-direct synthesis; the `mus2mid` conversion is only needed if
//! the synth ends up MIDI-file based).
//!
//! Channel 15 is the percussion channel (vanilla maps it to MIDI 9).

use std::fmt;

/// MUS parse failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusError {
    /// The magic is not `MUS\x1a`.
    BadMagic,
    /// The data ends mid-event.
    Truncated,
    /// A controller number outside its legal range.
    BadController,
    /// An unknown event type (bits 4-6 = 0x50).
    BadEvent,
}

impl fmt::Display for MusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MusError::BadMagic => write!(f, "not a MUS file"),
            MusError::Truncated => write!(f, "MUS data ends mid-event"),
            MusError::BadController => write!(f, "controller number out of range"),
            MusError::BadEvent => write!(f, "unknown MUS event type"),
        }
    }
}

impl std::error::Error for MusError {}

/// One decoded MUS event (the vanilla `musevent` switch).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusEvent {
    NoteOff {
        channel: u8,
        key: u8,
    },
    NoteOn {
        channel: u8,
        key: u8,
        /// The channel's velocity state (the last fresh volume, or the
        /// default 127).
        volume: u8,
    },
    PitchBend {
        channel: u8,
        /// `key * 64` (the vanilla `wheel` computation).
        wheel: u16,
    },
    SystemController {
        channel: u8,
        /// The MUS system-controller number, 10..=14.
        controller: u8,
    },
    ChangeController {
        channel: u8,
        /// The MUS controller number, 1..=9 (0 is `PatchChange`).
        controller: u8,
        value: u8,
    },
    PatchChange {
        channel: u8,
        patch: u8,
    },
    ScoreEnd,
}

/// An event with the delay (in MUS ticks) that preceded it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimedMusEvent {
    pub delay: u32,
    pub event: MusEvent,
}

/// The parsed score.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusScore {
    pub score_length: u16,
    pub primary_channels: u16,
    pub secondary_channels: u16,
    pub instrument_count: u16,
    pub events: Vec<TimedMusEvent>,
}

/// The MUS header: `musheader` (14 bytes: id + five shorts, LE).
fn read_header(data: &[u8]) -> Option<(u16, u16, u16, u16, u16)> {
    let shorts: Vec<u16> = data
        .as_chunks::<2>()
        .0
        .iter()
        .map(|w| u16::from_le_bytes(*w))
        .collect();
    if shorts.len() < 5 {
        return None;
    }
    Some((
        shorts[0], // scorelength
        shorts[1], // scorestart
        shorts[2], // primary channels
        shorts[3], // secondary channels
        shorts[4], // instrument count
    ))
}

/// Parses a MUS lump into a sequencer score.
pub fn parse_mus(data: &[u8]) -> Result<MusScore, MusError> {
    if data.len() < 4 || data[0..4] != *b"MUS\x1a" {
        return Err(MusError::BadMagic);
    }
    let (score_length, score_start, primary_channels, secondary_channels, instrument_count) =
        read_header(&data[4..]).ok_or(MusError::Truncated)?;
    if data.len() < score_start as usize {
        return Err(MusError::Truncated);
    }
    let mut body = &data[score_start as usize..];
    // The vanilla `channelvelocities` state: one per channel, 127.
    let mut velocities = [127u8; 16];
    let mut events = Vec::new();
    let mut delay = 0u32;
    let ended = loop {
        let (event, last_in_slice, next) = decode_event(body, &mut velocities)?;
        body = next;
        if event == MusEvent::ScoreEnd {
            // The score end emits nothing (vanilla `hitscoreend`).
            break true;
        }
        events.push(TimedMusEvent { delay, event });
        delay = 0;
        if last_in_slice {
            // The delay bytes follow (high bit set = more bytes).
            let mut value = 0u32;
            loop {
                if body.is_empty() {
                    return Err(MusError::Truncated);
                }
                value = value * 128 + (body[0] & 0x7F) as u32;
                let last = body[0] & 0x80 == 0;
                body = &body[1..];
                if last {
                    break;
                }
            }
            delay = value;
        }
    };
    if !ended {
        return Err(MusError::Truncated);
    }
    Ok(MusScore {
        score_length,
        primary_channels,
        secondary_channels,
        instrument_count,
        events,
    })
}

/// Decodes one event from `body`, returning it, whether the
/// descriptor had the last-event-in-slice bit, and the remaining
/// bytes (the delay bytes are the caller's).
fn decode_event<'a>(
    body: &'a [u8],
    velocities: &mut [u8; 16],
) -> Result<(MusEvent, bool, &'a [u8]), MusError> {
    if body.is_empty() {
        return Err(MusError::Truncated);
    }
    let descriptor = body[0];
    let channel = descriptor & 0x0F;
    let kind = descriptor & 0x70;
    let last_in_slice = descriptor & 0x80 != 0;
    let rest = &body[1..];
    let take = |count: usize| -> Result<&'a [u8], MusError> {
        if rest.len() < count {
            return Err(MusError::Truncated);
        }
        Ok(&rest[count..])
    };
    match kind {
        0x00 => {
            // Release key.
            let key = *rest.first().ok_or(MusError::Truncated)?;
            Ok((MusEvent::NoteOff { channel, key }, last_in_slice, take(1)?))
        }
        0x10 => {
            // Press key, with a fresh volume when bit 0x80 is set.
            let key = *rest.first().ok_or(MusError::Truncated)?;
            let mut volume = velocities[channel as usize];
            if key & 0x80 != 0 {
                volume = *rest.get(1).ok_or(MusError::Truncated)?;
                volume &= 0x7F;
                velocities[channel as usize] = volume;
                Ok((
                    MusEvent::NoteOn {
                        channel,
                        key: key & 0x7F,
                        volume,
                    },
                    last_in_slice,
                    take(2)?,
                ))
            } else {
                Ok((
                    MusEvent::NoteOn {
                        channel,
                        key: key & 0x7F,
                        volume,
                    },
                    last_in_slice,
                    take(1)?,
                ))
            }
        }
        0x20 => {
            // Pitch wheel: key * 64.
            let key = *rest.first().ok_or(MusError::Truncated)?;
            Ok((
                MusEvent::PitchBend {
                    channel,
                    wheel: key as u16 * 64,
                },
                last_in_slice,
                take(1)?,
            ))
        }
        0x30 => {
            // System controller: numbers 10..=14 only.
            let controller = *rest.first().ok_or(MusError::Truncated)?;
            if !(10..=14).contains(&controller) {
                return Err(MusError::BadController);
            }
            Ok((
                MusEvent::SystemController {
                    channel,
                    controller,
                },
                last_in_slice,
                take(1)?,
            ))
        }
        0x40 => {
            // Change controller: 0 = patch change, 1..=9 valued.
            let controller = *rest.first().ok_or(MusError::Truncated)?;
            let value = *rest.get(1).ok_or(MusError::Truncated)?;
            if controller == 0 {
                Ok((
                    MusEvent::PatchChange {
                        channel,
                        patch: value,
                    },
                    last_in_slice,
                    take(2)?,
                ))
            } else if (1..=9).contains(&controller) {
                Ok((
                    MusEvent::ChangeController {
                        channel,
                        controller,
                        value,
                    },
                    last_in_slice,
                    take(2)?,
                ))
            } else {
                Err(MusError::BadController)
            }
        }
        0x60 => Ok((MusEvent::ScoreEnd, last_in_slice, rest)),
        _ => Err(MusError::BadEvent),
    }
}
