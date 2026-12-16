//! Binary map lump parsers: `THINGS`, `LINEDEFS`, `SIDEDEFS`, `VERTEXES`,
//! `SEGS`, `SSECTORS`, `NODES`, `SECTORS`, `REJECT`, `BLOCKMAP`.
//!
//! Each parser takes the lump bytes and returns plain structs, field by
//! field, with bounds-checked readers — no struct transmutes (ADR 0001,
//! decision 6). Structs store raw values: cross-lump index validation (e.g.
//! linedef vertex indices) happens at level build in `doom-core`.

use crate::{LeReader, WadError};

/// One `THINGS` record: 10 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapThing {
    /// X position in 16.16 fixed world units.
    pub x: i16,
    /// Y position in 16.16 fixed world units.
    pub y: i16,
    /// Start angle, degrees counter-clockwise from east.
    pub angle: u16,
    /// Editor number identifying the thing type.
    pub thing_type: u16,
    /// Spawn flags (skill levels, multiplayer, ambush, dormant).
    pub flags: u16,
}

/// Parses a `THINGS` lump.
pub fn parse_things(data: &[u8]) -> Result<Vec<MapThing>, WadError> {
    const RECORD: usize = 10;
    check_record_size(RECORD, data.len())?;
    let (records, remainder) = data.as_chunks::<RECORD>();
    debug_assert!(remainder.is_empty());
    let mut out = Vec::with_capacity(records.len());
    for record in records {
        let mut r = LeReader::new(record);
        out.push(MapThing {
            x: r.read_i16()?,
            y: r.read_i16()?,
            angle: r.read_u16()?,
            thing_type: r.read_u16()?,
            flags: r.read_u16()?,
        });
    }
    Ok(out)
}

/// Rejects lump data that does not hold whole fixed-size records.
fn check_record_size(record: usize, data_len: usize) -> Result<(), WadError> {
    if data_len.is_multiple_of(record) {
        Ok(())
    } else {
        Err(WadError::TruncatedRecordData {
            record_size: record,
            data_len,
        })
    }
}
