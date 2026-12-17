//! Fuzz-style robustness test: mutated WAD bytes must never panic (ADR 0001,
//! decision 14). Deterministic xorshift PRNG, no external crates.

mod support;

use doom_wad::{WadArchive, WadSet, WadWriter};
use support::{TestLump, build_wad};

/// xorshift64* — reproducible across runs and platforms.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn sample_wads() -> Vec<Vec<u8>> {
    vec![
        build_wad("IWAD", &[]),
        build_wad(
            "IWAD",
            &[
                TestLump {
                    name: "MAP01",
                    data: (0..64).collect(),
                },
                TestLump {
                    name: "PLAYPAL",
                    data: vec![7; 768],
                },
            ],
        ),
        build_wad(
            "PWAD",
            &[
                TestLump {
                    name: "MAP01",
                    data: vec![2, 2],
                },
                TestLump {
                    name: "THINGS",
                    data: vec![1],
                },
            ],
        ),
    ]
}

#[test]
fn ten_thousand_mutated_wads_never_panic() {
    let samples = sample_wads();
    let mut rng = Rng(0x2026_1216_35CA_F00D);
    for i in 0..10_000 {
        let mut bytes = samples[rng.below(samples.len())].clone();
        match rng.below(4) {
            0 => {
                // Truncate at a random length.
                let cut = rng.below(bytes.len() + 1);
                bytes.truncate(cut);
            }
            1 => {
                // Flip a random bit anywhere.
                if !bytes.is_empty() {
                    let at = rng.below(bytes.len());
                    bytes[at] ^= 1 << rng.below(8);
                }
            }
            2 => {
                // Corrupt the numlumps header field.
                if bytes.len() >= 8 {
                    bytes[4..8].copy_from_slice(&(rng.next() as u32).to_le_bytes());
                }
            }
            _ => {
                // Corrupt the infotableofs header field.
                if bytes.len() >= 12 {
                    bytes[8..12].copy_from_slice(&(rng.next() as u32).to_le_bytes());
                }
            }
        }
        // The full parse-and-lookup path must run to completion; any result
        // is fine as long as nothing panics and nothing hangs.
        let archive = WadArchive::from_bytes(&bytes);
        if let Ok(a) = archive {
            let _ = a.lump_data("MAP01");
            let _ = a.lump_data("PLAYPAL");
            let set = WadSet::from_archives(vec![a]).expect("set of one valid archive");
            let _ = set.lump_data("THINGS");
        }
        let _ = i; // loop counter kept for a future progress assertion
    }
}

/// A WAD whose lumps hold valid map and resource data, so that
/// lump-payload mutations feed the actual parsers.
fn full_map_wad() -> Vec<u8> {
    let mut things = Vec::new();
    things.extend_from_slice(&[0x40, 0x01, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x07, 0x00]);
    let mut linedefs = Vec::new();
    linedefs.extend_from_slice(&[0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF]);
    let mut sectors = Vec::new();
    sectors.extend_from_slice(&0i16.to_le_bytes());
    sectors.extend_from_slice(&128i16.to_le_bytes());
    sectors.extend_from_slice(b"FLAT1\0\0\0");
    sectors.extend_from_slice(b"FLAT1\0\0\0");
    sectors.extend_from_slice(&160i16.to_le_bytes());
    sectors.extend_from_slice(&0u16.to_le_bytes());
    sectors.extend_from_slice(&0u16.to_le_bytes());
    let mut texture1 = 1u32.to_le_bytes().to_vec();
    texture1.extend_from_slice(&8i32.to_le_bytes());
    texture1.extend_from_slice(b"STARTAN\0");
    texture1.extend_from_slice(&0i32.to_le_bytes());
    texture1.extend_from_slice(&64i16.to_le_bytes());
    texture1.extend_from_slice(&128i16.to_le_bytes());
    texture1.extend_from_slice(&0i16.to_le_bytes());
    texture1.extend_from_slice(&0i16.to_le_bytes());
    // BLOCKMAP: 1x1 grid with an empty block list.
    let mut blockmap = Vec::new();
    blockmap.extend_from_slice(&[0, 0, 0, 0, 1, 0, 1, 0, 8, 0]);
    blockmap.extend_from_slice(&0xFFFFu16.to_le_bytes());
    WadWriter::iwad()
        .add_lump("THINGS", &things)
        .add_lump("LINEDEFS", &linedefs)
        .add_lump("SIDEDEFS", &[0u8; 30])
        .add_lump("VERTEXES", &[0, 0, 0, 1])
        .add_lump("SEGS", &[0u8; 12])
        .add_lump("SSECTORS", &[1, 0, 0, 0])
        .add_lump("NODES", &[0u8; 28])
        .add_lump("SECTORS", &sectors)
        .add_lump("BLOCKMAP", &blockmap)
        .add_lump("PLAYPAL", &vec![0x30u8; 768])
        .add_lump("COLORMAP", &vec![0u8; 34 * 256])
        .add_lump("TEXTURE1", &texture1)
        .finish()
}

#[test]
fn ten_thousand_mutated_lump_payloads_never_panic_in_any_parser() {
    let base = full_map_wad();
    let mut rng = Rng(0x2026_1217_00FE_ED0B);
    for _ in 0..10_000 {
        let mut bytes = base.clone();
        // Corrupt one byte somewhere in the payload area (after the header).
        let at = 12 + rng.below(bytes.len() - 12);
        bytes[at] = (rng.next() & 0xFF) as u8;

        let archive = WadArchive::from_bytes(&bytes);
        if let Ok(a) = archive {
            // Run every parser over whatever lumps still resolve.
            for info in a.lumps() {
                let name = info.name_str();
                if let Ok(data) = a.lump_data(&name) {
                    match name.as_str() {
                        "THINGS" => {
                            let _ = doom_wad::map::parse_things(data);
                        }
                        "LINEDEFS" => {
                            let _ = doom_wad::map::parse_linedefs(data);
                        }
                        "SIDEDEFS" => {
                            let _ = doom_wad::map::parse_sidedefs(data);
                        }
                        "VERTEXES" => {
                            let _ = doom_wad::map::parse_vertexes(data);
                        }
                        "SEGS" => {
                            let _ = doom_wad::map::parse_segs(data);
                        }
                        "SSECTORS" => {
                            let _ = doom_wad::map::parse_ssectors(data);
                        }
                        "NODES" => {
                            let _ = doom_wad::map::parse_nodes(data);
                        }
                        "SECTORS" => {
                            let _ = doom_wad::map::parse_sectors(data);
                        }
                        "BLOCKMAP" => {
                            let _ = doom_wad::map::parse_blockmap(data);
                        }
                        "PLAYPAL" => {
                            let _ = doom_wad::PaletteSet::from_playpal(data);
                        }
                        "COLORMAP" => {
                            let _ = doom_wad::Colormap::from_bytes(data);
                        }
                        "TEXTURE1" | "TEXTURE2" => {
                            let _ = doom_wad::map::parse_textures(data);
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}
