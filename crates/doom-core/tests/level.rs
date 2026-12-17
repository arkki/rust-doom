//! Behavioural tests for building a `Level` from map lumps.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! Conversions follow Chocolate DOOM `p_setup.c`: vertex coordinates,
//! sector heights, sidedef offsets and seg angle/offset are shifted
//! `<< FRACBITS` into `Fixed`; everything else is stored raw. Cross-lump
//! indices are validated here; malformed or unsupported data is an error,
//! never a panic (including XNOD/ZNOD nodes, which are detected and named).

use doom_core::fixed::{FRACUNIT, Fixed};
use doom_core::level::{LevelError, build_level};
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
        .add_lump("BLOCKMAP", &[0, 0, 0, 0, 1, 0, 1, 0, 8, 0, 0xFF, 0xFF])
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

use doom_wad::WadWriter;
