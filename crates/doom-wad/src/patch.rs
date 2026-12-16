//! Patch decoding: the column/run format used by wall textures, flats
//! overlays and sprites (`patch_t` in the original engine).

use crate::{LeReader, WadError};

/// One opaque run of pixels within a patch column, starting at pixel row
/// `top_delta`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatchRun {
    /// First pixel row of this run.
    pub top_delta: u8,
    /// Palette indices of the run, top to bottom.
    pub pixels: Vec<u8>,
}

/// A decoded patch: dimensions, offsets and its columns of runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Patch {
    /// Width in pixels.
    pub width: i16,
    /// Height in pixels.
    pub height: i16,
    /// Horizontal drawing offset.
    pub left_offset: i16,
    /// Vertical drawing offset.
    pub top_offset: i16,
    /// One entry per column; each column holds its opaque runs in stored
    /// order.
    pub columns: Vec<Vec<PatchRun>>,
}

const COLUMN_END: u8 = 0xFF;

/// Decodes a `patch_t` image from raw lump bytes.
pub fn parse_patch(data: &[u8]) -> Result<Patch, WadError> {
    if data.len() < 8 {
        return Err(WadError::UnexpectedEof {
            offset: 0,
            needed: 8,
        });
    }
    let mut header = LeReader::new(&data[0..8]);
    let width = header.read_i16()?;
    let height = header.read_i16()?;
    let left_offset = header.read_i16()?;
    let top_offset = header.read_i16()?;

    if width <= 0 || height <= 0 {
        return Err(WadError::InvalidPatchDimensions { width, height });
    }
    let width = width as usize;
    let table_end = 8 + width * 4;
    if table_end > data.len() {
        return Err(WadError::UnexpectedEof {
            offset: 0,
            needed: table_end,
        });
    }

    let mut offsets = Vec::with_capacity(width);
    let mut table = LeReader::new(&data[8..table_end]);
    for column in 0..width {
        let offset = table.read_u32()? as usize;
        if offset < table_end || offset > data.len() {
            return Err(WadError::PatchColumnOutOfRange {
                column,
                offset,
                data_len: data.len(),
            });
        }
        offsets.push(offset);
    }

    let mut columns = Vec::with_capacity(width);
    for (column, &offset) in offsets.iter().enumerate() {
        let mut r = LeReader::new(&data[offset..]);
        let mut runs = Vec::new();
        loop {
            let top_delta = r.read_u8()?;
            if top_delta == COLUMN_END {
                break;
            }
            let length = r.read_u8()? as usize;
            let pixels = r.take(length)?.to_vec();
            runs.push(PatchRun { top_delta, pixels });
        }
        let _ = column;
        columns.push(runs);
    }

    Ok(Patch {
        width: width as i16,
        height,
        left_offset,
        top_offset,
        columns,
    })
}
