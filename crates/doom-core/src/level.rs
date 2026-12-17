//! Level build: map lumps to validated level data.
//!
//! Port of Chocolate DOOM `p_setup.c`'s loaders, with cross-lump index
//! validation that the C original skipped. Conversions match the original:
//! vertex coordinates, node partition line and bounding boxes, sector
//! heights, sidedef offsets and seg angle/offset are shifted `<< FRACBITS`
//! into `Fixed`; flags, specials, tags and light levels stay raw.
//! Malformed or unsupported data is an error, never a panic — including
//! modern node formats, which are detected and named (M9 will add support).

use crate::fixed::{FRACUNIT, Fixed};
use doom_wad::WadSet;
use doom_wad::map::{self as wadmap, BlockMap};
use std::fmt;

/// Level-build failures. Errors carry enough context to locate the fault in
/// the map data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LevelError {
    /// A required map lump is absent for this map.
    MissingLump { name: String },
    /// The NODES lump uses a modern extended format; named so the user
    /// knows exactly what is unsupported.
    UnsupportedNodeFormat { magic: String },
    /// A cross-lump index is out of range; `what` names the site (e.g.
    /// "linedef 3 v1", "sidedef 5 sector").
    IndexOutOfRange {
        what: String,
        index: usize,
        len: usize,
    },
    /// Subsector seg ranges do not cover every seg exactly.
    SegCoverage { expected: usize, found: usize },
    /// A REJECT lump of nonzero length does not match the sector count.
    RejectSizeMismatch { expected: usize, actual: usize },
    /// A map lump failed to parse; the message carries the lump and cause.
    Parse { name: String, message: String },
}

impl fmt::Display for LevelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LevelError::MissingLump { name } => {
                write!(f, "map is missing required lump {name:?}")
            }
            LevelError::UnsupportedNodeFormat { magic } => write!(
                f,
                "unsupported extended node format {magic:?}; only vanilla \
                 NODES are supported"
            ),
            LevelError::IndexOutOfRange { what, index, len } => {
                write!(f, "{what} index {index} out of range (len {len})")
            }
            LevelError::SegCoverage { expected, found } => {
                write!(f, "subsector seg ranges cover {found} of {expected} segs")
            }
            LevelError::RejectSizeMismatch { expected, actual } => {
                write!(f, "REJECT lump is {actual} bytes, expected {expected}")
            }
            LevelError::Parse { name, message } => {
                write!(f, "failed to parse lump {name:?}: {message}")
            }
        }
    }
}

impl std::error::Error for LevelError {}

/// One linedef: vertex indices into `Level::vertexes`, sidedef indices into
/// `Level::sides`. `dx`/`dy`, the slope type and the bounding box are the
/// computed fields of `P_LoadLineDefs`; `v1_pos` is the first vertex
/// position for the point-side functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub v1: u16,
    pub v2: u16,
    pub dx: Fixed,
    pub dy: Fixed,
    pub slope_type: SlopeType,
    /// Box order follows the original: BOXLEFT, BOXRIGHT, BOXBOTTOM, BOXTOP.
    pub bbox: [Fixed; 4],
    pub flags: u16,
    pub special: u16,
    pub tag: u16,
    pub front_sector: u16,
    pub back_sector: Option<u16>,
    /// Sidedef indices (`sidenum`), for texture lookup.
    pub side_right: Option<u16>,
    pub side_left: Option<u16>,
    /// Position of vertex `v1` (the line's origin for side tests).
    pub v1_pos: (Fixed, Fixed),
}

/// The four slope classes of `P_LoadLineDefs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlopeType {
    Horizontal,
    Vertical,
    Positive,
    Negative,
}

pub const BOX_LEFT: usize = 0;
pub const BOX_RIGHT: usize = 1;
pub const BOX_BOTTOM: usize = 2;
pub const BOX_TOP: usize = 3;

