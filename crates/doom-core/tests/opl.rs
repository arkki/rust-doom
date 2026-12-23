//! Behavioural tests for the OPL music state machine (i_oplmusic port).
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! The vanilla voice model: nine OPL2 voices (the `voice_operators`
//! register pairs), key-on loading the GENMIDI instrument registers
//! (`LoadOperatorData` + feedback/pan), the volume mapping
//! (`volume_mapping_table`, car = 0x3f − mapped), the frequency curve
//! lookup with octave packing, and lowest-priority voice stealing.
//! Registers surface as `(register, value)` writes for the device.

use doom_core::opl::OplMusic;
use doom_core::{FREQUENCY_CURVE, VOLUME_MAPPING_TABLE};
use doom_wad::genmidi::{FLAG_FIXED, Genmidi};

fn bank_with(base_note: i16, fine_tuning: u8, flags: u16, feedback: u8) -> Genmidi {
    let mut data = Vec::new();
    data.extend_from_slice(b"#OPL_II#");
    data.extend_from_slice(&0x0106u16.to_le_bytes());
    for index in 0..175usize {
        data.extend_from_slice(&flags.to_le_bytes());
        data.push(fine_tuning);
        data.push(60); // fixed note
        for _voice in 0..2 {
            data.extend_from_slice(&[0x40, 0x21, 0x60, 0, 0, 0]); // modulator
            data.push(feedback);
            data.extend_from_slice(&[0x41, 0x22, 0x20, 0, 0, 0]); // carrier
            data.push(0);
            data.extend_from_slice(&((base_note + index as i16 * 3).to_le_bytes()));
        }
    }
    Genmidi::from_lump(&data).expect("bank")
}

#[test]
fn key_on_loads_the_instrument_registers() {
    let bank = bank_with(0, 0, FLAG_FIXED, 0x03);
    let mut music = OplMusic::new(&bank);
    let writes = music.key_on(0, 60, 60, 100);
    // The nine register families land on voice 0's operators:
    // op1 = 0x00, op2 = 0x03 (voice_operators[2][0]).
    let find = |reg: u16| writes.iter().find(|w| w.reg == reg).map(|w| w.value);
    assert_eq!(find(0x40), Some(0x3f), "max level for the modulator");
    // The carrier's instrument-load level is also max (the volume
    // write below replaces it; the volume test pins the final value).
    assert_eq!(find(0x40 + 0x03), Some(0x3f), "carrier max at load");
    assert_eq!(find(0x20), Some(0x40), "tremolo");
    assert_eq!(find(0x60), Some(0x21), "attack");
    assert_eq!(find(0x80), Some(0x60), "sustain");
    assert_eq!(find(0xE0), Some(0), "waveform");
    assert_eq!(find(0xC0), Some(0x03), "feedback | pan");
    // The frequency pair for a fixed-pitch instrument (note 60):
    // note + base 0 → freq_index = 64 + 32*60 = 1984 → octave-packed.
    let freq_1 = find(0xA0).expect("freq low");
    let freq_2 = find(0xA4).expect("freq high");
    assert_eq!(freq_2 & 0x20, 0x20, "the voice-enable bit");
    // 1984: sub = (1984-284) % 384 = 164, octave = (1984-284)/384 = 4.
    let expected = (FREQUENCY_CURVE[284 + 164]) | (4 << 10);
    assert_eq!((freq_1 as u16) | (((freq_2 & 0x1F) as u16) << 8), expected);
}

#[test]
fn frequency_uses_the_base_note_offset_and_the_curve() {
    let bank = bank_with(-24, 0, 0, 0); // not fixed pitch: flags 0
    let mut music = OplMusic::new(&bank);
    // Note 60 + base −24 → note 36: freq_index = 64 + 32*36 = 1216.
    let _writes = music.key_on(0, 60, 60, 100);
    // Recompute: 1216 ≥ 284: sub = (1216-284) % 384 = 164, octave = 2.
    let sub = FREQUENCY_CURVE[284 + 164];
    let expected = sub | (2 << 10);
    let freq = music.voice_frequency(0);
    assert_eq!(freq, expected);
}

#[test]
fn the_melodic_volume_mapping_drives_the_carrier_level() {
    let bank = bank_with(0, 0, FLAG_FIXED, 0x03);
    let mut music = OplMusic::new(&bank);
    let writes = music.key_on(0, 60, 60, 127);
    let car_level = writes
        .iter()
        .rev()
        .find(|w| w.reg == 0x40 + 0x03)
        .expect("carrier level")
        .value;
    // midi_volume = 2 * (vm[127] + 1); full = (vm[127] * midi) >> 9;
    // car = 0x3f − full.
    let midi_volume = 2 * (VOLUME_MAPPING_TABLE[127] + 1);
    let full = (VOLUME_MAPPING_TABLE[127] * midi_volume) >> 9;
    assert_eq!(car_level, 0x3f - full as u8);
}

#[test]
fn the_tenth_voice_steals_the_lowest_priority() {
    let bank = bank_with(0, 0, FLAG_FIXED, 0x03);
    let mut music = OplMusic::new(&bank);
    // Nine key-ons fill all voices; the tenth steals one.
    for channel in 0..9u8 {
        music.key_on(channel, 60 + channel, 60 + channel, 100);
    }
    assert_eq!(music.voices_in_use(), 9);
    music.key_on(9, 80, 80, 100);
    assert_eq!(music.voices_in_use(), 9, "one voice was stolen");
}

#[test]
fn key_off_releases_matching_voices() {
    let bank = bank_with(0, 0, FLAG_FIXED, 0x03);
    let mut music = OplMusic::new(&bank);
    music.key_on(0, 60, 60, 100);
    let writes = music.key_off(0, 60);
    assert_eq!(music.voices_in_use(), 0, "released");
    // Vanilla's key-off clears the enable bit on the frequency register.
    assert!(writes.iter().any(|w| w.reg == 0xA4 && w.value & 0x20 == 0));
}

#[test]
fn channel_volume_updates_the_voice_levels() {
    let bank = bank_with(0, 0, FLAG_FIXED, 0x03);
    let mut music = OplMusic::new(&bank);
    music.key_on(0, 60, 60, 127);
    let writes = music.set_channel_volume(0, 100);
    // The channel volume (controller 3 value) remaps the carrier.
    let car_level = writes
        .iter()
        .rev()
        .find(|w| w.reg == 0x40 + 0x03)
        .expect("carrier level")
        .value;
    let midi_volume = 2 * (VOLUME_MAPPING_TABLE[100] + 1);
    let full = (VOLUME_MAPPING_TABLE[127] * midi_volume) >> 9;
    assert_eq!(car_level, 0x3f - full as u8);
}
