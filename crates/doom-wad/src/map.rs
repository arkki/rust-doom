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

/// One `LINEDEFS` record: 14 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapLineDef {
    /// First vertex index.
    pub v1: u16,
    /// Second vertex index.
    pub v2: u16,
    /// Behaviour flags (blocking, two-sided, secret, ...).
    pub flags: u16,
    /// Line special action number.
    pub special: u16,
    /// Sector tag for triggered specials.
    pub tag: u16,
    /// Right sidedef index; `None` where the record stores `0xFFFF`.
    pub side_right: Option<u16>,
    /// Left sidedef index; `None` where the record stores `0xFFFF`.
    pub side_left: Option<u16>,
}

const NO_SIDEDEF: u16 = 0xFFFF;

/// Parses a `LINEDEFS` lump.
pub fn parse_linedefs(data: &[u8]) -> Result<Vec<MapLineDef>, WadError> {
    const RECORD: usize = 14;
    check_record_size(RECORD, data.len())?;
    let (records, remainder) = data.as_chunks::<RECORD>();
    debug_assert!(remainder.is_empty());
    let mut out = Vec::with_capacity(records.len());
    for record in records {
        let mut r = LeReader::new(record);
        out.push(MapLineDef {
            v1: r.read_u16()?,
            v2: r.read_u16()?,
            flags: r.read_u16()?,
            special: r.read_u16()?,
            tag: r.read_u16()?,
            side_right: side_or_none(r.read_u16()?),
            side_left: side_or_none(r.read_u16()?),
        });
    }
    Ok(out)
}

fn side_or_none(raw: u16) -> Option<u16> {
    if raw == NO_SIDEDEF { None } else { Some(raw) }
}

/// One `SIDEDEFS` record: 30 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapSideDef {
    /// Horizontal texture offset in 16.16 fixed world units.
    pub x_offset: i16,
    /// Vertical texture offset in 16.16 fixed world units.
    pub y_offset: i16,
    /// Upper texture, eight null-padded bytes; all-null means none.
    pub upper_texture: [u8; 8],
    /// Lower texture, eight null-padded bytes; all-null means none.
    pub lower_texture: [u8; 8],
    /// Middle texture, eight null-padded bytes; all-null means none.
    pub middle_texture: [u8; 8],
    /// Facing sector index.
    pub sector: u16,
}

/// Parses a `SIDEDEFS` lump.
pub fn parse_sidedefs(data: &[u8]) -> Result<Vec<MapSideDef>, WadError> {
    const RECORD: usize = 30;
    check_record_size(RECORD, data.len())?;
    let (records, remainder) = data.as_chunks::<RECORD>();
    debug_assert!(remainder.is_empty());
    let mut out = Vec::with_capacity(records.len());
    for record in records {
        let mut r = LeReader::new(record);
        out.push(MapSideDef {
            x_offset: r.read_i16()?,
            y_offset: r.read_i16()?,
            upper_texture: texture_name(&mut r),
            lower_texture: texture_name(&mut r),
            middle_texture: texture_name(&mut r),
            sector: r.read_u16()?,
        });
    }
    Ok(out)
}

fn texture_name(r: &mut LeReader<'_>) -> [u8; 8] {
    let mut name = [0u8; 8];
    for (slot, byte) in name.iter_mut().zip(r.take(8).expect("8 bytes in record")) {
        *slot = *byte;
    }
    name
}

/// One `VERTEXES` record: 4 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapVertex {
    /// X in 16.16 fixed world units.
    pub x: i16,
    /// Y in 16.16 fixed world units.
    pub y: i16,
}

/// Parses a `VERTEXES` lump.
pub fn parse_vertexes(data: &[u8]) -> Result<Vec<MapVertex>, WadError> {
    const RECORD: usize = 4;
    check_record_size(RECORD, data.len())?;
    let (records, remainder) = data.as_chunks::<RECORD>();
    debug_assert!(remainder.is_empty());
    let mut out = Vec::with_capacity(records.len());
    for record in records {
        let mut r = LeReader::new(record);
        out.push(MapVertex {
            x: r.read_i16()?,
            y: r.read_i16()?,
        });
    }
    Ok(out)
}

/// One `SEGS` record: 12 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapSeg {
    /// First vertex index.
    pub v1: u16,
    /// Second vertex index.
    pub v2: u16,
    /// Seg angle in binary angle units (0x10000 = full turn).
    pub angle: u16,
    /// Linedef this seg lies on.
    pub linedef: u16,
    /// 0 = right side of the linedef, 1 = left side.
    pub direction: u16,
    /// Distance along the linedef of the seg start.
    pub offset: u16,
}

