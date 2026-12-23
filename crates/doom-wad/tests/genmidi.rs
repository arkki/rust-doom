//! Behavioural tests for the GENMIDI lump parser.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! GENMIDI v2 (`#OPL_II#`): 10-byte header, then 175 instruments
//! (128 melodic + 47 percussion), each 36 bytes: flags (u16 LE,
//! bit 0 fixed pitch, bit 2 dual voice), fine tuning, fixed note,
//! then two 16-byte voices (modulator regs 6, feedback 1, carrier
//! regs 6, unused 1, base note offset i16 LE).

use doom_wad::genmidi::{GENMIDI_HEADER, Genmidi, NUM_INSTRUMENTS};

fn instrument_blob(index: usize, flags: u16, base_note: i16) -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(&flags.to_le_bytes());
    data.push(5); // fine tuning
    data.push(60); // fixed note
    for voice in 0..2 {
        // Modulator: tremolo, attack, sustain, waveform, scale, level.
        data.extend_from_slice(&[
            (index * 2 + voice * 16) as u8,
            (index + voice) as u8,
            0x60,
            0,
            0,
            0,
        ]);
        data.push(0); // feedback
        // Carrier.
        data.extend_from_slice(&[(index + 1) as u8, 0, 0x20, 0, 0, 0]);
        data.push(0); // unused
        data.extend_from_slice(&(base_note).to_le_bytes());
    }
    data
}

fn genmidi_lump() -> Vec<u8> {
    let mut data = Vec::new();
    data.extend_from_slice(GENMIDI_HEADER); // 8 bytes
    data.extend_from_slice(&0x0106u16.to_le_bytes()); // version
    for index in 0..NUM_INSTRUMENTS {
        let flags = if index == 5 { 0x0005 } else { 0x0001 };
        data.extend(instrument_blob(index, flags, index as i16 * 10));
    }
    data
}

#[test]
fn parses_all_175_instruments() {
    let genmidi = Genmidi::from_lump(&genmidi_lump()).expect("parses");
    assert_eq!(genmidi.instruments().len(), 175);
    // Instrument 5: dual voice (flag bit 2).
    assert!(genmidi.instruments()[5].flags & 0x0004 != 0, "dual voice");
    assert!(genmidi.instruments()[0].flags & 0x0004 == 0, "single voice");
    // Fixed pitch (bit 0) everywhere in the fixture.
    assert!(genmidi.instruments()[0].flags & 0x0001 != 0);
}

#[test]
fn voice_fields_round_trip() {
    let genmidi = Genmidi::from_lump(&genmidi_lump()).expect("parses");
    let instrument = &genmidi.instruments()[3];
    // Fine tuning and fixed note.
    assert_eq!(instrument.fine_tuning, 5);
    assert_eq!(instrument.fixed_note, 60);
    // Voice 0 modulator tremolo/attack from the fixture pattern.
    assert_eq!(instrument.voices[0].modulator[0], 6); // 3*2 + 0
    assert_eq!(instrument.voices[1].modulator[0], 3 * 2 + 16);
    // Base note offsets.
    assert_eq!(instrument.voices[0].base_note_offset, 30);
    assert_eq!(instrument.voices[1].base_note_offset, 30);
}

#[test]
fn percussion_slice_is_indexed_128_plus() {
    let genmidi = Genmidi::from_lump(&genmidi_lump()).expect("parses");
    // Percussion starts at 128: index 128 + 10 has base note 10*10.
    let drum = &genmidi.instruments()[128 + 10];
    assert_eq!(drum.voices[0].base_note_offset, 1380);
    assert_eq!(
        genmidi.instrument(128 + 10).voices[0].base_note_offset,
        1380,
        "the accessor agrees"
    );
}

#[test]
fn bad_magic_and_short_lumps_error() {
    let mut data = genmidi_lump();
    data[0] = b'X';
    assert!(Genmidi::from_lump(&data).is_err());
    // Truncated before all 175 instruments.
    let data = &genmidi_lump()[..100];
    assert!(Genmidi::from_lump(data).is_err());
}