/// Port of `P_PointOnLineSide`: 0 = front side, 1 = back side.
pub fn point_on_line_side(x: Fixed, y: Fixed, line: &Line) -> u32 {
    if line.dx.0 == 0 {
        if x.0 <= line.v1_pos.0.0 {
            return (line.dy.0 > 0) as u32;
        }
        return (line.dy.0 < 0) as u32;
    }
    if line.dy.0 == 0 {
        if y.0 <= line.v1_pos.1.0 {
            return (line.dx.0 < 0) as u32;
        }
        return (line.dx.0 > 0) as u32;
    }
    let dx = x - line.v1_pos.0;
    let dy = y - line.v1_pos.1;
    let left = (line.dy >> 8) * dx;
    let right = dy * (line.dx >> 8);
    if right.0 < left.0 {
        return 0; // front side
    }
    1 // back side
}

/// Port of `P_PointOnDivlineSide`, including the sign-check branch that the
/// original uses to dodge overflow.
pub fn point_on_divline_side(x: Fixed, y: Fixed, line: &DivLine) -> u32 {
    if line.dx.0 == 0 {
        if x.0 <= line.x.0 {
            return (line.dy.0 > 0) as u32;
        }
        return (line.dy.0 < 0) as u32;
    }
    if line.dy.0 == 0 {
        if y.0 <= line.y.0 {
            return (line.dx.0 < 0) as u32;
        }
        return (line.dx.0 > 0) as u32;
    }
    let dx = x - line.x;
    let dy = y - line.y;
    if ((line.dy.0 ^ line.dx.0 ^ dx.0 ^ dy.0) & 0x8000_0000u32 as i32) != 0 {
        if (line.dy.0 ^ dx.0) & 0x8000_0000u32 as i32 != 0 {
            return 1; // left is negative
        }
        return 0;
    }
    let left = (line.dy >> 8) * dx;
    let right = dy * (line.dx >> 8);
    if right.0 < left.0 {
        return 0;
    }
    1
}

/// Port of `divline_t`: an infinite line through (x, y) with direction
/// (dx, dy).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DivLine {
    pub x: Fixed,
    pub y: Fixed,
    pub dx: Fixed,
    pub dy: Fixed,
}

/// The opening through a two-sided line, port of the `P_LineOpening`
/// globals (`opentop`, `openbottom`, `openrange`, `lowfloor`).
///
/// Deviation from the original, to be recorded in `DEVIATIONS.md`: the
/// original leaves the globals stale for single-sided lines; here every
/// field is defined for every line (single-sided lines are closed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opening {
    pub open_top: Fixed,
    pub open_bottom: Fixed,
    pub open_range: Fixed,
    pub low_floor: Fixed,
}

/// Port of `P_LineOpening`: how much room a mobj has to pass this line.
pub fn line_opening(level: &Level, linedef: u16) -> Opening {
    let line = &level.lines[linedef as usize];
    let front = &level.sectors[line.front_sector as usize];
    let Some(back_index) = line.back_sector else {
        // Single-sided: closed. Defined values instead of stale globals.
        return Opening {
            open_top: front.ceiling_height,
            open_bottom: front.floor_height,
            open_range: Fixed(0),
            low_floor: front.floor_height,
        };
    };
    let back = &level.sectors[back_index as usize];
    let open_top = front.ceiling_height.min(back.ceiling_height);
    let (open_bottom, low_floor) = if front.floor_height > back.floor_height {
        (front.floor_height, back.floor_height)
    } else {
        (back.floor_height, front.floor_height)
    };
    Opening {
        open_top,
        open_bottom,
        open_range: open_top - open_bottom,
        low_floor,
    }
}

/// Port of `P_InterceptVector`: where `v2` crosses `v1`, as a fraction of
/// `v2`'s length (0 when parallel).
pub fn intercept_vector(v2: &DivLine, v1: &DivLine) -> Fixed {
    let den = (v1.dy >> 8) * v2.dx - (v1.dx >> 8) * v2.dy;
    if den.0 == 0 {
        return Fixed(0);
    }
    let num = ((v1.x - v2.x) >> 8) * v1.dy + (v2.y - v1.y) * v1.dx;
    num / den
}

