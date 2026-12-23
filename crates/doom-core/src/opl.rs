//! The OPL music state machine: a port of `i_oplmusic.c`'s voice
//! model — nine OPL2 voices, the GENMIDI instrument register loads,
//! the volume mapping, the frequency curve with octave packing, and
//! lowest-priority voice stealing. The register writes surface as
//! `(register, value)` pairs for whatever device plays them; the OPL
//! sample synthesis itself (register → waveform) is the separate
//! ADR-0002 decision (Chocolate's own OPL core is a device driver, not
//! an in-tree emulator).
//!
//! Percussion channels arrive with their slice; this model covers the
//! melodic path.

use crate::opl_tables::{FREQUENCY_CURVE, VOLUME_MAPPING_TABLE};
use doom_wad::genmidi::{FLAG_FIXED, Genmidi, GenmidiInstrument, Voice};

/// The vanilla `OPL_REGS_*` bases.
pub const OPL_REGS_TREMOLO: u16 = 0x20;
pub const OPL_REGS_LEVEL: u16 = 0x40;
pub const OPL_REGS_ATTACK: u16 = 0x60;
pub const OPL_REGS_SUSTAIN: u16 = 0x80;
pub const OPL_REGS_WAVEFORM: u16 = 0xE0;
pub const OPL_REGS_FREQ_1: u16 = 0xA0;
pub const OPL_REGS_FREQ_2: u16 = 0xA4;
pub const OPL_REGS_FEEDBACK: u16 = 0xC0;

/// `OPL_NUM_VOICES` (OPL2 mode).
pub const OPL_NUM_VOICES: usize = 9;

/// The vanilla `voice_operators[2][OPL_NUM_VOICES]` register pairs.
pub const VOICE_OPERATORS: [[u16; 9]; 2] = [
    [0x00, 0x01, 0x02, 0x08, 0x09, 0x0a, 0x10, 0x11, 0x12],
    [0x03, 0x04, 0x05, 0x0b, 0x0c, 0x0d, 0x13, 0x14, 0x15],
];

/// One register write the device must apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegisterWrite {
    pub reg: u16,
    pub value: u8,
}

/// One voice slot (`opl_voice_t`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OplVoice {
    pub index: usize,
    /// The operator register bases (`voice_operators`).
    pub op1: u16,
    pub op2: u16,
    /// The MUS channel this voice plays for (`None` = free).
    pub channel: Option<u8>,
    /// The key this voice plays (key-off matches it).
    pub key: u8,
    /// The effective note (fixed-note instruments use the fixed note).
    pub note: u8,
    /// The instrument snapshot (`current_instr`).
    pub instrument: GenmidiInstrument,
    /// Which GENMIDI voice of the instrument (0/1).
    pub instrument_voice: usize,
    /// The key-on volume.
    pub note_volume: u8,
    /// The last frequency written (0 = none).
    pub freq: u16,
    pub car_volume: u8,
    pub mod_volume: u8,
    pub reg_pan: u8,
    /// The vanilla priority (higher = keep longer when stealing).
    pub priority: u32,
}

/// The music state: nine voices plus per-channel state.
pub struct OplMusic {
    bank: Genmidi,
    voices: Vec<OplVoice>,
    /// Per-channel patch index (0 = the bank's first melodic patch).
    patches: [usize; 16],
    /// Per-channel volume (vanilla default 127).
    channel_volume: [u8; 16],
    /// Per-channel pitch bend (vanilla default 0).
    bend: [i32; 16],
}

impl OplMusic {
    pub fn new(bank: &Genmidi) -> OplMusic {
        OplMusic {
            bank: bank.clone(),
            voices: (0..OPL_NUM_VOICES)
                .map(|index| OplVoice {
                    index,
                    op1: VOICE_OPERATORS[0][index],
                    op2: VOICE_OPERATORS[1][index],
                    channel: None,
                    key: 0,
                    note: 0,
                    instrument: GenmidiInstrument {
                        flags: 0,
                        fine_tuning: 0,
                        fixed_note: 0,
                        voices: [Voice::default(); 2],
                    },
                    instrument_voice: 0,
                    note_volume: 0,
                    freq: 0,
                    car_volume: 0,
                    mod_volume: 0,
                    reg_pan: 0,
                    priority: 0,
                })
                .collect(),
            patches: [0; 16],
            channel_volume: [127; 16],
            bend: [0; 16],
        }
    }

