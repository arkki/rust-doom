//! Behavioural tests for LINEDEFS and SIDEDEFS parsers.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).

use doom_wad::WadError;
use doom_wad::map::{MapLineDef, MapSideDef, parse_linedefs, parse_sidedefs};

#[test]
fn parses_linedefs_field_by_field() {
    // 14-byte records: v1 u16, v2 u16, flags u16, special u16, tag u16,
    // sidenum: [u16; 2] (0xFFFF means "no sidedef").
    let data: Vec<u8> = [
        0x00, 0x00, 0x01, 0x00, // v1 = 0, v2 = 1
        0x01, 0x00, // flags = 1 (blocks players)
        0x00, 0x00, // special = 0
        0x00, 0x00, // tag = 0
        0x00, 0x00, // right sidedef = 0
        0xFF, 0xFF, // left sidedef = none
    ]
    .to_vec();
    assert_eq!(
        parse_linedefs(&data),
        Ok(vec![MapLineDef {
            v1: 0,
            v2: 1,
            flags: 1,
            special: 0,
            tag: 0,
            side_right: Some(0),
            side_left: None,
        }])
    );
}

#[test]
fn linedefs_reject_truncated_records() {
    let data = vec![0u8; 27]; // not a multiple of 14
    let err = parse_linedefs(&data).expect_err("truncated");
    assert_eq!(
        err,
        WadError::TruncatedRecordData {
            record_size: 14,
            data_len: 27
        }
    );
}

#[test]
fn parses_sidedefs_with_texture_names() {
    // 30-byte records: xoff i16, yoff i16, upper [u8;8], lower [u8;8],
    // middle [u8;8], sector u16.
    let mut data = Vec::new();
    data.extend_from_slice(&(-8i16).to_le_bytes()); // xoff
    data.extend_from_slice(&(0i16).to_le_bytes()); // yoff
    data.extend_from_slice(b"STARTAN\0"); // upper, null-padded to 8
    data.extend_from_slice(&[0u8; 8]); // lower: none
    data.extend_from_slice(b"STARTAN\0"); // middle
    data.extend_from_slice(&2u16.to_le_bytes()); // sector

    assert_eq!(
        parse_sidedefs(&data),
        Ok(vec![MapSideDef {
            x_offset: -8,
            y_offset: 0,
            upper_texture: *b"STARTAN\0",
            lower_texture: *b"\0\0\0\0\0\0\0\0",
            middle_texture: *b"STARTAN\0",
            sector: 2,
        }])
    );
}

#[test]
fn sidedefs_reject_truncated_records() {
    let data = vec![0u8; 29]; // one byte short of a 30-byte record
    let err = parse_sidedefs(&data).expect_err("truncated");
    assert_eq!(
        err,
        WadError::TruncatedRecordData {
            record_size: 30,
            data_len: 29
        }
    );
}

#[test]
fn parses_empty_linedefs_and_sidedefs() {
    assert_eq!(parse_linedefs(&[]), Ok(Vec::new()));
    assert_eq!(parse_sidedefs(&[]), Ok(Vec::new()));
}