/// Port of `P_BoxOnLineSide`: -1 when the box straddles the line,
/// otherwise the side (0 front, 1 back).
pub fn box_on_line_side(tmbox: &[Fixed; 4], line: &Line) -> i32 {
    let mut p1: i32;
    let mut p2: i32;
    match line.slope_type {
        SlopeType::Horizontal => {
            p1 = (tmbox[BOX_TOP].0 > line.v1_pos.1.0) as i32;
            p2 = (tmbox[BOX_BOTTOM].0 > line.v1_pos.1.0) as i32;
            if line.dx.0 < 0 {
                p1 ^= 1;
                p2 ^= 1;
            }
        }
        SlopeType::Vertical => {
            p1 = (tmbox[BOX_RIGHT].0 < line.v1_pos.0.0) as i32;
            p2 = (tmbox[BOX_LEFT].0 < line.v1_pos.0.0) as i32;
            if line.dy.0 < 0 {
                p1 ^= 1;
                p2 ^= 1;
            }
        }
        SlopeType::Positive => {
            p1 = point_on_line_side(tmbox[BOX_LEFT], tmbox[BOX_TOP], line) as i32;
            p2 = point_on_line_side(tmbox[BOX_RIGHT], tmbox[BOX_BOTTOM], line) as i32;
        }
        SlopeType::Negative => {
            p1 = point_on_line_side(tmbox[BOX_RIGHT], tmbox[BOX_TOP], line) as i32;
            p2 = point_on_line_side(tmbox[BOX_LEFT], tmbox[BOX_BOTTOM], line) as i32;
        }
    }
    if p1 == p2 {
        return p1;
    }
    -1
}

/// One sidedef; offsets are `Fixed` per `p_setup.c`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Side {
    pub texture_offset: Fixed,
    pub row_offset: Fixed,
    pub upper_texture: [u8; 8],
    pub lower_texture: [u8; 8],
    pub middle_texture: [u8; 8],
    pub sector: u16,
}

/// One sector; heights are `Fixed`, the rest raw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sector {
    pub floor_height: Fixed,
    pub ceiling_height: Fixed,
    pub floor_flat: [u8; 8],
    pub ceiling_flat: [u8; 8],
    pub light_level: u16,
    pub special: u16,
    pub tag: u16,
}

/// One seg; angle and offset are `Fixed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seg {
    pub v1: u16,
    pub v2: u16,
    pub angle: Fixed,
    pub linedef: u16,
    pub side: u16,
    pub offset: Fixed,
}

/// One subsector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubSector {
    pub seg_count: u16,
    pub first_seg: u16,
}

/// One BSP node; partition line and bounding boxes are `Fixed`. Children
/// are node indices, or subsector indices with the high bit set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Node {
    pub x: Fixed,
    pub y: Fixed,
    pub delta_x: Fixed,
    pub delta_y: Fixed,
    pub right_bbox: [Fixed; 4],
    pub left_bbox: [Fixed; 4],
    pub right_child: u16,
    pub left_child: u16,
}

/// A built, validated static level. Runtime state (mobjs, movers) lives in
/// the game, not here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Level {
    pub things: Vec<wadmap::MapThing>,
    pub lines: Vec<Line>,
    pub sides: Vec<Side>,
    pub vertexes: Vec<(Fixed, Fixed)>,
    pub segs: Vec<Seg>,
    pub ssectors: Vec<SubSector>,
    pub nodes: Vec<Node>,
    pub sectors: Vec<Sector>,
    /// Sector index of each subsector, port of `subsector_t::sector`
    /// (resolved from the first seg's linedef side, validated at build).
    pub ssector_sectors: Vec<u16>,
    /// Lines touching each sector via either side, port of
    /// `sector_t::lines` (used by the surrounding-height searches).
    pub sector_lines: Vec<Vec<u16>>,
    pub reject: Vec<u8>,
    pub blockmap: BlockMap,
}

fn fixed_from_i16(v: i16) -> Fixed {
    Fixed((i32::from(v)) << 16)
}

