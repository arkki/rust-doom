//! The SFX device side: the PC-sound lump parser and the integer
//! mixer, ported from `i_sdlsound.c` (the reading reference named by
//! the improvement proposal). The lump's format tag is 3, the rate is
//! the LE u16 at offset 2, the declared length the LE u32 at 4, and
//! the unsigned 8-bit samples begin at offset 24. The vanilla
//! expansion maps each byte `d` to `i16(d | d << 8 − 32768)` and
//! nearest-neighbour resamples by `expand_ratio = (length << 8) /
//! expanded_length`. A missing `ds*` lump is silent, not fatal (the
//! shell skips it).

use std::fmt;

/// Chocolate DOOM's default mixer frequency.
pub const MIXER_FREQ: u32 = 44_100;

/// SFX lump failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SfxError {
    /// The format tag is not 3.
    BadFormat,
    /// The declared length contradicts the lump's actual size.
    BadLength,
    /// The lump is too short to hold the header.
    Truncated,
}

impl fmt::Display for SfxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SfxError::BadFormat => write!(f, "not a PC-sound lump"),
            SfxError::BadLength => write!(f, "sfx lump length is out of range"),
            SfxError::Truncated => write!(f, "sfx lump is too short"),
        }
    }
}

impl std::error::Error for SfxError {}

/// A parsed sound: the lump rate and the samples as signed 16-bit at
/// that rate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SfxLump {
    pub rate: u16,
    pub samples: Vec<i16>,
}

impl SfxLump {
    /// Parses a PC-sound lump, converting with the vanilla formula.
    pub fn from_lump(data: &[u8]) -> Result<SfxLump, SfxError> {
        if data.len() < 8 || data[0] != 0x03 || data[1] != 0x00 {
            return Err(SfxError::BadFormat);
        }
        let rate = u16::from_le_bytes([data[2], data[3]]);
        let declared = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
        if declared as usize > data.len() - 8 || declared <= 48 {
            return Err(SfxError::BadLength);
        }
        let count = declared as usize - 32;
        if data.len() < 24 + count {
            return Err(SfxError::Truncated);
        }
        let samples = data[24..24 + count]
            .iter()
            .map(|d| {
                let value = (*d as i32) | ((*d as i32) << 8);
                (value - 32_768) as i16
            })
            .collect();
        Ok(SfxLump { rate, samples })
    }

    /// Expands to the mixer rate with the vanilla nearest-neighbour
    /// ratio math (`expand_ratio = (length << 8) / expanded_length`,
    /// `src = (i * expand_ratio) >> 8`).
    pub fn expand(&self, mixer_freq: u32) -> Vec<i16> {
        let length = self.samples.len();
        let expanded_length = (length as u64 * mixer_freq as u64 / self.rate as u64) as usize;
        if expanded_length == length {
            return self.samples.clone();
        }
        if expanded_length == 0 {
            return Vec::new();
        }
        let expand_ratio = (length << 8) / expanded_length;
        let mut expanded = Vec::with_capacity(expanded_length);
        for i in 0..expanded_length {
            let src = (i * expand_ratio) >> 8;
            expanded.push(self.samples[src.min(length - 1)]);
        }
        expanded
    }
}

/// One playing sound: its samples (already at the mixer rate), the
/// frame it starts at within the mix window, and the per-channel
/// gains (0..=256, i.e. 8.8 fixed point; 256 = full).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SfxSource {
    pub samples: Vec<i16>,
    /// The mix frame where this source's first sample lands.
    pub position: usize,
    pub left_gain: u16,
    pub right_gain: u16,
}

/// Mixes the sources into an interleaved stereo buffer, summing with
/// gains and clamping at the i16 bounds. Sources past the window are
/// ignored; the destination is written in place (accumulating into
/// whatever is already there — silence is a zeroed buffer).
pub fn mix(sources: &[SfxSource], dest: &mut [i16]) {
    for source in sources {
        let out_frames = dest.len() / 2;
        for (i, sample) in source.samples.iter().enumerate() {
            let frame = source.position + i;
            if frame >= out_frames {
                break;
            }
            let (left, right) = {
                let (left, right) = dest.split_at_mut(frame * 2 + 1);
                (&mut left[frame * 2], &mut right[0])
            };
            add_clamped(left, (*sample as i32 * source.left_gain as i32) >> 8);
            add_clamped(right, (*sample as i32 * source.right_gain as i32) >> 8);
        }
    }
}

fn add_clamped(slot: &mut i16, sample: i32) {
    let sum = *slot as i32 + sample;
    *slot = sum.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
}
