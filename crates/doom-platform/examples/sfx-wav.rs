//! Extracts one PC-sound lump from a WAD, expands it to the mixer
//! rate, and writes a WAV — the SFX pipeline end-to-end without a
//! sound device. Usage: sfx-wav <wad> <lump> <out.wav>.
//!
//! ```bash
//! cargo run -p doom-platform --example sfx-wav -- DOOM1.WAD DSPISTOL pistol.wav
//! ```

use doom_platform::audio::{AudioSink, FileAudioSink};
use doom_platform::sfx::{MIXER_FREQ, SfxLump};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        eprintln!("usage: sfx-wav <wad> <lump> <out.wav>");
        std::process::exit(1);
    }
    let bytes = match std::fs::read(&args[1]) {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!("reading {}: {e}", args[1]);
            std::process::exit(1);
        }
    };
    let archive = match doom_core::doom_wad::WadArchive::from_bytes(&bytes) {
        Ok(archive) => archive,
        Err(e) => {
            eprintln!("{}: {e}", args[1]);
            std::process::exit(1);
        }
    };
    let set = match doom_core::doom_wad::WadSet::from_archives(vec![archive]) {
        Ok(set) => set,
        Err(e) => {
            eprintln!("{}: {e}", args[1]);
            std::process::exit(1);
        }
    };
    let data = match set.lump_data(&args[2]) {
        Ok(data) => data,
        Err(e) => {
            eprintln!("lump {}: {e}", args[2]);
            std::process::exit(1);
        }
    };
    let sfx = match SfxLump::from_lump(data) {
        Ok(sfx) => sfx,
        Err(e) => {
            eprintln!("{}: {e}", args[2]);
            std::process::exit(1);
        }
    };
    // A half-second of mono silence before and after, so the onsets
    // are audible.
    let lead = vec![0i16; MIXER_FREQ as usize / 4];
    let mut mixed = lead.clone();
    mixed.extend(sfx.expand(MIXER_FREQ));
    mixed.extend(lead);
    // Duplicate to stereo.
    let stereo: Vec<i16> = mixed.iter().flat_map(|s| [*s, *s]).collect();
    let path = std::path::Path::new(&args[3]);
    let mut sink = match FileAudioSink::create(path, MIXER_FREQ) {
        Ok(sink) => sink,
        Err(e) => {
            eprintln!("creating {}: {e}", args[3]);
            std::process::exit(1);
        }
    };
    if let Err(e) = sink.write(&stereo) {
        eprintln!("writing {}: {e}", args[3]);
        std::process::exit(1);
    }
    println!(
        "{}: {} samples at {} Hz → {} ({} frames)",
        args[2],
        sfx.samples.len(),
        sfx.rate,
        args[3],
        stereo.len() / 2
    );
}