/// Builds and validates a level from the map `map` (e.g. "MAP01") found in
/// the set.
pub fn build_level(set: &WadSet, map: &str) -> Result<Level, LevelError> {
    // The map marker lump itself must exist: a set without it has no such
    // map.
    if set.lump_data(map).is_err() {
        return Err(LevelError::MissingLump {
            name: map.to_string(),
        });
    }

    // Node format detection: extended formats are named, not misread.
    // Done before parsing, since the extended record layout differs.
    let nodes_raw = set.lump_data("NODES").map_err(|e| missing_or("NODES", e))?;
    if nodes_raw.len() >= 4 {
        let magic = &nodes_raw[0..4];
        if magic == b"xNOD" || magic == b"zNOD" {
            return Err(LevelError::UnsupportedNodeFormat {
                magic: String::from_utf8_lossy(magic).into_owned(),
            });
        }
    }

    // The map marker itself must exist: a set without it has no such map.
    if set.lump_data(map).is_err() {
        return Err(LevelError::MissingLump {
            name: map.to_string(),
        });
    }

    let things = parse(set, map, "THINGS", wadmap::parse_things)?;
    let linedefs = parse(set, map, "LINEDEFS", wadmap::parse_linedefs)?;
    let sidedefs = parse(set, map, "SIDEDEFS", wadmap::parse_sidedefs)?;
    let vertexes = parse(set, map, "VERTEXES", wadmap::parse_vertexes)?;
    let segs = parse(set, map, "SEGS", wadmap::parse_segs)?;
    let ssectors = parse(set, map, "SSECTORS", wadmap::parse_ssectors)?;
    let nodes = parse(set, map, "NODES", wadmap::parse_nodes)?;
    let sectors = parse(set, map, "SECTORS", wadmap::parse_sectors)?;
    let reject = set
        .lump_data("REJECT")
        .map_err(|e| missing_or("REJECT", e))?
        .to_vec();
    let blockmap_data = set
        .lump_data("BLOCKMAP")
        .map_err(|e| missing_or("BLOCKMAP", e))?;
    let blockmap = wadmap::parse_blockmap(blockmap_data).map_err(|e| LevelError::Parse {
        name: "BLOCKMAP".into(),
        message: e.to_string(),
    })?;

    // Vertexes: SHORT(x) << FRACBITS, exactly as p_setup.c.
    let vertexes: Vec<(Fixed, Fixed)> = vertexes
        .iter()
        .map(|v| (fixed_from_i16(v.x), fixed_from_i16(v.y)))
        .collect();

    // Sidedefs (built before lines: P_LoadLineDefs resolves sectors).
    let sides: Vec<Side> = sidedefs
        .iter()
        .map(|s| Side {
            texture_offset: fixed_from_i16(s.x_offset),
            row_offset: fixed_from_i16(s.y_offset),
            upper_texture: s.upper_texture,
            lower_texture: s.lower_texture,
            middle_texture: s.middle_texture,
            sector: s.sector,
        })
        .collect();

    // Linedefs with index validation and the computed fields of
    // P_LoadLineDefs: dx/dy, slope type, bounding box, front/back sectors.
    let mut lines = Vec::with_capacity(linedefs.len());
    for (i, line) in linedefs.iter().enumerate() {
        check(line.v1 as usize, vertexes.len(), format!("linedef {i} v1"))?;
        check(line.v2 as usize, vertexes.len(), format!("linedef {i} v2"))?;
        if let Some(side) = line.side_right {
            check(
                sidedefs[side as usize].sector as usize,
                sectors.len(),
                format!("linedef {i} right sidedef sector"),
            )?;
        }
        if let Some(side) = line.side_left {
            check(
                sidedefs[side as usize].sector as usize,
                sectors.len(),
                format!("linedef {i} left sidedef sector"),
            )?;
        }
        let v1_pos = vertexes[line.v1 as usize];
        let v2_pos = vertexes[line.v2 as usize];
        let dx = v2_pos.0 - v1_pos.0;
        let dy = v2_pos.1 - v1_pos.1;
        let slope_type = if dx.0 == 0 {
            SlopeType::Vertical
        } else if dy.0 == 0 {
            SlopeType::Horizontal
        } else if (dy / dx).0 > 0 {
            SlopeType::Positive
        } else {
            SlopeType::Negative
        };
        let bbox = [
            v1_pos.0.min(v2_pos.0),
            v1_pos.0.max(v2_pos.0),
            v1_pos.1.min(v2_pos.1),
            v1_pos.1.max(v2_pos.1),
        ];
        lines.push(Line {
            v1: line.v1,
            v2: line.v2,
            dx,
            dy,
            slope_type,
            bbox,
            flags: line.flags,
            special: line.special,
            tag: line.tag,
            front_sector: line
                .side_right
                .map(|s| sides[s as usize].sector)
                .unwrap_or(0),
            back_sector: line.side_left.map(|s| sides[s as usize].sector),
            side_right: line.side_right,
            side_left: line.side_left,
            v1_pos,
        });
    }

    // Sectors.
    let built_sectors: Vec<Sector> = sectors
        .iter()
        .map(|s| Sector {
            floor_height: fixed_from_i16(s.floor_height),
            ceiling_height: fixed_from_i16(s.ceiling_height),
            floor_flat: s.floor_flat,
            ceiling_flat: s.ceiling_flat,
            light_level: s.light_level as u16,
            special: s.special,
            tag: s.tag,
        })
        .collect();

    // Segs: endpoints, linedef, side present on that line.
    let mut built_segs = Vec::with_capacity(segs.len());
    for (i, seg) in segs.iter().enumerate() {
        check(seg.v1 as usize, vertexes.len(), format!("seg {i} v1"))?;
        check(seg.v2 as usize, vertexes.len(), format!("seg {i} v2"))?;
        check(
            seg.linedef as usize,
            lines.len(),
            format!("seg {i} linedef"),
        )?;
        if seg.direction > 1 {
            return Err(LevelError::IndexOutOfRange {
                what: format!("seg {i} side"),
                index: seg.direction as usize,
                len: 2,
            });
        }
        let line = &linedefs[seg.linedef as usize];
        let present = if seg.direction == 0 {
            line.side_right
        } else {
            line.side_left
        };
        if present.is_none() {
            return Err(LevelError::IndexOutOfRange {
                what: format!("seg {i} side {} of linedef", seg.direction),
                index: seg.linedef as usize,
                len: linedefs.len(),
            });
        }
        built_segs.push(Seg {
            v1: seg.v1,
            v2: seg.v2,
            angle: Fixed((i32::from(seg.angle)) << 16),
            linedef: seg.linedef,
            side: seg.direction,
            offset: Fixed((i32::from(seg.offset)) << 16),
        });
    }

    // Subsectors must jointly cover every seg exactly, and each carries
    // its sector from the first seg's linedef side (`subsector_t::sector`).
    let mut covered = vec![false; built_segs.len()];
    let mut total = 0usize;
    let mut ssector_sectors = Vec::with_capacity(ssectors.len());
    for (i, ss) in ssectors.iter().enumerate() {
        let first = ss.first_seg as usize;
        let count = ss.seg_count as usize;
        if first + count > built_segs.len() {
            return Err(LevelError::IndexOutOfRange {
                what: format!("subsector {i} seg range"),
                index: first + count,
                len: built_segs.len(),
            });
        }
        for seg in &mut covered[first..first + count] {
            *seg = true;
        }
        total += count;
        let seg = &built_segs[first];
        let line = &lines[seg.linedef as usize];
        ssector_sectors.push(if seg.side == 0 {
            line.front_sector
        } else {
            line.back_sector.unwrap_or(line.front_sector)
        });
    }
    let marked = covered.iter().filter(|c| **c).count();
    if total != built_segs.len() || marked != built_segs.len() {
        return Err(LevelError::SegCoverage {
            expected: built_segs.len(),
            found: marked,
        });
    }

    // Nodes: children are node indices or subsector indices with bit 15.
    let mut built_nodes = Vec::with_capacity(nodes.len());
    for (i, node) in nodes.iter().enumerate() {
        for (j, child) in [node.right_child, node.left_child].into_iter().enumerate() {
            let side = if j == 0 { "right" } else { "left" };
            if child & 0x8000 != 0 {
                check(
                    (child & 0x7FFF) as usize,
                    ssectors.len(),
                    format!("node {i} {side} subsector"),
                )?;
            } else {
                check(child as usize, nodes.len(), format!("node {i} {side} node"))?;
            }
        }
        built_nodes.push(Node {
            x: fixed_from_i16(node.x),
            y: fixed_from_i16(node.y),
            delta_x: fixed_from_i16(node.delta_x),
            delta_y: fixed_from_i16(node.delta_y),
            right_bbox: node.right_bbox.map(fixed_from_i16),
            left_bbox: node.left_bbox.map(fixed_from_i16),
            right_child: node.right_child,
            left_child: node.left_child,
        });
    }

    // BLOCKMAP line references.
    for row in 0..blockmap.rows {
        for column in 0..blockmap.columns {
            if let Some(lines_in_block) = blockmap.block_lines(column, row).ok().flatten() {
                for line in lines_in_block {
                    check(
                        *line as usize,
                        lines.len(),
                        format!("blockmap block ({column},{row}) line"),
                    )?;
                }
            }
        }
    }

    // REJECT: zero length is allowed (all-unknown), otherwise exact size.
    let n = built_sectors.len();
    let expected = (n * n).div_ceil(8);
    if !reject.is_empty() && reject.len() != expected {
        return Err(LevelError::RejectSizeMismatch {
            expected,
            actual: reject.len(),
        });
    }

    Ok(Level {
        things,
        lines,
        sides,
        vertexes,
        segs: built_segs,
        ssectors: ssectors
            .iter()
            .map(|s| SubSector {
                seg_count: s.seg_count,
                first_seg: s.first_seg,
            })
            .collect(),
        nodes: built_nodes,
        sectors: built_sectors.clone(),
        ssector_sectors,
        sector_lines: {
            let mut lists = vec![Vec::new(); built_sectors.len()];
            for (line_index, line) in linedefs.iter().enumerate() {
                if let Some(side) = line.side_right {
                    lists[sidedefs[side as usize].sector as usize].push(line_index as u16);
                }
                if let Some(side) = line.side_left {
                    lists[sidedefs[side as usize].sector as usize].push(line_index as u16);
                }
            }
            lists
        },
        reject,
        blockmap,
    })
}

