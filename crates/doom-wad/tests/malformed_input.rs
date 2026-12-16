//! Fuzz-style robustness test: mutated WAD bytes must never panic (ADR 0001,
//! decision 14). Deterministic xorshift PRNG, no external crates.

mod support;

use doom_wad::{WadArchive, WadSet};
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
