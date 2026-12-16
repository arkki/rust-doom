//! Behavioural tests for WAD writing (the fixture generator's base).
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).

use doom_wad::{WadArchive, WadWriter};

#[test]
fn round_trips_lumps_through_the_reader() {
    let bytes = WadWriter::iwad()
        .add_lump("MAP01", b"")
        .add_lump("THINGS", &[1, 2, 3])
        .add_lump("SECTORS", &[9; 26])
        .finish();
    let wad = WadArchive::from_bytes(&bytes).expect("written WAD parses");
    assert_eq!(wad.lumps().len(), 3);
    assert_eq!(wad.lumps()[0].name(), "MAP01");
    assert_eq!(wad.lump_data("THINGS"), Ok(&[1u8, 2, 3][..]));
    assert_eq!(wad.lump_data("SECTORS"), Ok(&[9u8; 26][..]));
    assert_eq!(wad.lumps()[0].offset() as usize, 12); // data starts after header
}

#[test]
fn truncates_names_longer_than_eight_bytes() {
    let bytes = WadWriter::pwad()
        .add_lump("VERYLONGLUMPNAME", &[7])
        .finish();
    let wad = WadArchive::from_bytes(&bytes).expect("parses");
    assert_eq!(wad.lumps()[0].name(), "VERYLONG");
}

#[test]
fn pads_short_names_with_nulls() {
    let bytes = WadWriter::pwad().add_lump("X", &[]).finish();
    let wad = WadArchive::from_bytes(&bytes).expect("parses");
    assert_eq!(wad.lumps()[0].name(), "X");
}

#[test]
fn writes_empty_wad() {
    let bytes = WadWriter::iwad().finish();
    let wad = WadArchive::from_bytes(&bytes).expect("parses");
    assert!(wad.lumps().is_empty());
}