fn check(index: usize, len: usize, what: String) -> Result<(), LevelError> {
    if index < len {
        Ok(())
    } else {
        Err(LevelError::IndexOutOfRange { what, index, len })
    }
}

fn missing_or(name: &str, err: doom_wad::WadError) -> LevelError {
    match err {
        doom_wad::WadError::LumpNotFound { .. } => LevelError::MissingLump {
            name: name.to_string(),
        },
        other => LevelError::Parse {
            name: name.to_string(),
            message: other.to_string(),
        },
    }
}

fn parse<T>(
    set: &WadSet,
    _map: &str,
    lump: &str,
    parser: fn(&[u8]) -> Result<Vec<T>, doom_wad::WadError>,
) -> Result<Vec<T>, LevelError> {
    let data = set.lump_data(lump).map_err(|e| missing_or(lump, e))?;
    parser(data).map_err(|e| LevelError::Parse {
        name: lump.to_string(),
        message: e.to_string(),
    })
}

// The map marker lump itself ("MAP01") must exist for the map to be found.
impl Level {
    /// The `Fixed` origin of the blockmap grid, per `p_setup.c`
    /// (`bmaporgx`, `bmaporgy`).
    pub fn blockmap_origin(&self) -> (Fixed, Fixed) {
        (
            Fixed((i32::from(self.blockmap.origin_x)) << 16),
            Fixed((i32::from(self.blockmap.origin_y)) << 16),
        )
    }

