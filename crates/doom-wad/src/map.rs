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
            upper_texture: texture_name(&mut r)?,
            lower_texture: texture_name(&mut r)?,
            middle_texture: texture_name(&mut r)?,
            sector: r.read_u16()?,
        });
    }
    Ok(out)
}

fn texture_name(r: &mut LeReader<'_>) -> Result<[u8; 8], WadError> {
    let mut name = [0u8; 8];
    for (slot, byte) in name.iter_mut().zip(r.take(8)?) {
        *slot = *byte;
    }
    Ok(name)
}

/// One `PNAMES`-referenced patch inside a texture definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TexturePatch {
    /// Patch origin X within the texture.
    pub origin_x: i16,
    /// Patch origin Y within the texture.
    pub origin_y: i16,
    /// Index into `PNAMES`.
    pub patch: u16,
    /// Reserved by the original format; stored as-is.
    pub step_dir: u16,
    /// Reserved by the original format; stored as-is.
    pub colormap: u16,
}

/// One texture definition from a `TEXTURE1`/`TEXTURE2` lump.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextureDef {
    /// Texture name, eight null-padded bytes.
    pub name: [u8; 8],
    /// Transparent-texture flag from the format; stored as-is.
    pub masked: bool,
    /// Texture width in pixels.
    pub width: i16,
    /// Texture height in pixels.
    pub height: i16,
    /// The patches that compose this texture.
    pub patches: Vec<TexturePatch>,
}

/// Parses a `PNAMES` lump: patch-name count then that many 8-byte names.
pub fn parse_pnames(data: &[u8]) -> Result<Vec<[u8; 8]>, WadError> {
    if data.len() < 4 {
        return Err(WadError::UnexpectedEof {
            offset: 0,
            needed: 4,
        });
    }
    let count = u32::from_le_bytes(data[0..4].try_into().expect("4 bytes")) as usize;
    // The claimed count is untrusted: never pre-allocate more than the
    // data could possibly hold; over-claims fail with UnexpectedEof below.
    let feasible = (data.len() - 4) / 8;
    let mut names = Vec::with_capacity(count.min(feasible));
    let mut r = LeReader::new(&data[4..]);
    for _ in 0..count {
        names.push(texture_name(&mut r)?);
    }
    Ok(names)
}

/// Parses a `TEXTURE1` or `TEXTURE2` lump (the two share one format):
/// texture count, per-texture offsets, then variable-length definitions.
pub fn parse_textures(data: &[u8]) -> Result<Vec<TextureDef>, WadError> {
    if data.len() < 4 {
        return Err(WadError::UnexpectedEof {
            offset: 0,
            needed: 4,
        });
    }
    let count = u32::from_le_bytes(data[0..4].try_into().expect("4 bytes")) as usize;
    let table_end = 4 + count * 4;
    if table_end > data.len() {
        return Err(WadError::UnexpectedEof {
            offset: 0,
            needed: table_end,
        });
    }
    let mut offsets = Vec::with_capacity(count);
    let mut r = LeReader::new(&data[4..table_end]);
    for index in 0..count {
        let offset = r.read_u32()? as usize;
        if offset < table_end || offset > data.len() {
            return Err(WadError::TextureOffsetOutOfRange {
                index,
                offset,
                data_len: data.len(),
            });
        }
        offsets.push(offset);
    }

    let mut out = Vec::with_capacity(count);
    for offset in offsets {
        let mut r = LeReader::new(&data[offset..]);
        let name = texture_name(&mut r)?;
        let masked = r.read_i32()? != 0;
        let width = r.read_i16()?;
        let height = r.read_i16()?;
        let _unused = r.read_i16()?; // columndirectory, obsolete
        let patch_count = r.read_i16()? as usize;
        // Untrusted negative or oversized counts must not pre-allocate
        // huge buffers; bound by the bytes actually remaining in the
        // record stream (10 bytes per patch), then let the reader fail.
        let feasible = r.remaining() / 10;
        let mut patches = Vec::with_capacity(patch_count.min(feasible));
        for _ in 0..patch_count {
            patches.push(TexturePatch {
                origin_x: r.read_i16()?,
                origin_y: r.read_i16()?,
                patch: r.read_u16()?,
                step_dir: r.read_u16()?,
                colormap: r.read_u16()?,
            });
        }
        out.push(TextureDef {
            name,
            masked,
            width,
            height,
            patches,
        });
    }
    Ok(out)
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
            floor_flat: texture_name(&mut r)?,
            ceiling_flat: texture_name(&mut r)?,
            light_level: r.read_i16()?,
            special: r.read_u16()?,
            tag: r.read_u16()?,
        });
    }
    Ok(out)
}

