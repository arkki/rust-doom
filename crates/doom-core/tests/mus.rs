//! Behavioural tests for the MUS sequencer (mus2mid reading reference).
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! The score starts at `scorestart`; each descriptor byte is channel
//! (bits 0-3) + event type (bits 4-6): release (0x00), press (0x10,
//! with a fresh volume byte when the key has bit 0x80), pitch wheel
//! (0x20, wheel = key*64), system controller (0x30, numbers 10..=14
//! only), change controller (0x40, number 0 = patch change, 1..=9
//! valued), and score end (0x60, which emits nothing). A descriptor
//! with bit 0x80 is the last event in its time slice and is followed
//! by a 7-bit delay (high bit set = more bytes) that applies to the
//! following event; events without the bit share the same slice.

use doom_core::mus::{MusEvent, parse_mus};

fn header(scorestart: u16) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(b"MUS\x1a");
    data.extend_from_slice(&0u16.to_le_bytes()); // scorelength (unused here)
    data.extend_from_slice(&scorestart.to_le_bytes());
    data.extend_from_slice(&16u16.to_le_bytes()); // primary channels
    data.extend_from_slice(&0u16.to_le_bytes()); // secondary
    data.extend_from_slice(&0u16.to_le_bytes()); // instruments
    data
}

/// Note-on with a fresh volume, marked last-in-slice (delay bytes
/// follow the caller's data).
fn note_on(channel: u8, key: u8, volume: u8) -> Vec<u8> {
    vec![
        0x10 | 0x80 | channel,
        key | 0x80, // a fresh volume byte follows
        volume,
    ]
}

#[test]
fn parses_a_single_note_on_with_fresh_volume() {
    let mut data = header(14);
    data.extend(note_on(0xA, 0x40, 100));
    data.push(0x00); // delay 0
    data.push(0x60); // score end
    let score = parse_mus(&data).expect("parses");
    assert_eq!(score.events.len(), 1);
    assert_eq!(
        score.events[0].event,
        MusEvent::NoteOn {
            channel: 0xA,
            key: 0x40,
            volume: 100,
        }
    );
}

#[test]
fn press_key_without_the_volume_bit_keeps_the_last_volume() {
    let mut data = header(14);
    // First press (last-in-slice) sets channel 3's velocity to 90;
    // the second (same slice, no volume bit) reuses it, then the
    // score ends.
    data.extend(vec![
        0x10 | 0x80 | 3,
        0x40 | 0x80,
        90,
        0x00, // delay 0
        0x10 | 3,
        0x41,
        0x60, // score end (same slice: no bit)
    ]);
    let score = parse_mus(&data).expect("parses");
    assert_eq!(score.events.len(), 2);
    assert_eq!(
        score.events[1].event,
        MusEvent::NoteOn {
            channel: 3,
            key: 0x41,
            volume: 90,
        }
    );
    assert_eq!(score.events[1].delay, 0, "same slice");
}

#[test]
fn delay_bytes_follow_a_last_in_slice_descriptor() {
    let mut data = header(14);
    data.extend(note_on(0, 0x40, 100));
    // The next event's delay: 127*128 + 1 = 16257.
    data.extend(&[0xFF, 0x01]);
    data.extend(vec![0x00, 0x40]); // note off, same slice as the end
    data.push(0x60); // score end
    let score = parse_mus(&data).expect("parses");
    assert_eq!(score.events.len(), 2);
    assert_eq!(score.events[0].delay, 0);
    assert_eq!(score.events[1].delay, 16_257);
    assert_eq!(
        score.events[1].event,
        MusEvent::NoteOff {
            channel: 0,
            key: 0x40
        }
    );
}

#[test]
fn pitch_wheel_multiplies_the_key_by_64() {
    let mut data = header(14);
    data.extend(vec![0x20 | 0x80 | 5, 60, 0x00]); // last-in-slice, delay 0
    data.push(0x60); // score end
    let score = parse_mus(&data).expect("parses");
    assert_eq!(
        score.events[0].event,
        MusEvent::PitchBend {
            channel: 5,
            wheel: 60 * 64,
        }
    );
}

#[test]
fn controller_zero_is_a_patch_change_and_others_are_valued() {
    let mut data = header(14);
    // Controller 0 → patch change (same slice); controller 3 valued,
    // last-in-slice; then delay 0 and the score end.
    data.extend(vec![
        0x40 | 1,
        0,
        7, //
        0x40 | 0x80 | 1,
        3,
        200,
        0x00,
        0x60,
    ]);
    let score = parse_mus(&data).expect("parses");
    assert_eq!(
        score.events[0].event,
        MusEvent::PatchChange {
            channel: 1,
            patch: 7,
        }
    );
    assert_eq!(
        score.events[1].event,
        MusEvent::ChangeController {
            channel: 1,
            controller: 3,
            value: 200,
        }
    );
}

#[test]
fn system_controllers_outside_ten_to_fourteen_are_errors() {
    let mut data = header(14);
    data.extend(vec![0x30, 11, 0x60]);
    assert!(parse_mus(&data).is_ok(), "11 is in range");
    let mut data = header(14);
    data.extend(vec![0x30, 9, 0x60]);
    assert!(parse_mus(&data).is_err(), "9 is out of range");
    // Valued controllers outside 1..=9 error too.
    let mut data = header(14);
    data.extend(vec![0x40, 10, 1, 0x60]);
    assert!(parse_mus(&data).is_err());
}

#[test]
fn score_end_stops_the_sequencer() {
    let mut data = header(14);
    data.extend(note_on(0, 0x40, 100));
    data.push(0x00); // delay 0
    data.push(0x60); // score end
    data.extend(note_on(0, 0x41, 100)); // after the end: ignored
    let score = parse_mus(&data).expect("parses");
    assert_eq!(score.events.len(), 1, "the score end stops parsing");
}

#[test]
fn bad_magic_and_truncation_error() {
    let mut data = header(14);
    data[0] = b'X';
    assert!(parse_mus(&data).is_err());
    // A press key that promises a volume byte but the data ends.
    let mut data = header(14);
    data.extend(vec![0x10, 0x40 | 0x80]);
    assert!(parse_mus(&data).is_err());
    // A last-in-slice event whose delay bytes never terminate.
    let mut data = header(14);
    data.extend(note_on(0, 0x40, 100));
    data.extend(&[0xFF, 0xFF, 0xFF]);
    assert!(parse_mus(&data).is_err());
}