    /// Port of `getNextSector`: the other sector of a two-sided line, if
    /// any.
    fn next_sector(&self, line: &Line, sector: u16) -> Option<u16> {
        if line.front_sector == sector {
            line.back_sector
        } else {
            Some(line.front_sector)
        }
    }

    /// Port of `P_FindLowestCeilingSurrounding`.
    pub fn find_lowest_ceiling_surrounding(&self, sector: u16) -> Fixed {
        let mut height = Fixed(i32::MAX);
        for &line_index in &self.sector_lines[sector as usize] {
            let Some(other) = self.next_sector(&self.lines[line_index as usize], sector) else {
                continue;
            };
            height = height.min(self.sectors[other as usize].ceiling_height);
        }
        height
    }

    /// Port of `P_FindLowestFloorSurrounding`.
    pub fn find_lowest_floor_surrounding(&self, sector: u16) -> Fixed {
        let mut height = Fixed(i32::MAX);
        for &line_index in &self.sector_lines[sector as usize] {
            let Some(other) = self.next_sector(&self.lines[line_index as usize], sector) else {
                continue;
            };
            height = height.min(self.sectors[other as usize].floor_height);
        }
        height
    }
}

/// MAPBLOCKSHIFT: block = (position - origin) >> (FRACBITS + 7), i.e. one
/// block is 128 world units.
pub const MAPBLOCK_SHIFT: u32 = 16 + 7;

