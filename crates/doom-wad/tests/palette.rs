//! Behavioural tests for palette and colormap parsing.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).

use doom_wad::{Palette, PaletteSet, WadError};

const RED: (u8, u8, u8) = (255, 0, 0);

#[test]
fn parses_256_indexed_colours_from_one_palette() {
    let mut data = vec![0u8; 768];
    data[0..3].copy_from_slice(&[RED.0, RED.1, RED.2]);
    data[765..768].copy_from_slice(&[10, 20, 30]);

    let palette = Palette::from_bytes(&data).expect("768 bytes is one palette");
    assert_eq!(palette.rgb(0), RED);
    assert_eq!(palette.rgb(255), (10, 20, 30));
    assert_eq!(palette.len(), 256);
}

#[test]
fn palette_needs_exactly_768_bytes() {
    let short = vec![0u8; 767];
    assert_eq!(
        Palette::from_bytes(&short),
        Err(WadError::UnexpectedEof {
            offset: 0,
            needed: 768
        })
    );
    let long = vec![0u8; 769];
    assert!(Palette::from_bytes(&long).is_err());
}

#[test]
fn parses_fourteen_palettes_from_playpal() {
    // A PLAYPAL lump holds 14 palettes (one per light level family).
    let mut data = vec![0u8; 14 * 768];
    // First palette, first colour: red. Second palette, first colour: blue.
    data[0..3].copy_from_slice(&[RED.0, RED.1, RED.2]);
    data[768..771].copy_from_slice(&[0, 0, 255]);

    let set = PaletteSet::from_playpal(&data).expect("valid PLAYPAL");
    assert_eq!(set.len(), 14);
    assert_eq!(set.palette(0).rgb(0), RED);
    assert_eq!(set.palette(1).rgb(0), (0, 0, 255));
}

#[test]
fn playpal_not_multiple_of_768_is_rejected() {
    let data = vec![0u8; 14 * 768 + 5];
    let err = PaletteSet::from_playpal(&data).expect_err("trailing bytes");
    assert_eq!(
        err,
        WadError::TruncatedRecordData {
            record_size: 768,
            data_len: 14 * 768 + 5
        }
    );
}

#[test]
fn parses_colormap_of_34_light_levels() {
    // A COLORMAP lump maps each of 256 palette indices through 34 light
    // levels; level 0 is full brightness.
    let mut data = vec![0u8; 34 * 256];
    // In level 0, index 7 maps to itself; in level 1, index 7 maps to 3.
    data[7] = 7;
    data[256 + 7] = 3;

    let map = doom_wad::Colormap::from_bytes(&data).expect("valid COLORMAP");
    assert_eq!(map.len(), 34);
    assert_eq!(map.lookup(0, 7), 7);
    assert_eq!(map.lookup(1, 7), 3);
}

#[test]
fn colormap_rejects_non_multiples_of_256() {
    // Any whole number of 256-entry levels parses (relaxed limits, ADR 0001
    // decision 1); a partial level cannot.
    let data = vec![0u8; 33 * 256 + 5];
    assert_eq!(
        doom_wad::Colormap::from_bytes(&data),
        Err(WadError::TruncatedRecordData {
            record_size: 256,
            data_len: 33 * 256 + 5
        })
    );
}
