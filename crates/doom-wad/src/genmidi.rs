//! The `GENMIDI` lump parser: the OPL2 instrument bank vanilla's
//! `i_oplmusic.c` reads. Format v2 (`#OPL_II#`): a 10-byte header,
//! then 175 instruments (128 melodic + 47 percussion), each 36 bytes
//! of `genmidi_instr_t`. The OPL register synthesis itself arrives
//! with the OPL core slice; this parser only exposes the bank.

use std::fmt;

pub const GENMIDI_HEADER: &[u8; 8] = b"#OPL_II#";
pub const NUM_MELODIC: usize = 128;
pub const NUM_PERCUSSION: usize = 47;
pub const NUM_INSTRUMENTS: usize = NUM_MELODIC + NUM_PERCUSSION;

/// Instrument flags (the vanilla `GENMIDI_FLAG_*` bits).
pub const FLAG_FIXED: u16 = 0x0001;
pub const FLAG_2VOICE: u16 = 0x0004;

/// Parse failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GenmidiError {
    /// The magic is not `#OPL_II#`.
    BadMagic,
    /// The lump ends before all instruments are read.
    Truncated,
}

impl fmt::Display for GenmidiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GenmidiError::BadMagic => write!(f, "not a GENMIDI lump"),
            GenmidiError::Truncated => write!(f, "GENMIDI lump ends mid-bank"),
        }
    }
}

impl std::error::Error for GenmidiError {}

/// One OPL voice: `genmidi_voice_t`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Voice {
    /// The modulator's six register values (tremolo, attack, sustain,
    /// waveform, scale, level).
    pub modulator: [u8; 6],
    /// The feedback/connect byte.
    pub feedback: u8,
    /// The carrier's six register values.
    pub carrier: [u8; 6],
    pub unused: u8,
    /// The base note offset (i16, vanilla sign).
    pub base_note_offset: i16,
}

/// One instrument: `genmidi_instr_t`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenmidiInstrument {
    pub flags: u16,
    pub fine_tuning: u8,
    pub fixed_note: u8,
    pub voices: [Voice; 2],
}

/// The whole bank.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Genmidi {
    instruments: Vec<GenmidiInstrument>,
}

impl Genmidi {
    /// Parses a GENMIDI v2 lump.
    pub fn from_lump(data: &[u8]) -> Result<Genmidi, GenmidiError> {
        if data.len() < 10 || data[0..8] != *GENMIDI_HEADER {
            return Err(GenmidiError::BadMagic);
        }
        if data.len() < 10 + NUM_INSTRUMENTS * 36 {
            return Err(GenmidiError::Truncated);
        }
        let mut instruments = Vec::with_capacity(NUM_INSTRUMENTS);
        let mut offset = 10;
        for _ in 0..NUM_INSTRUMENTS {
            let record = &data[offset..offset + 36];
            let flags = u16::from_le_bytes([record[0], record[1]]);
            let fine_tuning = record[2];
            let fixed_note = record[3];
            let mut voices = [Voice {
                modulator: [0; 6],
                feedback: 0,
                carrier: [0; 6],
                unused: 0,
                base_note_offset: 0,
            }; 2];
            for (voice_index, voice) in voices.iter_mut().enumerate() {
                let base = 4 + voice_index * 16;
                voice.modulator.copy_from_slice(&record[base..base + 6]);
                voice.feedback = record[base + 6];
                voice.carrier.copy_from_slice(&record[base + 7..base + 13]);
                voice.unused = record[base + 13];
                voice.base_note_offset = i16::from_le_bytes([record[base + 14], record[base + 15]]);
            }
            instruments.push(GenmidiInstrument {
                flags,
                fine_tuning,
                fixed_note,
                voices,
            });
            offset += 36;
        }
        Ok(Genmidi { instruments })
    }

    pub fn instruments(&self) -> &[GenmidiInstrument] {
        &self.instruments
    }

    /// Melodic patches are 0..128, percussion 128..175.
    pub fn instrument(&self, index: usize) -> &GenmidiInstrument {
        &self.instruments[index.min(NUM_INSTRUMENTS - 1)]
    }
}