/// Parses a `SEGS` lump.
pub fn parse_segs(data: &[u8]) -> Result<Vec<MapSeg>, WadError> {
    const RECORD: usize = 12;
    check_record_size(RECORD, data.len())?;
    let (records, remainder) = data.as_chunks::<RECORD>();
    debug_assert!(remainder.is_empty());
    let mut out = Vec::with_capacity(records.len());
    for record in records {
        let mut r = LeReader::new(record);
        out.push(MapSeg {
            v1: r.read_u16()?,
            v2: r.read_u16()?,
            angle: r.read_u16()?,
            linedef: r.read_u16()?,
            direction: r.read_u16()?,
            offset: r.read_u16()?,
        });
    }
    Ok(out)
}

/// One `SSECTORS` record: 4 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapSubSector {
    /// Number of segs in this subsector.
    pub seg_count: u16,
    /// Index of the first seg.
    pub first_seg: u16,
}

/// Parses an `SSECTORS` lump.
pub fn parse_ssectors(data: &[u8]) -> Result<Vec<MapSubSector>, WadError> {
    const RECORD: usize = 4;
    check_record_size(RECORD, data.len())?;
    let (records, remainder) = data.as_chunks::<RECORD>();
    debug_assert!(remainder.is_empty());
    let mut out = Vec::with_capacity(records.len());
    for record in records {
        let mut r = LeReader::new(record);
        out.push(MapSubSector {
            seg_count: r.read_u16()?,
            first_seg: r.read_u16()?,
        });
    }
    Ok(out)
}

/// One `NODES` record: 28 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapNode {
    /// Partition line start X.
    pub x: i16,
    /// Partition line start Y.
    pub y: i16,
    /// Partition line direction X.
    pub delta_x: i16,
    /// Partition line direction Y.
    pub delta_y: i16,
    /// Bounding box `[top, bottom, left, right]` of the right subtree.
    pub right_bbox: [i16; 4],
    /// Bounding box `[top, bottom, left, right]` of the left subtree.
    pub left_bbox: [i16; 4],
    /// Right child: node index, or subsector index with the high bit set.
    pub right_child: u16,
    /// Left child: node index, or subsector index with the high bit set.
    pub left_child: u16,
}

fn read_bbox(r: &mut LeReader<'_>) -> Result<[i16; 4], WadError> {
    Ok([r.read_i16()?, r.read_i16()?, r.read_i16()?, r.read_i16()?])
}

/// Parses a `NODES` lump.
pub fn parse_nodes(data: &[u8]) -> Result<Vec<MapNode>, WadError> {
    const RECORD: usize = 28;
    check_record_size(RECORD, data.len())?;
    let (records, remainder) = data.as_chunks::<RECORD>();
    debug_assert!(remainder.is_empty());
    let mut out = Vec::with_capacity(records.len());
    for record in records {
        let mut r = LeReader::new(record);
        out.push(MapNode {
            x: r.read_i16()?,
            y: r.read_i16()?,
            delta_x: r.read_i16()?,
            delta_y: r.read_i16()?,
            right_bbox: read_bbox(&mut r)?,
            left_bbox: read_bbox(&mut r)?,
            right_child: r.read_u16()?,
            left_child: r.read_u16()?,
        });
    }
    Ok(out)
}

/// One `SECTORS` record: 26 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapSector {
    /// Floor height in 16.16 fixed world units.
    pub floor_height: i16,
    /// Ceiling height in 16.16 fixed world units.
    pub ceiling_height: i16,
    /// Floor flat name, eight null-padded bytes.
    pub floor_flat: [u8; 8],
    /// Ceiling flat name, eight null-padded bytes.
    pub ceiling_flat: [u8; 8],
    /// Light level (0 = brightest, 255 = darkest).
    pub light_level: i16,
    /// Sector special type.
    pub special: u16,
    /// Sector tag for linedef specials.
    pub tag: u16,
}

/// Parses a `SECTORS` lump.
pub fn parse_sectors(data: &[u8]) -> Result<Vec<MapSector>, WadError> {
    const RECORD: usize = 26;
    check_record_size(RECORD, data.len())?;
    let (records, remainder) = data.as_chunks::<RECORD>();
    debug_assert!(remainder.is_empty());
    let mut out = Vec::with_capacity(records.len());
    for record in records {
        let mut r = LeReader::new(record);
        out.push(MapSector {
            floor_height: r.read_i16()?,
            ceiling_height: r.read_i16()?,
            floor_flat: texture_name(&mut r),
            ceiling_flat: texture_name(&mut r),
            light_level: r.read_i16()?,
            special: r.read_u16()?,
            tag: r.read_u16()?,
        });
    }
    Ok(out)
}
