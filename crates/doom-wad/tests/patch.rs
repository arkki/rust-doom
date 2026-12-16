//! Behavioural tests for patch (patch_t) decoding.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).

use doom_wad::WadError;
use doom_wad::{PatchRun, parse_patch};

/// Builds patch bytes: header (width, height, leftoffset, topoffset),
/// `width` column offsets, then columns of (topdelta, length, pixels...)
/// runs terminated by 0xFF.
fn patch_bytes(runs: &[&[(u8, &[u8])]]) -> Vec<u8> {
    let width = runs.len() as i16;
    let mut data = Vec::new();
    data.extend_from_slice(&width.to_le_bytes());
    data.extend_from_slice(&2i16.to_le_bytes()); // height
    data.extend_from_slice(&0i16.to_le_bytes()); // leftoffset
    data.extend_from_slice(&0i16.to_le_bytes()); // topoffset
    let table_end = 8 + width as usize * 4;
    let mut offsets = Vec::new();
    let mut pos = table_end as i32;
    for column in runs {
        offsets.push(pos);
        for &(_, pixels) in *column {
            pos += 2 + pixels.len() as i32;
        }
        pos += 1; // terminator
    }
    for offset in &offsets {
        data.extend_from_slice(&offset.to_le_bytes());
    }
    for column in runs {
        for &(topdelta, pixels) in *column {
            data.push(topdelta);
            data.push(pixels.len() as u8);
            data.extend_from_slice(pixels);
        }
        data.push(0xFF);
    }
    data
}

#[test]
fn decodes_columns_into_runs() {
    let data = patch_bytes(&[
        // Column 0: two rows of opaque pixels from the top.
        &[(0u8, &[0xAA, 0xBB])],
        // Column 1: one transparent row, then an opaque pixel.
        &[(1u8, &[0xCC])],
        // Column 2: fully transparent.
        &[],
    ]);
    let patch = parse_patch(&data).expect("valid patch");
    assert_eq!(patch.width, 3);
    assert_eq!(patch.height, 2);
    assert_eq!(patch.left_offset, 0);
    assert_eq!(patch.top_offset, 0);
    assert_eq!(
        patch.columns,
        vec![
            vec![PatchRun {
                top_delta: 0,
                pixels: vec![0xAA, 0xBB]
            }],
            vec![PatchRun {
                top_delta: 1,
                pixels: vec![0xCC]
            }],
            vec![],
        ]
    );
}

#[test]
fn column_offset_outside_patch_is_rejected() {
    let mut data = patch_bytes(&[&[(0u8, &[0xAA])]]);
    // First column offset at bytes 8..12; point it past the data.
    data[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    match parse_patch(&data) {
        Err(WadError::PatchColumnOutOfRange { column, .. }) => assert_eq!(column, 0),
        other => panic!("wrong result: {other:?}"),
    }
}

#[test]
fn unterminated_column_is_rejected() {
    let mut data = patch_bytes(&[&[(0u8, &[0xAA, 0xBB])]]);
    // Replace the 0xFF terminator (last byte) with another run header whose
    // pixels then run past the end of the patch.
    let last = data.len() - 1;
    data[last] = 0;
    data.push(4); // claims 4 pixels, none present
    match parse_patch(&data) {
        Err(WadError::UnexpectedEof { .. }) => {}
        other => panic!("wrong result: {other:?}"),
    }
}

#[test]
fn zero_width_or_height_is_rejected() {
    // Zero width with positive height.
    let mut data = patch_bytes(&[]);
    data[0..2].copy_from_slice(&0i16.to_le_bytes());
    match parse_patch(&data) {
        Err(WadError::InvalidPatchDimensions {
            width: 0,
            height: 2,
        }) => {}
        other => panic!("wrong result: {other:?}"),
    }
    // Positive width (two empty columns) with negative height.
    let mut data = patch_bytes(&[&[], &[]]);
    data[2..4].copy_from_slice(&(-1i16).to_le_bytes());
    match parse_patch(&data) {
        Err(WadError::InvalidPatchDimensions {
            width: 2,
            height: -1,
        }) => {}
        other => panic!("wrong result: {other:?}"),
    }
}

#[test]
fn truncated_header_is_rejected() {
    let data = vec![0u8; 7];
    assert_eq!(
        parse_patch(&data),
        Err(WadError::UnexpectedEof {
            offset: 0,
            needed: 8
        })
    );
}
