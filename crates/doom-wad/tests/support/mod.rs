//! Test support: build small WAD byte blobs programmatically.
//!
//! No id-Software content: these are synthetic WADs for testing only
//! (ADR 0001, decision 12).

/// One lump to place in a synthetic WAD.
pub struct TestLump {
    pub name: &'static str,
    pub data: Vec<u8>,
}

/// Assembles header, lump data and directory into WAD bytes.
pub fn build_wad(magic: &str, lumps: &[TestLump]) -> Vec<u8> {
    assert_eq!(magic.len(), 4);
    let mut out = Vec::new();
    out.extend_from_slice(magic.as_bytes()); // 0..4
    out.extend_from_slice(&(lumps.len() as u32).to_le_bytes()); // 4..8
    let tableofs_placeholder = out.len();
    out.extend_from_slice(&0u32.to_le_bytes()); // 8..12 patched below

    let mut offsets = Vec::with_capacity(lumps.len());
    for lump in lumps {
        offsets.push(out.len() as u32);
        out.extend_from_slice(&lump.data);
    }
    let tableofs = out.len() as u32;
    out[tableofs_placeholder..tableofs_placeholder + 4].copy_from_slice(&tableofs.to_le_bytes());

    for (lump, &offset) in lumps.iter().zip(&offsets) {
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&(lump.data.len() as u32).to_le_bytes());
        let mut name = [0u8; 8];
        for (i, b) in lump.name.bytes().enumerate() {
            name[i] = b.to_ascii_uppercase();
        }
        out.extend_from_slice(&name);
    }
    out
}
