//! Behavioural tests for the bounds-checked little-endian reader.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).

use doom_wad::{LeReader, WadError};

#[test]
fn reads_u8_little_endian_values() {
    let mut r = LeReader::new(&[0x12, 0xAB]);
    assert_eq!(r.read_u8(), Ok(0x12));
    assert_eq!(r.read_u8(), Ok(0xAB));
    assert_eq!(
        r.read_u8(),
        Err(WadError::UnexpectedEof {
            offset: 2,
            needed: 1
        })
    );
}

#[test]
fn reads_u16_and_u32_as_little_endian() {
    let mut r = LeReader::new(&[0x34, 0x12, 0x78, 0x56, 0x00, 0x00]);
    assert_eq!(r.read_u16(), Ok(0x1234));
    assert_eq!(r.read_u32(), Ok(0x00005678));
    assert_eq!(
        r.read_u32(),
        Err(WadError::UnexpectedEof {
            offset: 6,
            needed: 4
        })
    );
}

#[test]
fn reads_signed_values_with_two_complement_wrap() {
    // 0xFFFF as i16 is -1; 0xFFFFFFFF as i32 is -1. The original C code
    // relies on this wrap, so the reader must reproduce it.
    let mut r = LeReader::new(&[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
    assert_eq!(r.read_i16(), Ok(-1));
    assert_eq!(r.read_i32(), Ok(-1));
}

#[test]
fn take_returns_exact_slice_and_advances() {
    let buf = [0xAA, 0xBB, 0xCC, 0xDD];
    let mut r = LeReader::new(&buf);
    assert_eq!(r.take(2), Ok(&buf[0..2]));
    assert_eq!(r.take(2), Ok(&buf[2..4]));
    assert_eq!(
        r.take(1),
        Err(WadError::UnexpectedEof {
            offset: 4,
            needed: 1
        })
    );
}

#[test]
fn skip_advances_without_reading() {
    let mut r = LeReader::new(&[0x00, 0x11, 0x22, 0x33]);
    r.skip(3).expect("skip within bounds");
    assert_eq!(r.position(), 3);
    assert_eq!(r.remaining(), 1);
    assert_eq!(
        r.skip(5),
        Err(WadError::UnexpectedEof {
            offset: 3,
            needed: 5
        })
    );
    // A failed skip must not move the position: reads after an error stay
    // deterministic.
    assert_eq!(r.position(), 3);
}

#[test]
fn tracks_position_and_remaining() {
    let mut r = LeReader::new(&[0x00; 5]);
    assert_eq!(r.position(), 0);
    assert_eq!(r.remaining(), 5);
    r.read_u16().expect("u16 within bounds");
    assert_eq!(r.position(), 2);
    assert_eq!(r.remaining(), 3);
}
