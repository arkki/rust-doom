//! Behavioural tests for reading lump payloads.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).

mod support;

use doom_wad::{WadArchive, WadError};
use support::{TestLump, build_wad};

fn sample_wad() -> Vec<u8> {
    build_wad(
        "PWAD",
        &[
            TestLump {
                name: "MAP01",
                data: vec![1, 2, 3, 4, 5],
            },
            TestLump {
                name: "PLAYPAL",
                data: vec![0x42; 768],
            },
        ],
    )
}

#[test]
fn reads_lump_payload_by_name() {
    let bytes = sample_wad();
    let wad = WadArchive::from_bytes(&bytes).expect("parses");
    assert_eq!(wad.lump_data("MAP01"), Ok(&bytes[12..17] as &[u8]));
    assert_eq!(wad.lump_data("PLAYPAL"), Ok(&[0x42u8; 768][..]));
}

#[test]
fn missing_lump_is_an_error_naming_the_lump() {
    let bytes = sample_wad();
    let wad = WadArchive::from_bytes(&bytes).expect("parses");
    assert_eq!(
        wad.lump_data("NOPE"),
        Err(WadError::LumpNotFound {
            name: "NOPE".to_string()
        })
    );
    let msg = WadError::LumpNotFound {
        name: "NOPE".to_string(),
    }
    .to_string();
    assert!(msg.contains("NOPE"), "error message must name the lump");
}

#[test]
fn lump_claiming_bytes_outside_the_file_is_an_error() {
    let mut bytes = sample_wad();
    // Corrupt the first directory entry's size so it overruns the file.
    // First entry: offset at 12+5=17 -> directory starts at tableofs; the
    // size field of entry 0 is at tableofs + 4.
    let tableofs = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    bytes[tableofs + 4..tableofs + 8].copy_from_slice(&u32::MAX.to_le_bytes());
    let wad = WadArchive::from_bytes(&bytes).expect("directory itself is in range");
    match wad.lump_data("MAP01") {
        Err(WadError::LumpOutOfRange { name, .. }) => {
            assert_eq!(name, "MAP01");
        }
        other => panic!("wrong result: {other:?}"),
    }
}

#[test]
fn zero_size_lump_is_an_empty_slice() {
    let bytes = build_wad(
        "PWAD",
        &[TestLump {
            name: "EMPTY",
            data: vec![],
        }],
    );
    let wad = WadArchive::from_bytes(&bytes).expect("parses");
    assert_eq!(wad.lump_data("EMPTY"), Ok(&[][..]));
}

#[test]
fn lookup_is_case_sensitive_as_stored() {
    let bytes = sample_wad();
    let wad = WadArchive::from_bytes(&bytes).expect("parses");
    // WAD lump names are stored uppercase; "map01" is not "MAP01".
    assert_eq!(
        wad.lump_data("map01"),
        Err(WadError::LumpNotFound {
            name: "map01".to_string()
        })
    );
}
