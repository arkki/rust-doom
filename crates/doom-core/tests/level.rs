//! Behavioural tests for building a `Level` from map lumps.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! Conversions follow Chocolate DOOM `p_setup.c`: vertex coordinates,
//! sector heights, sidedef offsets and seg angle/offset are shifted
//! `<< FRACBITS` into `Fixed`; everything else is stored raw. Cross-lump
//! indices are validated here; malformed or unsupported data is an error,
//! never a panic (including XNOD/ZNOD nodes, which are detected and named).

use doom_core::fixed::{FRACUNIT, Fixed};
use doom_core::level::{
    BOX_LEFT, BOX_RIGHT, DivLine, LevelError, Line, SlopeType, box_on_line_side, build_level,
    intercept_vector, line_opening, point_on_divline_side, point_on_line_side,
};
use doom_wad::{WadArchive, WadSet};

fn load_fixture(name: &str) -> WadSet {
    let path = format!("{}/../../assets/tests/{name}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("reading {path}: {e}"));
    let iwad = WadArchive::from_bytes(&bytes).expect("fixture parses");
    WadSet::from_archives(vec![iwad]).expect("set")
}

#[test]
fn builds_one_room_with_converted_coordinates() {
    let set = load_fixture("one-room.wad");
    let level = build_level(&set, "MAP01").expect("one-room builds");
    assert_eq!(level.lines.len(), 5); // 4 walls + the BSP partition line
    assert_eq!(level.sectors.len(), 1);
    assert_eq!(level.vertexes[0], (Fixed(0), Fixed(0)));
    // Sector heights shift << FRACBITS exactly like p_setup.c.
    assert_eq!(level.sectors[0].floor_height, Fixed(0));
    assert_eq!(level.sectors[0].ceiling_height, Fixed(128 * FRACUNIT));
    assert_eq!(level.sectors[0].light_level, 160);
    // Player start thing survived.
    assert!(level.things.iter().any(|t| t.thing_type == 1));
}

#[test]
fn lines_carry_computed_geometry_from_p_setup() {
    // P_LoadLineDefs computes dx/dy, the slope type, the bounding box and
    // the front/back sectors from the vertexes and sidedefs.
    let set = load_fixture("one-room.wad");
    let level = build_level(&set, "MAP01").expect("builds");
    // Line 0: the west wall (0,0)->(0,128): dx == 0, vertical, front (right
    // of north) faces the room's east side, i.e. sector 0; single-sided.
    let west = level.lines[0];
    assert_eq!(west.v1, 0);
    assert_eq!(west.dx, Fixed(0));
    assert_eq!(west.dy, Fixed(128 * FRACUNIT));
    assert_eq!(west.slope_type, SlopeType::Vertical);
    assert_eq!(west.front_sector, 0);
    assert_eq!(west.back_sector, None);
    // Line 4: the BSP partition line (128,0)->(128,128) is two-sided.
    let partition = level.lines[4];
    assert_eq!(partition.slope_type, SlopeType::Vertical);
    assert_eq!(partition.front_sector, 0);
    assert_eq!(partition.back_sector, Some(0));
    // Line 2: the south wall (256,0)->(0,0): dy == 0, horizontal, dx < 0.
    let south = level.lines[2];
    assert_eq!(south.slope_type, SlopeType::Horizontal);
    assert_eq!(south.dx, Fixed(-256 * FRACUNIT));
    // Bounding box order is BOXLEFT, BOXRIGHT, BOXBOTTOM, BOXTOP.
    assert_eq!(
        south.bbox,
        [Fixed(0), Fixed(256 * FRACUNIT), Fixed(0), Fixed(0)]
    );
}

#[test]
fn point_on_line_side_matches_the_original() {
    // Vertical line at x=100 running north: dx == 0, dy > 0.
    let north_wall = Line {
        v1: 0,
        v2: 0,
        dx: Fixed(0),
        dy: Fixed(FRACUNIT * 128),
        slope_type: SlopeType::Vertical,
        bbox: [Fixed(0); 4],
        flags: 0,
        special: 0,
        tag: 0,
        front_sector: 0,
        back_sector: None,
        side_right: None,
        side_left: None,
        v1_pos: (Fixed(100 * FRACUNIT), Fixed(0)),
    };
    // Vanilla: x <= v1.x -> dy > 0 -> 1 (west of a north-pointing line is
    // its back side); east -> dy < 0 -> 0. Verified against the compiled
    // original.
    assert_eq!(
        point_on_line_side(Fixed(50 * FRACUNIT), Fixed(0), &north_wall),
        1
    );
    assert_eq!(
        point_on_line_side(Fixed(150 * FRACUNIT), Fixed(0), &north_wall),
        0
    );
    // Horizontal line running west: dy == 0, dx < 0.
    let west_wall = Line {
        dx: Fixed(-FRACUNIT * 128),
        dy: Fixed(0),
        slope_type: SlopeType::Horizontal,
        v1_pos: (Fixed(0), Fixed(100 * FRACUNIT)),
        ..north_wall
    };
    // Vanilla: y <= v1.y -> dx < 0 -> 1; else dx > 0 -> 0.
    assert_eq!(
        point_on_line_side(Fixed(0), Fixed(50 * FRACUNIT), &west_wall),
        1
    );
    assert_eq!(
        point_on_line_side(Fixed(0), Fixed(150 * FRACUNIT), &west_wall),
        0
    );
    // Diagonal with positive slope (dx > 0, dy > 0): cross products decide.
    let diagonal = Line {
        dx: Fixed(FRACUNIT * 100),
        dy: Fixed(FRACUNIT * 100),
        slope_type: SlopeType::Positive,
        v1_pos: (Fixed(0), Fixed(0)),
        ..north_wall
    };
    // Below-right of the line: front side (0).
    assert_eq!(
        point_on_line_side(Fixed(FRACUNIT * 100), Fixed(-FRACUNIT * 10), &diagonal),
        0
    );
    // Above-left: back side (1).
    assert_eq!(
        point_on_line_side(Fixed(-FRACUNIT * 10), Fixed(FRACUNIT * 100), &diagonal),
        1
    );
}

#[test]
fn point_on_divline_side_handles_degenerate_lines() {
    let mut dl = DivLine {
        x: Fixed(100 * FRACUNIT),
        y: Fixed(0),
        dx: Fixed(0),
        dy: Fixed(FRACUNIT * 128),
    };
    // Verified against the compiled original: west of the north-pointing
    // line is side 1, east is side 0.
    assert_eq!(
        point_on_divline_side(Fixed(50 * FRACUNIT), Fixed(0), &dl),
        1
    );
    assert_eq!(
        point_on_divline_side(Fixed(150 * FRACUNIT), Fixed(0), &dl),
        0
    );
    // Degenerate: dx == dy == 0 falls in the first branch (dy is not > 0).
    dl.dx = Fixed(0);
    dl.dy = Fixed(0);
    assert_eq!(point_on_divline_side(Fixed(0), Fixed(0), &dl), 0);
}

#[test]
fn builds_the_door_fixture_with_three_sectors() {
    let set = load_fixture("door.wad");
    let level = build_level(&set, "MAP01").expect("door builds");
    assert_eq!(level.sectors.len(), 3);
    assert_eq!(level.lines.len(), 14);
}

#[test]
fn missing_map_lump_is_an_error_naming_the_lump() {
    let set = load_fixture("empty.wad");
    match build_level(&set, "MAP01") {
        Err(LevelError::MissingLump { name }) => assert_eq!(name, "MAP01"),
        other => panic!("wrong result: {other:?}"),
    }
}

#[test]
fn out_of_range_linedef_vertex_is_an_error() {
    // Build a map whose linedef references vertex 999.
    let path = format!(
        "{}/../../assets/tests/one-room.wad",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut bytes = std::fs::read(&path).unwrap();
    let tableofs = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    // Lump order: MAP01, THINGS, LINEDEFS, ... -> LINEDEFS is entry 2.
    let entry = tableofs + 16 * 2;
    let offset = u32::from_le_bytes(bytes[entry..entry + 4].try_into().unwrap()) as usize;
    // First linedef record: v1 at bytes 0..2 of the lump.
    bytes[offset..offset + 2].copy_from_slice(&999u16.to_le_bytes());
    let iwad = WadArchive::from_bytes(&bytes).expect("still parses");
    let set = WadSet::from_archives(vec![iwad]).expect("set");
    match build_level(&set, "MAP01") {
        Err(LevelError::IndexOutOfRange { what, index, len }) => {
            assert!(what.contains("linedef"), "names the site: {what}");
            assert_eq!(index, 999);
            assert!(len < 999);
        }
        other => panic!("wrong result: {other:?}"),
    }
}

#[test]
fn sidedef_referencing_a_missing_sector_is_an_error() {
    // No sentinel sector is invented (Doom2Rust finding): it is a build
    // error. Corrupt the side table's sector index past the sector count.
    let path = format!(
        "{}/../../assets/tests/one-room.wad",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut bytes = std::fs::read(&path).unwrap();
    let tableofs = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    // SIDEDEFS is entry 3; its first record's sector field is at byte 28.
    let entry = tableofs + 16 * 3;
    let offset = u32::from_le_bytes(bytes[entry..entry + 4].try_into().unwrap()) as usize;
    bytes[offset + 28..offset + 30].copy_from_slice(&7u16.to_le_bytes());
    let iwad = WadArchive::from_bytes(&bytes).expect("still parses");
    let set = WadSet::from_archives(vec![iwad]).expect("set");
    match build_level(&set, "MAP01") {
        Err(LevelError::IndexOutOfRange { what, .. }) => {
            assert!(what.contains("sector"), "names the site: {what}");
        }
        other => panic!("wrong result: {other:?}"),
    }
}

#[test]
fn subsectors_must_cover_all_segs() {
    // Two segs on one linedef; one subsector claiming only the first:
    // coverage must fail with the counts named.
    let mut linedefs = Vec::new();
    // v1=0, v2=1, flags two-sided, special 0, tag 0, right=0, left=0.
    linedefs.extend_from_slice(&[0, 0, 1, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    let mut sidedefs = vec![0u8; 30];
    sidedefs[28..30].copy_from_slice(&0u16.to_le_bytes()); // sector 0
    let mut vertexes = vec![0u8; 8];
    vertexes[2..4].copy_from_slice(&64i16.to_le_bytes()); // v1 = (0, 64)
    let mut segs = vec![0u8; 24]; // two 12-byte segs on linedef 0
    segs[4..6].copy_from_slice(&0u16.to_le_bytes()); // seg 1 linedef 0
    let mut ssectors = Vec::new();
    ssectors.extend_from_slice(&1u16.to_le_bytes()); // one seg
    ssectors.extend_from_slice(&0u16.to_le_bytes()); // first seg 0
    let mut sectors = Vec::new();
    sectors.extend_from_slice(&0i16.to_le_bytes());
    sectors.extend_from_slice(&128i16.to_le_bytes());
    sectors.extend_from_slice(b"FLAT1\0\0\0");
    sectors.extend_from_slice(b"FLAT1\0\0\0");
    sectors.extend_from_slice(&160i16.to_le_bytes());
    sectors.extend_from_slice(&0u16.to_le_bytes());
    sectors.extend_from_slice(&0u16.to_le_bytes());
    let mut nodes = vec![0u8; 28];
    // Root node children both point at subsector 0 (0x8000).
    nodes[24..26].copy_from_slice(&0x8000u16.to_le_bytes());
    nodes[26..28].copy_from_slice(&0x8000u16.to_le_bytes());
    let wad = WadWriter::iwad()
        .add_lump("MAP01", &[])
        .add_lump("THINGS", &[])
        .add_lump("LINEDEFS", &linedefs)
        .add_lump("SIDEDEFS", &sidedefs)
        .add_lump("VERTEXES", &vertexes)
        .add_lump("SEGS", &segs)
        .add_lump("SSECTORS", &ssectors)
        .add_lump("NODES", &nodes)
        .add_lump("SECTORS", &sectors)
        .add_lump("REJECT", &[])
        // Word offsets: block 0 at word 0 (the terminator at byte 8).
        // Word offsets from the lump start: the single block points at
        // word 6 (byte 12), where the 0xFFFF terminator sits.
        .add_lump(
            "BLOCKMAP",
            &[0, 0, 0, 0, 1, 0, 1, 0, 6, 0, 0xFF, 0xFF, 0xFF, 0xFF],
        )
        .finish();
    let iwad = WadArchive::from_bytes(&wad).expect("parses");
    let set = WadSet::from_archives(vec![iwad]).expect("set");
    match build_level(&set, "MAP01") {
        Err(LevelError::SegCoverage { expected, found }) => {
            assert_eq!(expected, 2);
            assert_eq!(found, 1);
        }
        other => panic!("wrong result: {other:?}"),
    }
}

#[test]
fn xnod_and_znod_nodes_are_detected_and_named() {
    for (magic, expected) in [(b"xNOD", "xNOD"), (b"zNOD", "zNOD")] {
        let wad = WadWriter::iwad()
            .add_lump("MAP01", &[])
            .add_lump("THINGS", &[])
            .add_lump("LINEDEFS", &[])
            .add_lump("SIDEDEFS", &[])
            .add_lump("VERTEXES", &[])
            .add_lump("SEGS", &[])
            .add_lump("SSECTORS", &[])
            .add_lump("NODES", magic)
            .add_lump("SECTORS", &[])
            .add_lump("REJECT", &[])
            .add_lump("BLOCKMAP", &[])
            .finish();
        let iwad = WadArchive::from_bytes(&wad).expect("parses");
        let set = WadSet::from_archives(vec![iwad]).expect("set");
        match build_level(&set, "MAP01") {
            Err(LevelError::UnsupportedNodeFormat { magic: found }) => {
                assert_eq!(found, expected);
            }
            other => panic!("wrong result: {other:?}"),
        }
    }
}

// --------------------------------------------------- point in subsector

#[test]
fn point_in_subsector_walks_the_bsp_tree() {
    use doom_core::level::point_in_subsector;
    let set = load_fixture("one-room.wad");
    let level = build_level(&set, "MAP01").expect("builds");
    // Two subsectors split at x=128 (west/left is index 0).
    assert_eq!(
        point_in_subsector(&level, Fixed(64 * FRACUNIT), Fixed(64 * FRACUNIT)),
        0
    );
    assert_eq!(
        point_in_subsector(&level, Fixed(192 * FRACUNIT), Fixed(64 * FRACUNIT)),
        1
    );
    // Far outside: the degenerate vertical branch sends x > node.x to the
    // right side, deterministically.
    assert_eq!(
        point_in_subsector(&level, Fixed(400 * FRACUNIT), Fixed(64 * FRACUNIT)),
        1
    );
    // Level start point exactly on the partition line: x <= node.x ->
    // west subsector (the <= matters, verified against the original).
    assert_eq!(
        point_in_subsector(&level, Fixed(128 * FRACUNIT), Fixed(64 * FRACUNIT)),
        0
    );
}

#[test]
fn point_in_subsector_with_a_single_node_map() {
    use doom_core::level::point_in_subsector;
    // The lift fixture has one root node whose children both point at
    // subsector 0; any point resolves there.
    let set = load_fixture("lift.wad");
    let level = build_level(&set, "MAP01").expect("builds");
    assert_eq!(level.ssectors.len(), 2);
    assert_eq!(
        point_in_subsector(&level, Fixed(48 * FRACUNIT), Fixed(64 * FRACUNIT)),
        0
    );
    assert_eq!(
        point_in_subsector(&level, Fixed(200 * FRACUNIT), Fixed(64 * FRACUNIT)),
        1
    );
}

use doom_wad::WadWriter;

// ------------------------------------------------------ point to angle

#[test]
fn point_to_angle_matches_the_compiled_original() {
    use doom_core::tables::{Angle, point_to_angle};
    // Inputs and expected outputs come from the upstream table fed through
    // a compiled reference of R_PointToAngle / R_PointToAngle2.
    let cases: [(i32, i32, i32, i32, Angle); 9] = [
        // origin view -> east: 0
        (0, 0, 128 * FRACUNIT, 0, Angle(0)),
        // tiny north offset: ANG90 - 1 - tantoangle[SLOPERANGE]
        (0, 0, 0, 128, Angle(536_870_911)),
        // tiny west offset
        (0, 0, -128, 0, Angle(1_610_612_735)),
        // tiny south offset
        (0, 0, 0, -128, Angle(3_758_096_384)),
        // 45-degree north-east: x == y hits the table end (ANG45 slice)
        (0, 0, 100 * FRACUNIT, 100 * FRACUNIT, Angle(536_870_911)),
        // same point twice: 0
        (5, 5, 5, 5, Angle(0)),
        // south-east, shallow
        (0, 0, 50 * FRACUNIT, -100 * FRACUNIT, Angle(3_538_158_880)),
        // north-west, steep
        (0, 0, -100 * FRACUNIT, 50 * FRACUNIT, Angle(1_830_550_239)),
        // far east with a speck of y: x > y, slope 0
        (0, 0, 300 * FRACUNIT, 1, Angle(0)),
    ];
    for (i, (x1, y1, x2, y2, expected)) in cases.iter().enumerate() {
        let got = point_to_angle(*x1, *y1, *x2, *y2);
        assert_eq!(got, *expected, "case {i}");
    }
}

#[test]
fn tantoangle_table_has_the_reference_shape() {
    use doom_core::tables::{Angle, SLOPERANGE, slope_div, tantoangle};
    assert_eq!(tantoangle().len(), 2049);
    assert_eq!(tantoangle()[0], Angle(0));
    assert_eq!(tantoangle()[1], Angle(333_772));
    // The extraction is 1:1: file line k is table index k-1.
    assert_eq!(tantoangle()[1022], Angle(316_399_168));
    assert_eq!(tantoangle()[1023], Angle(316_666_336));
    assert_eq!(tantoangle()[2047], Angle(536_704_000));
    assert_eq!(tantoangle()[2048], Angle(536_870_912)); // ANG45: slope 1
    assert_eq!(SLOPERANGE, 2048);
    // SlopeDiv: den < 512 clamps to SLOPERANGE.
    assert_eq!(slope_div(0, 511), SLOPERANGE);
    // Shallow slope y/x = 1/256: ans = 8 * 65536 / 65536 = 8.
    assert_eq!(slope_div(1 << 16, 256 << 16), 8);
    // x == y: exactly the top of the slope slice.
    assert_eq!(slope_div(4 << 16, 4 << 16), 2048);
    // Steeper than 1 clamps.
    assert_eq!(slope_div(8 << 16, 4 << 16), SLOPERANGE);
}

// --------------------------------------------------- blockmap iteration

#[test]
fn block_lines_iterate_unique_over_a_block() {
    use doom_core::level::{BlockCursor, block_column, block_row};
    let set = load_fixture("one-room.wad");
    let level = build_level(&set, "MAP01").expect("builds");
    let mut cursor = BlockCursor::new(level.lines.len());
    // MAPBLOCKSHIFT = FRACBITS + 7: blocks are 128 world units. Position
    // (128, 64) with the fixture's grid origin (-128, -128) lands in
    // column (128 + 128) >> 7 = 2, row (64 + 128) >> 7 = 1.
    let x = Fixed(128 * FRACUNIT);
    let y = Fixed(64 * FRACUNIT);
    let (org_x, org_y) = level.blockmap_origin();
    let column = block_column(x, org_x);
    let row = block_row(y, org_y);
    assert_eq!(column, 2);
    assert_eq!(row, 1);
    let first: Vec<u16> = cursor.block_lines(&level, column, row).collect();
    assert!(!first.is_empty(), "the block covers part of the room");
    // The same block yields the same list twice: the cursor dedups per pass.
    let second: Vec<u16> = cursor.block_lines(&level, column, row).collect();
    assert_eq!(first, second);
    // Every line index is in range and unique.
    let mut seen = std::collections::BTreeSet::new();
    for line in &first {
        assert!((*line as usize) < level.lines.len());
        assert!(seen.insert(*line), "no duplicates within a pass");
    }
    // Out-of-range blocks iterate empty, like P_BlockLinesIterator's guard.
    let empty: Vec<u16> = cursor.block_lines(&level, 99, 0).collect();
    assert!(empty.is_empty());
}

// ------------------------------------------------------------ line opening

#[test]
fn line_opening_of_a_two_sided_line_spans_both_sectors() {
    let set = load_fixture("one-room.wad");
    let level = build_level(&set, "MAP01").expect("builds");
    // The partition line: front and back sectors are both the room
    // (floor 0, ceiling 128).
    let opening = line_opening(&level, 4);
    assert_eq!(opening.open_top, Fixed(128 * FRACUNIT));
    assert_eq!(opening.open_bottom, Fixed(0));
    assert_eq!(opening.open_range, Fixed(128 * FRACUNIT));
    assert_eq!(opening.low_floor, Fixed(0));
}

#[test]
fn line_opening_of_a_single_sided_line_is_closed() {
    let set = load_fixture("one-room.wad");
    let level = build_level(&set, "MAP01").expect("builds");
    // The west wall has no back sector: nothing can pass.
    let opening = line_opening(&level, 0);
    assert_eq!(opening.open_range, Fixed(0));
    // Unlike the original's stale globals, the other fields are defined:
    // open_top/open_bottom come from the front sector.
    assert_eq!(opening.open_top, Fixed(128 * FRACUNIT));
    assert_eq!(opening.open_bottom, Fixed(0));
}

#[test]
fn line_opening_of_a_closed_door_is_zero_range() {
    let set = load_fixture("door.wad");
    let level = build_level(&set, "MAP01").expect("builds");
    // Line 8 is the door trigger: front sector is the closed door
    // (ceiling 0, floor 0), back is room A (ceiling 128, floor 0).
    let opening = line_opening(&level, 8);
    assert_eq!(opening.open_top, Fixed(0));
    assert_eq!(opening.open_bottom, Fixed(0));
    assert_eq!(opening.open_range, Fixed(0));
    assert_eq!(opening.low_floor, Fixed(0));
}

// -------------------------------------------------------- intercept vector

#[test]
fn intercept_vector_matches_the_compiled_original() {
    // Ray from the origin heading east crosses a wall standing at x=100
    // running north: distance along the ray is 1.0 in fixed units.
    let ray = DivLine {
        x: Fixed(0),
        y: Fixed(0),
        dx: Fixed(100 * FRACUNIT),
        dy: Fixed(0),
    };
    let wall = DivLine {
        x: Fixed(100 * FRACUNIT),
        y: Fixed(0),
        dx: Fixed(0),
        dy: Fixed(100 * FRACUNIT),
    };
    assert_eq!(intercept_vector(&ray, &wall), Fixed(FRACUNIT));
    // Parallel lines never cross: the original returns 0.
    let shifted = DivLine {
        y: Fixed(100 * FRACUNIT),
        ..ray
    };
    assert_eq!(intercept_vector(&shifted, &ray), Fixed(0));
    // A 45-degree ray reaches x=100 at t = 1.0 along itself.
    let diagonal = DivLine {
        dx: Fixed(100 * FRACUNIT),
        dy: Fixed(100 * FRACUNIT),
        ..ray
    };
    assert_eq!(intercept_vector(&diagonal, &wall), Fixed(FRACUNIT));
}

// --------------------------------------------------------- box on line side

#[test]
fn box_on_line_side_classifies_by_slope_type() {
    let set = load_fixture("one-room.wad");
    let level = build_level(&set, "MAP01").expect("builds");
    // A box entirely west of the partition line (x=128): vertical slope,
    // so p1 = right < v1.x, p2 = left < v1.x, no flip (dy > 0).
    let mut box_west = [Fixed(0); 4];
    box_west[BOX_LEFT] = Fixed(0);
    box_west[BOX_RIGHT] = Fixed(64 * FRACUNIT);
    box_west[2] = Fixed(0);
    box_west[3] = Fixed(64 * FRACUNIT);
    assert_eq!(box_on_line_side(&box_west, &level.lines[4]), 1);
    // A box straddling the line straddles sides: -1.
    let mut box_straddle = box_west;
    box_straddle[BOX_RIGHT] = Fixed(192 * FRACUNIT);
    assert_eq!(box_on_line_side(&box_straddle, &level.lines[4]), -1);
    // Entirely east: p1 = 192 < 128 false, p2 = 128 < 128 false -> both 0.
    let mut box_east = box_west;
    box_east[BOX_LEFT] = Fixed(128 * FRACUNIT);
    box_east[BOX_RIGHT] = Fixed(192 * FRACUNIT);
    assert_eq!(box_on_line_side(&box_east, &level.lines[4]), 0);
}
