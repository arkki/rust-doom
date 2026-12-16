//! Behavioural tests for multi-WAD lookup.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! ADR 0001 decision 6: lumps are looked up in reverse load order, so later
//! files override earlier ones.

mod support;

use doom_wad::{WadArchive, WadError, WadSet};
use support::{TestLump, build_wad};

fn iwad() -> WadArchive {
    let bytes = build_wad(
        "IWAD",
        &[
            TestLump {
                name: "PLAYPAL",
                data: vec![0xAA; 768],
            },
            TestLump {
                name: "MAP01",
                data: vec![1, 1, 1, 1],
            },
        ],
    );
    WadArchive::from_bytes(&bytes).expect("IWAD parses")
}

fn pwad_override() -> WadArchive {
    let bytes = build_wad(
        "PWAD",
        &[
            TestLump {
                name: "MAP01",
                data: vec![2, 2],
            },
            TestLump {
                name: "NEWTXT",
                data: vec![0x77],
            },
        ],
    );
    WadArchive::from_bytes(&bytes).expect("PWAD parses")
}

#[test]
fn later_files_override_earlier_lumps() {
    let set = WadSet::from_archives(vec![iwad(), pwad_override()]).expect("set builds");
    assert_eq!(set.lump_data("MAP01"), Ok(&[2u8, 2][..]));
    assert_eq!(set.lump_data("PLAYPAL"), Ok(&[0xAAu8; 768][..]));
    assert_eq!(set.lump_data("NEWTXT"), Ok(&[0x77u8][..]));
}

#[test]
fn lookup_order_goes_from_last_file_to_first() {
    let middle = {
        let bytes = build_wad(
            "PWAD",
            &[TestLump {
                name: "MAP01",
                data: vec![3],
            }],
        );
        WadArchive::from_bytes(&bytes).expect("parses")
    };
    let set = WadSet::from_archives(vec![iwad(), middle, pwad_override()]).expect("set builds");
    // pwad_override is last: its MAP01 wins over middle's and the IWAD's.
    assert_eq!(set.lump_data("MAP01"), Ok(&[2u8, 2][..]));
}

#[test]
fn missing_lump_still_errors_with_the_name() {
    let set = WadSet::from_archives(vec![iwad()]).expect("set builds");
    assert_eq!(
        set.lump_data("DOESNOTEXIST"),
        Err(WadError::LumpNotFound {
            name: "DOESNOTEXIST".to_string()
        })
    );
}

#[test]
fn an_empty_set_builds_and_yields_nothing() {
    let set = WadSet::from_archives(Vec::new()).expect("empty set is valid");
    assert_eq!(
        set.lump_data("MAP01"),
        Err(WadError::LumpNotFound {
            name: "MAP01".to_string()
        })
    );
}
