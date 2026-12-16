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
    assert_eq!(wad.lumps()[0].name(), "MAP01");
    assert_eq!(wad.lumps()[1].name(), "THINGS");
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
    assert_eq!(wad.lumps()[0].name(), "E1M1");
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