/// Block column for a world X, given the blockmap origin (`P_GetBlockX`).
pub fn block_column(x: Fixed, origin_x: Fixed) -> u16 {
    ((x.0 - origin_x.0) >> MAPBLOCK_SHIFT) as u16
}

/// Block row for a world Y.
pub fn block_row(y: Fixed, origin_y: Fixed) -> u16 {
    ((y.0 - origin_y.0) >> MAPBLOCK_SHIFT) as u16
}

/// Port of `R_PointInSubsector`: walks the BSP tree from the root (the
/// last node) to a subsector index. Zero nodes resolves to subsector 0,
/// matching the single-subsector shortcut.
pub fn point_in_subsector(level: &Level, x: Fixed, y: Fixed) -> u16 {
    if level.nodes.is_empty() {
        return 0;
    }
    let mut node_index = level.nodes.len() - 1;
    loop {
        let node = &level.nodes[node_index];
        let line = DivLine {
            x: node.x,
            y: node.y,
            dx: node.delta_x,
            dy: node.delta_y,
        };
        let side = point_on_divline_side(x, y, &line) as usize;
        let child = if side == 0 {
            node.right_child
        } else {
            node.left_child
        };
        if child & 0x8000 != 0 {
            return child & 0x7FFF;
        }
        node_index = child as usize;
    }
}

/// Per-pass dedup for blockmap line lists: the port of the original's
/// `validcount` global, owned by the caller so the borrow checker keeps the
/// discipline.
pub struct BlockCursor {
    stamps: Vec<u32>,
    stamp: u32,
}

impl BlockCursor {
    /// One cursor per map; `lines` is the line count.
    pub fn new(lines: usize) -> BlockCursor {
        BlockCursor {
            stamps: vec![0; lines],
            stamp: 0,
        }
    }

    /// Starts a pass: `validcount += 1`.
    pub fn begin(&mut self) {
        self.stamp = self.stamp.wrapping_add(1);
    }

    /// The unique lines recorded for this block, in stored order. Out of
    /// range blocks iterate empty, like `P_BlockLinesIterator`'s guard.
    pub fn block_lines<'a>(
        &'a mut self,
        level: &'a Level,
        column: u16,
        row: u16,
    ) -> impl Iterator<Item = u16> + 'a {
        self.begin();
        let stamp = self.stamp;
        let in_range = column < level.blockmap.columns && row < level.blockmap.rows;
        let list: &[u16] = if in_range {
            level
                .blockmap
                .block_lines(column, row)
                .ok()
                .flatten()
                .unwrap_or(&[])
        } else {
            &[]
        };
        list.iter().filter_map(move |line| {
            let index = *line as usize;
            if index >= self.stamps.len() || self.stamps[index] == stamp {
                return None;
            }
            self.stamps[index] = stamp;
            Some(*line)
        })
    }
}

// Silence unused-import warnings while FRACUNIT is only used by callers
// via re-export convenience; keep the constant exported from this module.
#[allow(unused_imports)]
use FRACUNIT as _FRACUNIT_UNUSED;
