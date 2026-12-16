//! WAD writing: the fixture generator's base (ADR 0001, decision 14).
//!
//! Small, deliberate, no id-Software content. Names are uppercased and
//! null-padded to eight bytes like the original engine's lump names; longer
//! names are truncated, matching vanilla behaviour.

use crate::WadError;

/// Builder that assembles a WAD image: header, lump payloads, then the lump
/// directory at the end.
pub struct WadWriter {
    magic: [u8; 4],
    data: Vec<u8>,
    entries: Vec<(u32, u32, String)>, // offset, size, name
}

impl WadWriter {
    /// Starts an IWAD (internal/base game) image.
    pub fn iwad() -> WadWriter {
        WadWriter::with_magic(b"IWAD")
    }

    /// Starts a PWAD (patch/override) image.
    pub fn pwad() -> WadWriter {
        WadWriter::with_magic(b"PWAD")
    }

    fn with_magic(magic: &[u8; 4]) -> WadWriter {
        WadWriter {
            magic: *magic,
            data: Vec::new(),
            entries: Vec::new(),
        }
    }

    /// Appends a lump with this name and payload. The name is uppercased and
    /// truncated or null-padded to eight bytes.
    pub fn add_lump(mut self, name: &str, data: &[u8]) -> WadWriter {
        let offset = 12 + self.data.len();
        self.data.extend_from_slice(data);
        let mut stored = [0u8; 8];
        for (slot, byte) in stored.iter_mut().zip(name.bytes().take(8)) {
            *slot = byte.to_ascii_uppercase();
        }
        self.entries.push((
            offset as u32,
            data.len() as u32,
            String::from_utf8_lossy(&stored).into_owned(),
        ));
        self
    }

    /// Finishes the image: patches the header and appends the directory.
    pub fn finish(self) -> Vec<u8> {
        let count = self.entries.len();
        let tableofs = 12 + self.data.len();
        let mut out = Vec::with_capacity(tableofs + count * 16);
        out.extend_from_slice(&self.magic);
        out.extend_from_slice(&(count as u32).to_le_bytes());
        out.extend_from_slice(&(tableofs as u32).to_le_bytes());
        out.extend_from_slice(&self.data);
        for (offset, size, name) in self.entries {
            out.extend_from_slice(&offset.to_le_bytes());
            out.extend_from_slice(&size.to_le_bytes());
            let mut raw = [0u8; 8];
            for (slot, byte) in raw.iter_mut().zip(name.bytes()) {
                *slot = byte;
            }
            out.extend_from_slice(&raw);
        }
        out
    }
}

/// Convenience: validates a name for callers that want to reject long names
/// instead of truncating them. Unused by the writer itself.
pub fn valid_lump_name(name: &str) -> Result<(), WadError> {
    if name.len() <= 8 && name.bytes().all(|b| b.is_ascii_graphic()) {
        Ok(())
    } else {
        Err(WadError::InvalidLumpName {
            name: name.to_string(),
        })
    }
}
