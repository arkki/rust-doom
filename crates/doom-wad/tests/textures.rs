//! Behavioural tests for PNAMES and TEXTURE1/TEXTURE2 parsing.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).

use doom_wad::WadError;
use doom_wad::map::{TextureDef, parse_pnames, parse_textures};

fn pnames(names: &[&str]) -> Vec<u8> {
    let mut out = (names.len() as u32).to_le_bytes().to_vec();
    for name in names {
        let mut bytes = [0u8; 8];
        for (i, b) in name.bytes().enumerate() {
            bytes[i] = b.to_ascii_uppercase();
        }
        out.extend_from_slice(&bytes);
    }
    out
}

fn texture_def(name: &str, width: i16, height: i16, patches: &[(i16, i16, u16)]) -> (i32, Vec<u8>) {
    let mut def = Vec::new();
    let mut name_bytes = [0u8; 8];
    for (i, b) in name.bytes().enumerate() {
        name_bytes[i] = b.to_ascii_uppercase();
    }
    def.extend_from_slice(&name_bytes);
    def.extend_from_slice(&0i32.to_le_bytes()); // masked
    def.extend_from_slice(&width.to_le_bytes());
    def.extend_from_slice(&height.to_le_bytes());
    def.extend_from_slice(&0i16.to_le_bytes()); // columndirectory (unused)
    def.extend_from_slice(&(patches.len() as i16).to_le_bytes());
    for &(x, y, patch) in patches {
        def.extend_from_slice(&x.to_le_bytes());
        def.extend_from_slice(&y.to_le_bytes());
        def.extend_from_slice(&patch.to_le_bytes());
        def.extend_from_slice(&0u16.to_le_bytes()); // stepdir (unused)
        def.extend_from_slice(&0u16.to_le_bytes()); // colormap
    }
    (0i32, def)
}

#[test]
fn parses_pnames_list() {
    let data = pnames(&["WALL00", "SW1STARG"]);
    let names = parse_pnames(&data).expect("valid PNAMES");
    assert_eq!(names.len(), 2);
    assert_eq!(names[0], *b"WALL00\0\0");
    assert_eq!(names[1], *b"SW1STARG");
}

#[test]
fn pnames_truncated_name_is_rejected() {
    let mut data = pnames(&["ONE", "TWO"]);
    data.pop(); // chop the last byte of the second name
    let err = parse_pnames(&data).expect_err("truncated");
    match err {
        WadError::UnexpectedEof { offset, needed } => {
            assert!(offset >= 8);
            assert_eq!(needed, 8);
        }
        other => panic!("wrong error: {other:?}"),
    }
}

#[test]
fn parses_texture_definitions_with_patch_references() {
    let (_off0, def0) = texture_def("WALL00", 64, 128, &[(0, 0, 3), (32, 16, 7)]);
    let def1 = texture_def("TINY", 8, 8, &[(0, 0, 0)]).1;
    // Layout: count (4) + offset table (2 * 4) + def0 + def1.
    let off0 = 12i32;
    let off1 = off0 + def0.len() as i32;

    let mut data = 2u32.to_le_bytes().to_vec();
    data.extend_from_slice(&off0.to_le_bytes());
    data.extend_from_slice(&off1.to_le_bytes());
    data.extend_from_slice(&def0);
    data.extend_from_slice(&def1);

    let textures = parse_textures(&data).expect("valid TEXTURE1");
    assert_eq!(
        textures,
        vec![
            TextureDef {
                name: *b"WALL00\0\0",
                masked: false,
                width: 64,
                height: 128,
                patches: vec![
                    doom_wad::map::TexturePatch {
                        origin_x: 0,
                        origin_y: 0,
                        patch: 3,
                        step_dir: 0,
                        colormap: 0,
                    },
                    doom_wad::map::TexturePatch {
                        origin_x: 32,
                        origin_y: 16,
                        patch: 7,
                        step_dir: 0,
                        colormap: 0,
                    },
                ],
            },
            TextureDef {
                name: *b"TINY\0\0\0\0",
                masked: false,
                width: 8,
                height: 8,
                patches: vec![doom_wad::map::TexturePatch {
                    origin_x: 0,
                    origin_y: 0,
                    patch: 0,
                    step_dir: 0,
                    colormap: 0,
                }],
            },
        ]
    );
}

#[test]
fn texture_offset_outside_lump_is_rejected() {
    let (off, def) = texture_def("WALL00", 64, 128, &[]);
    let mut data = 1u32.to_le_bytes().to_vec();
    data.extend_from_slice(&u32::MAX.to_le_bytes()); // bogus offset
    let _ = (off, def);
    match parse_textures(&data) {
        Err(WadError::TextureOffsetOutOfRange { index, .. }) => assert_eq!(index, 0),
        other => panic!("wrong result: {other:?}"),
    }
}

#[test]
fn empty_texture_directory_is_valid() {
    let data = 0u32.to_le_bytes().to_vec();
    assert_eq!(parse_textures(&data), Ok(Vec::new()));
}

#[test]
fn texture_definitions_reject_truncated_patches() {
    let (_off, mut def) = texture_def("WALL00", 64, 128, &[(0, 0, 3)]);
    // Drop the last two bytes (half of the colormap field of the patch).
    def.truncate(def.len() - 2);
    let mut data = 1u32.to_le_bytes().to_vec();
    data.extend_from_slice(&8i32.to_le_bytes()); // definition starts after count + one-table entry
    data.extend_from_slice(&def);
    let err = parse_textures(&data).expect_err("truncated patch record");
    assert!(matches!(err, WadError::UnexpectedEof { .. }), "{err:?}");
}
