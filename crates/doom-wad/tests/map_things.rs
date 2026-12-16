//! Behavioural tests for map lump parsers.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! Field order and widths follow the vanilla map format; cross-lump index
//! validation happens at level build (doom-core, M2), not here.

use doom_wad::map::{MapThing, parse_things};

#[test]
fn parses_things_field_by_field() {
    // 10-byte records: x i16, y i16, angle u16, type u16, flags u16.
    let data: Vec<u8> = [
        0x40, 0x01, // x = 320
        0x80, 0xFE, // y = -384
        0x5A, 0x00, // angle = 90
        0x01, 0x00, // type = 1 (player start)
        0x07, 0x00, // flags = 7
        0x00, 0x00, // second thing: x = 0
        0x00, 0x00, // y = 0
        0xB4, 0x00, // angle = 180
        0x02, 0x00, // type = 2
        0x03, 0x00, // flags = 3
    ]
    .to_vec();

    let things = parse_things(&data).expect("valid THINGS data");
    assert_eq!(
        things,
        vec![
            MapThing {
                x: 320,
                y: -384,
                angle: 90,
                thing_type: 1,
                flags: 7
            },
            MapThing {
                x: 0,
                y: 0,
                angle: 180,
                thing_type: 2,
                flags: 3
            },
        ]
    );
}

#[test]
fn parses_no_things_from_empty_lump() {
    assert_eq!(parse_things(&[]), Ok(Vec::new()));
}

#[test]
fn rejects_truncated_thing_records() {
    // 23 bytes is not a multiple of 10: the last record is incomplete.
    let data = vec![0u8; 23];
    let err = parse_things(&data).expect_err("truncated data");
    match err {
        WadError::TruncatedRecordData {
            record_size,
            data_len,
        } => {
            assert_eq!(record_size, 10);
            assert_eq!(data_len, 23);
        }
        other => panic!("wrong error: {other:?}"),
    }
    // The message names the record size so the user can see what is off.
    let msg = err.to_string();
    assert!(msg.contains("10"), "message mentions record size: {msg}");
}

use doom_wad::WadError;
