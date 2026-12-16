//! Behavioural tests for VERTEXES, SEGS, SSECTORS, NODES and SECTORS parsers.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).

use doom_wad::WadError;
use doom_wad::map::{
    MapNode, MapSector, MapSeg, MapSubSector, MapVertex, parse_nodes, parse_sectors, parse_segs,
    parse_ssectors, parse_vertexes,
};

#[test]
fn parses_vertexes() {
    // 4-byte records: x i16, y i16.
    let data: Vec<u8> = [
        0x40, 0x01, 0x80, 0xFE, // (320, -384)
        0x00, 0x00, 0x00, 0x00, // (0, 0)
    ]
    .to_vec();
    assert_eq!(
        parse_vertexes(&data),
        Ok(vec![
            MapVertex { x: 320, y: -384 },
            MapVertex { x: 0, y: 0 }
        ])
    );
}

#[test]
fn vertexes_reject_truncated_records() {
    let data = vec![0u8; 6];
    assert_eq!(
        parse_vertexes(&data),
        Err(WadError::TruncatedRecordData {
            record_size: 4,
            data_len: 6
        })
    );
}

#[test]
fn parses_segs() {
    // 12-byte records: v1 u16, v2 u16, angle u16, linedef u16,
    // direction u16, offset u16.
    let data: Vec<u8> = [
        0x00, 0x00, 0x01, 0x00, // v1 = 0, v2 = 1
        0x00, 0x40, // angle = 16384 (quarter turn in binary angle units)
        0x03, 0x00, // linedef = 3
        0x01, 0x00, // direction = 1 (back side)
        0x40, 0x00, // offset = 64
    ]
    .to_vec();
    assert_eq!(
        parse_segs(&data),
        Ok(vec![MapSeg {
            v1: 0,
            v2: 1,
            angle: 16384,
            linedef: 3,
            direction: 1,
            offset: 64,
        }])
    );
}

#[test]
fn parses_ssectors() {
    // 4-byte records: seg_count u16, first_seg u16.
    let data: Vec<u8> = [0x04, 0x00, 0x00, 0x00].to_vec();
    assert_eq!(
        parse_ssectors(&data),
        Ok(vec![MapSubSector {
            seg_count: 4,
            first_seg: 0
        }])
    );
}

#[test]
fn parses_nodes_with_bounding_boxes_and_children() {
    // 28-byte records: x i16, y i16, dx i16, dy i16,
    // bbox [i16;4] x2, children [u16;2].
    let mut data = Vec::new();
    data.extend_from_slice(&128i16.to_le_bytes()); // partition x
    data.extend_from_slice(&0i16.to_le_bytes()); // partition y
    data.extend_from_slice(&0i16.to_le_bytes()); // delta x
    data.extend_from_slice(&(-256i16).to_le_bytes()); // delta y
    for box_i in 0..2 {
        // Right and left subtree bounding boxes.
        for v in [0i16, 512, 256, -512] {
            data.extend_from_slice(&((v + box_i).to_le_bytes()));
        }
    }
    data.extend_from_slice(&0x0000u16.to_le_bytes()); // right child: ssector 0
    data.extend_from_slice(&0x8001u16.to_le_bytes()); // left child: node 1

    assert_eq!(
        parse_nodes(&data),
        Ok(vec![MapNode {
            x: 128,
            y: 0,
            delta_x: 0,
            delta_y: -256,
            right_bbox: [0, 512, 256, -512],
            left_bbox: [1, 513, 257, -511],
            right_child: 0x0000,
            left_child: 0x8001,
        }])
    );
}

#[test]
fn nodes_reject_truncated_records() {
    let data = vec![0u8; 29];
    assert_eq!(
        parse_nodes(&data),
        Err(WadError::TruncatedRecordData {
            record_size: 28,
            data_len: 29
        })
    );
}

#[test]
fn parses_sectors_with_flat_and_texture_names() {
    // 26-byte records: floor_height i16, ceiling_height i16,
    // floor_pic [u8;8], ceiling_pic [u8;8], light_level i16,
    // special u16, tag u16.
    let mut data = Vec::new();
    data.extend_from_slice(&0i16.to_le_bytes()); // floor height
    data.extend_from_slice(&128i16.to_le_bytes()); // ceiling height
    data.extend_from_slice(b"FLOOR4_8"); // floor flat name
    data.extend_from_slice(b"FLAT1\0\0\0"); // ceiling flat name
    data.extend_from_slice(&160i16.to_le_bytes()); // light level
    data.extend_from_slice(&15u16.to_le_bytes()); // special
    data.extend_from_slice(&7u16.to_le_bytes()); // tag

    assert_eq!(
        parse_sectors(&data),
        Ok(vec![MapSector {
            floor_height: 0,
            ceiling_height: 128,
            floor_flat: *b"FLOOR4_8",
            ceiling_flat: *b"FLAT1\0\0\0",
            light_level: 160,
            special: 15,
            tag: 7,
        }])
    );
}

#[test]
fn sectors_reject_truncated_records() {
    let data = vec![0u8; 27];
    assert_eq!(
        parse_sectors(&data),
        Err(WadError::TruncatedRecordData {
            record_size: 26,
            data_len: 27
        })
    );
}
