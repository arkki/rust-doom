//! Behavioural tests for the audio sink seam (ADR 0001, decision 7).
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! `AudioSink` is the device boundary the mixer writes interleaved
//! stereo i16 into. The null sink discards (headless); the file sink
//! appends little-endian PCM behind a canonical WAV header, so a
//! session can be dumped and played back for offline verification.

use doom_platform::audio::{AudioSink, FileAudioSink, NullAudioSink, WAV_HEADER_BYTES};
use std::fs;

fn temp_path(name: &str) -> String {
    format!("{}/{}", std::env::temp_dir().display(), name)
}

#[test]
fn the_null_sink_discards_everything() {
    let mut sink = NullAudioSink::new(44_100);
    sink.write(&[1, -1, 2, -2]).expect("writes");
    assert_eq!(sink.rate(), 44_100);
}

#[test]
fn the_file_sink_writes_a_wav_with_the_samples() {
    let path = temp_path("doom-sink-test.wav");
    let _ = fs::remove_file(&path);
    {
        let mut sink = FileAudioSink::create(std::path::Path::new(&path), 11_025).expect("creates");
        sink.write(&[100i16, -100, 200]).expect("writes");
        sink.write(&[50i16]).expect("writes");
    }
    let bytes = fs::read(&path).expect("read back");
    assert_eq!(bytes.len(), 44 + 4 * 2, "header + 4 LE samples");
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(&bytes[36..40], b"data");
    // The declared data size and the RIFF length track the samples.
    assert_eq!(
        u32::from_le_bytes(bytes[40..44].try_into().unwrap()),
        8,
        "data bytes"
    );
    let first = i16::from_le_bytes([bytes[44], bytes[45]]);
    assert_eq!(first, 100);
    // The header's sizes are patched when the sink is dropped.
    assert_eq!(
        u32::from_le_bytes(bytes[4..8].try_into().unwrap()),
        (36 + 8) as u32
    );
    let _ = fs::remove_file(&path);
}

#[test]
fn the_wav_header_declares_the_mixer_format() {
    let path = temp_path("doom-sink-header.wav");
    let _ = fs::remove_file(&path);
    {
        let _sink = FileAudioSink::create(std::path::Path::new(&path), 44_100).expect("creates");
    }
    let bytes = fs::read(&path).expect("read back");
    assert_eq!(bytes.len(), WAV_HEADER_BYTES);
    // fmt chunk: PCM (1), stereo (2), 44100 Hz, byte rate 44100*2*2,
    // block align 4, 16 bits.
    assert_eq!(u16::from_le_bytes(bytes[20..22].try_into().unwrap()), 1);
    assert_eq!(u16::from_le_bytes(bytes[22..24].try_into().unwrap()), 2);
    assert_eq!(
        u32::from_le_bytes(bytes[24..28].try_into().unwrap()),
        44_100
    );
    assert_eq!(
        u32::from_le_bytes(bytes[28..32].try_into().unwrap()),
        176_400
    );
    assert_eq!(u16::from_le_bytes(bytes[32..34].try_into().unwrap()), 4);
    assert_eq!(u16::from_le_bytes(bytes[34..36].try_into().unwrap()), 16);
    let _ = fs::remove_file(&path);
}