/// A parsed `BLOCKMAP` lump: collision grid header and per-block line
/// lists, fully validated at parse time so a malformed blockmap fails at
/// load, never mid-game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockMap {
    /// Grid origin X in 16.16 fixed world units.
    pub origin_x: i16,
    /// Grid origin Y in 16.16 fixed world units.
    pub origin_y: i16,
    /// Grid width in blocks.
    pub columns: u16,
    /// Grid height in blocks.
    pub rows: u16,
    blocks: Vec<Vec<u16>>,
}

impl BlockMap {
    /// Line numbers of the lines that pass through this block, in stored
    /// order, or `None` if the block is empty. Indices are column-major as
    /// stored: `block_lines(column, row)`.
    pub fn block_lines(&self, column: u16, row: u16) -> Result<Option<&[u16]>, WadError> {
        if column >= self.columns || row >= self.rows {
            return Err(WadError::BlockmapOutOfRange {
                needed: (row as usize * self.columns as usize + column as usize) + 1,
                data_len: self.blocks.len(),
            });
        }
        let index = row as usize * self.columns as usize + column as usize;
        match &self.blocks[index][..] {
            [] => Ok(None),
            lines => Ok(Some(lines)),
        }
    }
}

/// Parses a `BLOCKMAP` lump: header, offset table and every block's line
/// list (each terminated by `0xFFFF`).
pub fn parse_blockmap(data: &[u8]) -> Result<BlockMap, WadError> {
    if data.len() < 8 {
        return Err(WadError::UnexpectedEof {
            offset: 0,
            needed: 8,
        });
    }
    let mut header = LeReader::new(&data[0..8]);
    let origin_x = header.read_i16()?;
    let origin_y = header.read_i16()?;
    let columns = header.read_u16()?;
    let rows = header.read_u16()?;

    let block_count = columns as usize * rows as usize;
    let table_len = block_count * 2;
    let table_end = 8 + table_len;
    if table_end > data.len() {
        return Err(WadError::BlockmapOutOfRange {
            needed: table_end,
            data_len: data.len(),
        });
    }

    let mut offsets = Vec::with_capacity(block_count);
    let mut r = LeReader::new(&data[8..table_end]);
    for _ in 0..block_count {
        // Vanilla P_LoadBlockMap semantics: the offsets count 2-byte
        // words from the start of the blockmap lump.
        offsets.push(r.read_u16()? as usize * 2);
    }

    let mut blocks = Vec::with_capacity(block_count);
    for (index, &offset) in offsets.iter().enumerate() {
        if offset < table_end || offset >= data.len() {
            return Err(WadError::BlockmapOutOfRange {
                needed: offset,
                data_len: data.len(),
            });
        }
        let mut r = LeReader::new(&data[offset..]);
        let mut lines = Vec::new();
        loop {
            match r.read_u16()? {
                0xFFFF => break,
                line => lines.push(line),
            }
            if offset + lines.len() * 2 + 2 > data.len() {
                return Err(WadError::BlockmapUnterminated { block: index });
            }
        }
        blocks.push(lines);
    }

    Ok(BlockMap {
        origin_x,
        origin_y,
        columns,
        rows,
        blocks,
    })
}
