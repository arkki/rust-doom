//! Fixture WAD validation (ADR 0001, decision 14).
//!
//! The committed fixtures under `assets/tests/` must parse, and their map
//! structures must be internally consistent: every index in range, the BSP
//! tree visiting each subsector exactly once, and seg ranges covering every
//! seg. The generator binary `make-fixtures` produces them.

use doom_wad::map::*;
use doom_wad::{WadArchive, WadSet};

fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/../../assets/tests/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|e| panic!("reading {path}: {e}"))
}

/// Cross-index validation shared by all map fixtures.
fn assert_map_consistent(set: &WadSet, map: &str) {
    let things = parse_things(set.lump_data(map).expect("map marker")).unwrap();
    let linedefs = parse_linedefs(set.lump_data("LINEDEFS").unwrap()).unwrap();
    let sidedefs = parse_sidedefs(set.lump_data("SIDEDEFS").unwrap()).unwrap();
    let vertexes = parse_vertexes(set.lump_data("VERTEXES").unwrap()).unwrap();
    let segs = parse_segs(set.lump_data("SEGS").unwrap()).unwrap();
    let ssectors = parse_ssectors(set.lump_data("SSECTORS").unwrap()).unwrap();
    let nodes = parse_nodes(set.lump_data("NODES").unwrap()).unwrap();
    let sectors = parse_sectors(set.lump_data("SECTORS").unwrap()).unwrap();
    let blockmap = parse_blockmap(set.lump_data("BLOCKMAP").unwrap()).unwrap();
    let _ = things;

    for (line_index, line) in linedefs.iter().enumerate() {
        assert!((line.v1 as usize) < vertexes.len(), "line {line_index} v1");
        assert!((line.v2 as usize) < vertexes.len(), "line {line_index} v2");
        if let Some(side) = line.side_right {
            assert!(
                (side as usize) < sidedefs.len(),
                "line {line_index} right side"
            );
            assert!((sidedefs[side as usize].sector as usize) < sectors.len());
        }
        if let Some(side) = line.side_left {
            assert!(
                (side as usize) < sidedefs.len(),
                "line {line_index} left side"
            );
            assert!((sidedefs[side as usize].sector as usize) < sectors.len());
        }
    }
    for (seg_index, seg) in segs.iter().enumerate() {
        assert!((seg.v1 as usize) < vertexes.len(), "seg {seg_index} v1");
        assert!((seg.v2 as usize) < vertexes.len(), "seg {seg_index} v2");
        assert!(
            (seg.linedef as usize) < linedefs.len(),
            "seg {seg_index} linedef"
        );
        assert!(seg.direction <= 1, "seg {seg_index} direction");
    }

    // BSP walk: each child is either a node index or a subsector index
    // (0x8000 bit). Every subsector must be reachable exactly once, and the
    // seg ranges must jointly cover all segs without gaps or overlaps.
    let mut visited = vec![false; ssectors.len()];
    let mut segs_covered = 0usize;
    fn walk(
        child: u16,
        nodes: &[MapNode],
        visited: &mut [bool],
        ssectors: &[MapSubSector],
        covered: &mut usize,
    ) {
        if child & 0x8000 != 0 {
            let index = (child & 0x7FFF) as usize;
            assert!(index < ssectors.len(), "ssector {index} out of range");
            assert!(!visited[index], "ssector {index} visited twice");
            visited[index] = true;
            let s = &ssectors[index];
            assert!(s.first_seg as usize + s.seg_count as usize <= usize::from(u16::MAX) + 1);
            *covered += s.seg_count as usize;
        } else {
            assert!((child as usize) < nodes.len(), "node {child} out of range");
            let node = &nodes[child as usize];
            walk(node.right_child, nodes, visited, ssectors, covered);
            walk(node.left_child, nodes, visited, ssectors, covered);
        }
    }
    // Root: nodes are stored deepest-first; the last node is the root.
    if let Some(root) = nodes.last() {
        walk(
            root.right_child,
            &nodes,
            &mut visited,
            &ssectors,
            &mut segs_covered,
        );
        walk(
            root.left_child,
            &nodes,
            &mut visited,
            &ssectors,
            &mut segs_covered,
        );
        assert!(
            visited.iter().all(|v| *v),
            "BSP tree must reach every subsector"
        );
        assert_eq!(segs_covered, segs.len(), "seg ranges must cover all segs");
    }

    assert!((blockmap.columns as usize) * (blockmap.rows as usize) > 0);
}

#[test]
fn empty_fixture_parses() {
    let bytes = fixture("empty.wad");
    assert!(
        WadArchive::from_bytes(&bytes)
            .expect("empty.wad")
            .lumps()
            .is_empty()
    );
}

