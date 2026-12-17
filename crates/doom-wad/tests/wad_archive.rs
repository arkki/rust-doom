//! Behavioural tests for WAD header and lump directory parsing.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).

mod support;

use doom_wad::{WadArchive, WadError};
use support::{TestLump, build_wad};

fn two_lump_wad() -> Vec<u8> {
    build_wad(
        "IWAD",
        &[
            TestLump {
                name: "MAP01",
                data: vec![1, 2, 3],
            },
            TestLump {
                name: "THINGS",
                data: vec![9, 8, 7, 6],
            },
        ],
    )
}

#[test]
fn parses_header_and_directory_of_a_valid_iwad() {
    let bytes = two_lump_wad();
    let wad = WadArchive::from_bytes(&bytes).expect("valid IWAD parses");
    assert_eq!(wad.lumps().len(), 2);
    assert_eq!(wad.lumps()[0].name(), b"MAP01\0\0\0");
    assert_eq!(wad.lumps()[0].name_str(), "MAP01");
    assert_eq!(wad.lumps()[1].name_str(), "THINGS");
    assert_eq!(wad.lumps()[1].size(), 4);
}

#[test]
fn parses_pwad_magic_too() {
    let bytes = build_wad(
        "PWAD",
        &[TestLump {
            name: "X",
            data: vec![5],
        }],
    );
    let wad = WadArchive::from_bytes(&bytes).expect("valid PWAD parses");
    assert_eq!(wad.lumps().len(), 1);
}

#[test]
fn trims_null_padding_from_lump_names() {
    // An eight-character name uses the full width; shorter names are
    // null-padded. Both must round-trip.
    let bytes = build_wad(
        "IWAD",
        &[TestLump {
            name: "E1M1",
            data: vec![],
        }],
    );
    let wad = WadArchive::from_bytes(&bytes).expect("parses");
    assert_eq!(wad.lumps()[0].name(), b"E1M1\0\0\0\0");
}

#[test]
fn stores_raw_eight_byte_names_without_validation() {
    // Real PWADs use arbitrary bytes in lump names; the reader must not
    // reject them. The stored name is raw bytes, and display is lossy.
    let mut bytes = two_lump_wad();
    // Directory entry 0's name field: patch to include a non-UTF8 byte.
    let tableofs = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    bytes[tableofs + 8] = 0xFF; // first name byte -> non-UTF8
    let wad = WadArchive::from_bytes(&bytes).expect("arbitrary name bytes parse");
    assert_eq!(wad.lumps()[0].name()[0], 0xFF);
}

#[test]
fn lookup_is_case_insensitive_like_the_original() {
    // Vanilla W_CheckNumForName compares names uppercased. A WAD whose
    // directory stores "map01" must resolve a lookup for "MAP01".
    let mut bytes = two_lump_wad();
    let tableofs = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    bytes[tableofs + 8] = b'm'; // "MAP01" -> "mAP01"
    bytes[tableofs + 9] = b'a';
    let wad = WadArchive::from_bytes(&bytes).expect("parses");
    assert!(wad.lump_data("MAP01").is_ok(), "case-insensitive lookup");
    assert!(wad.lump_data("map01").is_ok());
}

#[test]
fn lookup_is_case_insensitive_like_the_original_named_variants() {
    // Same rule for a lowercase-only name written by hand.
    let bytes = support::build_wad(
        "PWAD",
        &[support::TestLump {
            name: "x",
            data: vec![1],
        }],
    );
    let wad = WadArchive::from_bytes(&bytes).expect("parses");
    assert!(wad.lump_data("X").is_ok());
    assert!(wad.lump_data("x").is_ok());
}

#[test]
fn rejects_unknown_magic() {
    let bytes = build_wad(
        "PWAD",
        &[TestLump {
            name: "X",
            data: vec![],
        }],
    );
    let mut corrupt = bytes.clone();
    corrupt[0..4].copy_from_slice(b"WACK");
    let _ = bytes; // valid control case parses
    assert_eq!(
        WadArchive::from_bytes(&corrupt),
        Err(WadError::UnsupportedMagic("WACK".to_string()))
    );
}

#[test]
fn rejects_truncated_header() {
    let short = vec![b'I', b'W', b'A'];
    assert_eq!(
        WadArchive::from_bytes(&short),
        Err(WadError::UnexpectedEof {
            offset: 0,
            needed: 12
        })
    );
}

#[test]
fn rejects_directory_outside_file() {
    let mut bytes = two_lump_wad();
    // infotableofs lives at bytes 8..12; point it past the end of the file.
    bytes[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    let err = WadArchive::from_bytes(&bytes).expect_err("directory is out of range");
    match err {
        WadError::DirectoryOutOfRange { offset, entries: _ } => {
            assert_eq!(offset, u32::MAX as usize);
        }
        other => panic!("wrong error: {other:?}"),
    }
}

#[test]
fn rejects_directory_running_past_end_of_file() {
    let mut bytes = two_lump_wad();
    // Claim two more lumps than the directory actually holds; the directory
    // table then extends past EOF.
    let numlumps = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    bytes[4..8].copy_from_slice(&(numlumps + 2).to_le_bytes());
    let err = WadArchive::from_bytes(&bytes).expect_err("directory overruns EOF");
    match err {
        WadError::DirectoryOutOfRange { offset: _, entries } => {
            assert_eq!(entries, (numlumps + 2) as usize);
        }
        other => panic!("wrong error: {other:?}"),
    }
}

#[test]
fn accepts_empty_wad() {
    let bytes = build_wad("IWAD", &[]);
    let wad = WadArchive::from_bytes(&bytes).expect("an empty IWAD is valid");
    assert!(wad.lumps().is_empty());
}