    pub fn voices_in_use(&self) -> usize {
        self.voices.iter().filter(|v| v.channel.is_some()).count()
    }

    /// The last frequency written to voice `index`.
    pub fn voice_frequency(&self, index: usize) -> u16 {
        self.voices[index].freq
    }

    /// Port of `KeyOnEvent` + `VoiceKeyOn` + `SetVoiceInstrument` +
    /// `SetVoiceVolume` + `UpdateVoiceFrequency`.
    pub fn key_on(&mut self, channel: u8, note: u8, key: u8, volume: u8) -> Vec<RegisterWrite> {
        let instrument = *self.bank.instrument(self.patches[channel as usize]);
        let index = self.allocate_voice_slot(&instrument);
        let voice = &mut self.voices[index];
        voice.instrument = instrument;
        voice.instrument_voice = 0;
        voice.channel = Some(channel);
        voice.key = key;
        voice.note = if instrument.flags & FLAG_FIXED != 0 {
            instrument.fixed_note
        } else {
            note
        };
        voice.note_volume = volume;
        voice.priority = 0x0f - ((instrument.voices[0].carrier[1] >> 4) as u32) + 0x0f
            - ((instrument.voices[0].carrier[2] & 0x0f) as u32);
        let mut writes = self.write_instrument(index);
        writes.extend(self.write_volume(index));
        writes.extend(self.write_frequency(index));
        writes
    }

    /// Port of `KeyOffEvent` + `VoiceKeyOff`: free matching voices and
    /// clear the enable bit.
    pub fn key_off(&mut self, channel: u8, key: u8) -> Vec<RegisterWrite> {
        let mut writes = Vec::new();
        let indices: Vec<usize> = self
            .voices
            .iter()
            .enumerate()
            .filter(|(_, v)| v.channel == Some(channel) && v.key == key)
            .map(|(i, _)| i)
            .collect();
        for index in indices {
            self.voices[index].channel = None;
            let freq_reg = OPL_REGS_FREQ_2 + self.voices[index].index as u16;
            writes.push(RegisterWrite {
                reg: freq_reg,
                value: 0,
            });
            self.voices[index].freq = 0;
        }
        writes
    }

    /// Port of `SetChannelVolume` (controller 3): recompute the
    /// channel's voices' carrier levels.
    pub fn set_channel_volume(&mut self, channel: u8, value: u8) -> Vec<RegisterWrite> {
        self.channel_volume[channel as usize] = value;
        let mut writes = Vec::new();
        let indices: Vec<usize> = self
            .voices
            .iter()
            .enumerate()
            .filter(|(_, v)| v.channel == Some(channel))
            .map(|(i, _)| i)
            .collect();
        for index in indices {
            writes.extend(self.write_volume(index));
        }
        writes
    }

    /// Port of `PatchChangeEvent` (MUS controller 0).
    pub fn set_patch(&mut self, channel: u8, patch: u8) {
        self.patches[channel as usize] = patch as usize;
    }

    /// The slot for a new voice: a free one, else the lowest-priority
    /// steal (vanilla `GetFreeVoice`/`ReplaceExistingVoice`).
    fn allocate_voice_slot(&mut self, _instrument: &GenmidiInstrument) -> usize {
        if let Some(index) = self.voices.iter().position(|v| v.channel.is_none()) {
            index
        } else {
            self.voices
                .iter()
                .enumerate()
                .min_by_key(|(_, v)| v.priority)
                .map(|(i, _)| i)
                .unwrap_or(0)
        }
    }

