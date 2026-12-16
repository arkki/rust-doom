//! WAD container, lump directory and classic DOOM data parsers.
//!
//! Reads classic IWAD/PWAD files: header and lump directory, reverse-order
//! lookup across multiple files, and field-by-field parsers for map lumps,
//! textures, patches, palettes and colormaps. All reads are bounds-checked;
//! malformed input is an error, never a panic (ADR 0001, decisions 6 and 11).

#![forbid(unsafe_code)]

use std::fmt;

/// Failure modes of WAD and lump reading. Errors carry enough context to name
/// the offending lump or byte offset (ADR 0001, decision 6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WadError {
    /// A read ran past the end of the available bytes. `offset` is the
    /// position where the read started; `needed` is how many more bytes it
    /// wanted. The reader position is unchanged after this error.
    UnexpectedEof { offset: usize, needed: usize },
}

impl fmt::Display for WadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WadError::UnexpectedEof { offset, needed } => {
                write!(
                    f,
                    "unexpected end of data at byte {offset} (needed {needed} more)"
                )
            }
        }
    }
}

impl std::error::Error for WadError {}

/// Bounds-checked little-endian reader over a byte slice.
///
/// Every read validates the range first; a failed read returns an error and
/// leaves the position unchanged, so behaviour after any error stays
/// deterministic.
pub struct LeReader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> LeReader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        LeReader { buf, pos: 0 }
    }

    /// Number of bytes consumed so far.
    pub fn position(&self) -> usize {
        self.pos
    }

    /// Number of bytes left before the end of the slice.
    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }

    fn need(&self, n: usize) -> Result<(), WadError> {
        if self.remaining() >= n {
            Ok(())
        } else {
            Err(WadError::UnexpectedEof {
                offset: self.pos,
                needed: n,
            })
        }
    }

    pub fn read_u8(&mut self) -> Result<u8, WadError> {
        self.need(1)?;
        let v = self.buf[self.pos];
        self.pos += 1;
        Ok(v)
    }

    pub fn read_u16(&mut self) -> Result<u16, WadError> {
        self.need(2)?;
        let v = u16::from_le_bytes([self.buf[self.pos], self.buf[self.pos + 1]]);
        self.pos += 2;
        Ok(v)
    }

    pub fn read_u32(&mut self) -> Result<u32, WadError> {
        self.need(4)?;
        let v = u32::from_le_bytes([
            self.buf[self.pos],
            self.buf[self.pos + 1],
            self.buf[self.pos + 2],
            self.buf[self.pos + 3],
        ]);
        self.pos += 4;
        Ok(v)
    }

    pub fn read_i16(&mut self) -> Result<i16, WadError> {
        Ok(self.read_u16()? as i16)
    }

    pub fn read_i32(&mut self) -> Result<i32, WadError> {
        Ok(self.read_u32()? as i32)
    }

    /// Returns the next `n` bytes and advances past them.
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], WadError> {
        self.need(n)?;
        let v = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(v)
    }

    /// Advances `n` bytes without reading them.
    pub fn skip(&mut self, n: usize) -> Result<(), WadError> {
        self.need(n)?;
        self.pos += n;
        Ok(())
    }
}