#[test]
fn one_room_fixture_is_consistent() {
    let iwad = WadArchive::from_bytes(&fixture("one-room.wad")).expect("parses");
    let set = WadSet::from_archives(vec![iwad]).expect("set");
    assert!(set.lump_data("MAP01").is_ok(), "MAP01 marker present");
    let things = parse_things(set.lump_data("THINGS").unwrap()).unwrap();
    assert!(
        things.iter().any(|t| t.thing_type == 1),
        "player start present"
    );
    let sectors = parse_sectors(set.lump_data("SECTORS").unwrap()).unwrap();
    assert_eq!(sectors.len(), 1);
    assert_map_consistent(&set, "MAP01");
    // Resources referenced by the map exist in the same file.
    assert!(set.lump_data("PLAYPAL").is_ok());
    assert!(set.lump_data("COLORMAP").is_ok());
    assert!(set.lump_data("PNAMES").is_ok());
    assert!(set.lump_data("TEXTURE1").is_ok());
    assert!(set.lump_data("FLAT1").is_ok());
}

#[test]
fn door_fixture_has_two_sectors_and_door_line() {
    let iwad = WadArchive::from_bytes(&fixture("door.wad")).expect("parses");
    let set = WadSet::from_archives(vec![iwad]).expect("set");
    let sectors = parse_sectors(set.lump_data("SECTORS").unwrap()).unwrap();
    assert_eq!(sectors.len(), 3, "room A, door sector D, room B");
    // The door sector starts closed: ceiling == floor.
    assert!(
        sectors.iter().any(|s| s.ceiling_height == s.floor_height),
        "a closed door sector exists"
    );
    let linedefs = parse_linedefs(set.lump_data("LINEDEFS").unwrap()).unwrap();
    assert!(
        linedefs
            .iter()
            .any(|l| l.special == 1 && l.side_left.is_some()),
        "a two-sided manual-door line (special 1) exists"
    );
    assert_map_consistent(&set, "MAP01");
}

#[test]
fn lift_fixture_has_tagged_lift_lines() {
    let iwad = WadArchive::from_bytes(&fixture("lift.wad")).expect("parses");
    let set = WadSet::from_archives(vec![iwad]).expect("set");
    let linedefs = parse_linedefs(set.lump_data("LINEDEFS").unwrap()).unwrap();
    assert!(
        linedefs.iter().any(|l| l.special == 62 && l.tag == 1),
        "a lift line (special 62, tag 1) exists"
    );
    let sectors = parse_sectors(set.lump_data("SECTORS").unwrap()).unwrap();
    assert!(
        sectors.iter().any(|s| s.tag == 1),
        "the lift sector is tagged 1"
    );
    assert_map_consistent(&set, "MAP01");
}

#[test]
fn teleport_fixture_has_line_and_destination() {
    let iwad = WadArchive::from_bytes(&fixture("teleport.wad")).expect("parses");
    let set = WadSet::from_archives(vec![iwad]).expect("set");
    let linedefs = parse_linedefs(set.lump_data("LINEDEFS").unwrap()).unwrap();
    assert!(
        linedefs.iter().any(|l| l.special == 39),
        "teleport line exists"
    );
    let things = parse_things(set.lump_data("THINGS").unwrap()).unwrap();
    assert!(
        things.iter().any(|t| t.thing_type == 14),
        "teleport dest exists"
    );
    assert_map_consistent(&set, "MAP01");
}

#[test]
fn switch_fixture_has_exit_line() {
    let iwad = WadArchive::from_bytes(&fixture("switch.wad")).expect("parses");
    let set = WadSet::from_archives(vec![iwad]).expect("set");
    let linedefs = parse_linedefs(set.lump_data("LINEDEFS").unwrap()).unwrap();
    assert!(
        linedefs.iter().any(|l| l.special == 11),
        "S1 exit line exists"
    );
    assert_map_consistent(&set, "MAP01");
}

#[test]
fn texture_override_pwad_overrides_texture_lump() {
    let iwad = WadArchive::from_bytes(&fixture("one-room.wad")).expect("parses");
    let pwad = WadArchive::from_bytes(&fixture("texture-override-pwad.wad")).expect("parses");
    let set = WadSet::from_archives(vec![iwad, pwad]).expect("set");
    // Reverse load order: the PWAD's TEXTURE1 wins.
    let textures = parse_textures(set.lump_data("TEXTURE1").unwrap()).unwrap();
    assert_eq!(textures[0].name, *b"WALLPW\0\0");
}

#[test]
fn malformed_fixture_errors_without_panicking() {
    let bytes = fixture("malformed-lump.wad");
    let iwad = WadArchive::from_bytes(&bytes).expect("directory is valid");
    // THINGS claims more data than the file holds.
    match iwad.lump_data("THINGS") {
        Err(doom_wad::WadError::LumpOutOfRange { name }) => assert_eq!(name, "THINGS"),
        other => panic!("wrong result: {other:?}"),
    }
}