    /// Writes the instrument's operator registers for voice `index`
    /// (`LoadOperatorData` + `SetVoiceInstrument`).
    fn write_instrument(&self, index: usize) -> Vec<RegisterWrite> {
        let voice = self.voices[index];
        let data = voice.instrument.voices[voice.instrument_voice];
        let mut writes = Vec::new();
        // The modulator gets its scale|level unless the feedback's
        // connect bit makes it modulating (vanilla passes max_level).
        let modulating = (data.feedback & 0x01) == 0;
        let load = |op: u16, regs: [u8; 6], max_level: bool| -> Vec<RegisterWrite> {
            let level = if max_level {
                regs[4] | 0x3f
            } else {
                regs[4] | regs[5]
            };
            vec![
                RegisterWrite {
                    reg: OPL_REGS_LEVEL + op,
                    value: level,
                },
                RegisterWrite {
                    reg: OPL_REGS_TREMOLO + op,
                    value: regs[0],
                },
                RegisterWrite {
                    reg: OPL_REGS_ATTACK + op,
                    value: regs[1],
                },
                RegisterWrite {
                    reg: OPL_REGS_SUSTAIN + op,
                    value: regs[2],
                },
                RegisterWrite {
                    reg: OPL_REGS_WAVEFORM + op,
                    value: regs[3],
                },
            ]
        };
        writes.extend(load(voice.op2, data.carrier, true));
        writes.extend(load(voice.op1, data.modulator, !modulating));
        writes.push(RegisterWrite {
            reg: OPL_REGS_FEEDBACK + voice.index as u16,
            value: data.feedback | voice.reg_pan,
        });
        writes
    }

    /// Writes the carrier level for voice `index`
    /// (`SetVoiceVolume`).
    fn write_volume(&mut self, index: usize) -> Vec<RegisterWrite> {
        let voice = self.voices[index];
        let channel = voice.channel.unwrap_or(0) as usize;
        let midi_volume = 2 * (VOLUME_MAPPING_TABLE[self.channel_volume[channel] as usize] + 1);
        let full_volume = (VOLUME_MAPPING_TABLE[voice.note_volume as usize] * midi_volume) >> 9;
        let car_volume = 0x3f - full_volume as u8;
        self.voices[index].car_volume = car_volume;
        vec![RegisterWrite {
            reg: OPL_REGS_LEVEL + voice.op2,
            value: car_volume,
        }]
    }

    /// Writes the frequency pair for voice `index`
    /// (`UpdateVoiceFrequency` + `FrequencyForVoice`).
    fn write_frequency(&mut self, index: usize) -> Vec<RegisterWrite> {
        let voice = self.voices[index];
        let channel = voice.channel.unwrap_or(0) as usize;
        let mut note = voice.note as i32;
        if voice.instrument.flags & FLAG_FIXED == 0 {
            note += voice.instrument.voices[voice.instrument_voice].base_note_offset as i32;
        }
        while note < 0 {
            note += 12;
        }
        while note > 95 {
            note -= 12;
        }
        let mut freq_index = 64 + 32 * note + self.bend[channel];
        if voice.instrument_voice != 0 {
            freq_index += (voice.instrument.fine_tuning as i32 / 2) - 64;
        }
        let freq = if freq_index < 0 {
            0
        } else if freq_index < 284 {
            FREQUENCY_CURVE[freq_index as usize] as u32
        } else {
            let sub_index = (freq_index - 284) % (12 * 32);
            let mut octave = (freq_index - 284) / (12 * 32);
            if octave >= 7 {
                octave = 7;
            }
            (FREQUENCY_CURVE[(sub_index + 284) as usize] as u32) | ((octave as u32) << 10)
        };
        self.voices[index].freq = freq as u16;
        vec![
            RegisterWrite {
                reg: OPL_REGS_FREQ_1 + voice.index as u16,
                value: (freq & 0xff) as u8,
            },
            RegisterWrite {
                reg: OPL_REGS_FREQ_2 + voice.index as u16,
                value: ((freq >> 8) | 0x20) as u8,
            },
        ]
    }
}
