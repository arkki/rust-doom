//! Behavioural tests for the SFX device side (i_sdlsound port).
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! The PC-sound lump: bytes 0-1 are the format tag 3, rate is the LE
//! u16 at 2, the declared length the LE u32 at 4 (counting from
//! offset 8, so the lump is `declared + 8` bytes), samples start at
//! offset 24 and are unsigned 8-bit. The vanilla expansion maps each
//! byte `d` to `i16(d | d << 8 − 32768)` and nearest-neighbour
//! resamples by `expand_ratio = (length << 8) / expanded_length`.
//! The mixer sums sources with per-channel gains (0..=256, i.e. 8.8)
//! into interleaved stereo, clamping at the i16 bounds.

use doom_platform::sfx::{MIXER_FREQ, SfxLump, SfxSource, mix};

fn lump(rate: u16, samples: &[u8]) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(&[3, 0]); // format tag
    data.extend_from_slice(&rate.to_le_bytes());
    let declared = samples.len() as u32 + 32;
    data.extend_from_slice(&declared.to_le_bytes());
    // 16 bytes of padding before the samples and 16 after (the
    // declared length counts from offset 8).
    data.extend_from_slice(&[0; 16]);
    data.extend_from_slice(samples);
    data.extend_from_slice(&[0; 16]);
    data
}

/// Twenty samples so the declared length clears vanilla's `<= 48`
/// rejection.
const MANY: [u8; 20] = [
    0, 128, 255, 128, 0, 128, 255, 128, 0, 128, 255, 128, 0, 128, 255, 128, 0, 128, 255, 128,
];

#[test]
fn parses_rate_and_signed_samples() {
    let sfx = SfxLump::from_lump(&lump(11_025, &MANY)).expect("parses");
    assert_eq!(sfx.rate, 11_025);
    assert_eq!(sfx.samples.len(), 20);
    // The vanilla conversion: d | d<<8 − 32768.
    assert_eq!(sfx.samples[0], -32_768);
    assert_eq!(sfx.samples[1], 128, "the centre byte sits at 128");
    assert_eq!(sfx.samples[2], 32_767);
}

#[test]
fn rejects_bad_format_and_bad_lengths() {
    let mut data = lump(11_025, &[128; 100]);
    data[0] = 5;
    assert!(SfxLump::from_lump(&data).is_err(), "bad format tag");
    // Declared length beyond the lump.
    let mut data = lump(11_025, &[128; 100]);
    data[4] = 0xFF;
    data[5] = 0xFF;
    data[6] = 0xFF;
    data[7] = 0xFF;
    assert!(SfxLump::from_lump(&data).is_err(), "declared too large");
    // Chocolate rejects lumps whose declared length is <= 48.
    let data = lump(11_025, &[128; 10]);
    assert!(SfxLump::from_lump(&data).is_err(), "declared <= 48");
}

#[test]
fn expand_at_the_mixer_rate_is_the_identity_mapping() {
    let sfx = SfxLump::from_lump(&lump(11_025, &MANY)).expect("parses");
    let expanded = sfx.expand(11_025);
    assert_eq!(expanded, sfx.samples, "same rate: no resample");
}

#[test]
fn expand_doubles_when_the_mixer_rate_doubles() {
    // 24 samples at 5512 Hz → 48 at 11025 Hz.
    let samples: Vec<u8> = [0u8, 255, 128].iter().copied().cycle().take(24).collect();
    let sfx = SfxLump::from_lump(&lump(5_512, &samples)).expect("parses");
    let expanded = sfx.expand(11_025);
    assert_eq!(expanded.len(), sfx.samples.len() * 2, "2:1 expansion");
    // Nearest-neighbour picks: with ratio = (length << 8)/expanded,
    // src = (i * ratio) >> 8 steps every two outputs.
    assert_eq!(expanded[0], sfx.samples[0]);
    assert_eq!(expanded[2], sfx.samples[1]);
    assert_eq!(expanded[4], sfx.samples[2]);
}

#[test]
fn mix_sums_sources_with_gains_and_clamps() {
    let sources = vec![
        SfxSource {
            samples: vec![10_000i16; 4],
            position: 0,
            left_gain: 256,
            right_gain: 128,
        },
        SfxSource {
            samples: vec![20_000i16; 4],
            position: 0,
            left_gain: 256,
            right_gain: 256,
        },
    ];
    let mut dest = vec![0i16; 8];
    mix(&sources, &mut dest);
    // Left: 10000*1 + 20000*1 = 30000. Right: 10000*0.5 + 20000*1 = 25000.
    assert_eq!(dest[0], 30_000);
    assert_eq!(dest[1], 25_000);
    // Clamping: two full-gain sources saturate.
    let sources = vec![
        SfxSource {
            samples: vec![30_000i16; 2],
            position: 0,
            left_gain: 256,
            right_gain: 256,
        },
        SfxSource {
            samples: vec![20_000i16; 2],
            position: 0,
            left_gain: 256,
            right_gain: 256,
        },
    ];
    let mut dest = vec![0i16; 4];
    mix(&sources, &mut dest);
    assert_eq!(dest[0], i16::MAX, "saturated");
    // Zero gains leave the destination untouched.
    let sources = vec![SfxSource {
        samples: vec![30_000i16; 2],
        position: 0,
        left_gain: 0,
        right_gain: 0,
    }];
    let mut dest = vec![7i16; 4];
    mix(&sources, &mut dest);
    assert_eq!(dest[0], 7, "the destination is untouched by silent sources");
}

#[test]
fn mix_advances_from_the_source_position() {
    // A source starting at frame 2: the first two frames stay clear.
    let sources = vec![SfxSource {
        samples: vec![1_000i16; 2],
        position: 2,
        left_gain: 256,
        right_gain: 256,
    }];
    let mut dest = vec![0i16; 8];
    mix(&sources, &mut dest);
    assert_eq!(dest[0], 0);
    assert_eq!(dest[3], 0);
    assert_eq!(dest[4], 1_000, "frame 2 left");
    assert_eq!(dest[5], 1_000, "frame 2 right");
    assert_eq!(dest[6], 1_000, "frame 3 left");
    assert_eq!(dest[7], 1_000);
}

#[test]
fn the_mixer_rate_is_the_chocolate_default() {
    // Chocolate DOOM's default mixer frequency.
    assert_eq!(MIXER_FREQ, 44_100);
}
