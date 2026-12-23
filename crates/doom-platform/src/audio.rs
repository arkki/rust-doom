//! The audio sink seam (ADR 0001, decision 7): the device boundary the
//! mixer writes interleaved stereo i16 into. The null sink discards
//! (headless runs); the file sink writes a canonical WAV so a session
//! can be dumped and played back for offline verification. A real
//! device sink (ALSA/Pulse) is the M8 device gate.

use std::fmt;
use std::fs::File;
use std::io::{Seek, Write};
use std::path::Path;

/// Audio failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioError {
    /// The file could not be created or written.
    Io,
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioError::Io => write!(f, "audio I/O failed"),
        }
    }
}

impl std::error::Error for AudioError {}

/// The size of the canonical 44-byte PCM WAV header this module writes.
pub const WAV_HEADER_BYTES: usize = 44;

/// The device boundary: interleaved stereo i16 at the sink's rate.
pub trait AudioSink {
    /// The sink's sample rate.
    fn rate(&self) -> u32;

    /// Plays one buffer of interleaved stereo i16.
    fn write(&mut self, samples: &[i16]) -> Result<(), AudioError>;
}

/// Discards everything (headless runs and CI).
pub struct NullAudioSink {
    rate: u32,
}

impl NullAudioSink {
    pub fn new(rate: u32) -> NullAudioSink {
        NullAudioSink { rate }
    }
}

impl AudioSink for NullAudioSink {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn write(&mut self, _samples: &[i16]) -> Result<(), AudioError> {
        Ok(())
    }
}

/// Appends little-endian PCM to a WAV file (for offline verification:
/// dump a session and play it back anywhere).
pub struct FileAudioSink {
    file: File,
    rate: u32,
    data_bytes: u32,
}

impl FileAudioSink {
    /// Creates the file with a canonical 44-byte PCM WAV header
    /// (stereo, 16-bit, `rate` Hz); the sizes are patched on drop.
    pub fn create(path: &Path, rate: u32) -> Result<FileAudioSink, AudioError> {
        let mut file = File::create(path).map_err(|_| AudioError::Io)?;
        let mut header = [0u8; WAV_HEADER_BYTES];
        header[0..4].copy_from_slice(b"RIFF");
        header[8..12].copy_from_slice(b"WAVE");
        header[12..16].copy_from_slice(b"fmt ");
        header[16..20].copy_from_slice(&16u32.to_le_bytes()); // fmt size
        header[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM
        header[22..24].copy_from_slice(&2u16.to_le_bytes()); // stereo
        header[24..28].copy_from_slice(&rate.to_le_bytes());
        header[28..32].copy_from_slice(&(rate * 4).to_le_bytes()); // byte rate
        header[32..34].copy_from_slice(&4u16.to_le_bytes()); // block align
        header[34..36].copy_from_slice(&16u16.to_le_bytes()); // bits
        header[36..40].copy_from_slice(b"data");
        file.write_all(&header).map_err(|_| AudioError::Io)?;
        Ok(FileAudioSink {
            file,
            rate,
            data_bytes: 0,
        })
    }

    /// Patches the RIFF and data sizes (called on drop).
    fn finalize(&mut self) {
        let _ = self.file.seek(std::io::SeekFrom::Start(4));
        let _ = self.file.write_all(&(36 + self.data_bytes).to_le_bytes());
        let _ = self.file.seek(std::io::SeekFrom::Start(40));
        let _ = self.file.write_all(&self.data_bytes.to_le_bytes());
    }
}

impl AudioSink for FileAudioSink {
    fn rate(&self) -> u32 {
        self.rate
    }

    fn write(&mut self, samples: &[i16]) -> Result<(), AudioError> {
        for sample in samples {
            self.file
                .write_all(&sample.to_le_bytes())
                .map_err(|_| AudioError::Io)?;
        }
        self.data_bytes += (samples.len() * 2) as u32;
        Ok(())
    }
}

impl Drop for FileAudioSink {
    fn drop(&mut self) {
        self.finalize();
    }
}
