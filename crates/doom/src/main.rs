//! Desktop executable and command line (ADR 0001, decision 10).
//!
//! Opens an X11 window, presents the 320×200 indexed framebuffer with
//! integer scaling, and runs the simulation at 35 Hz. Requires a
//! running X server (`DISPLAY`); headless testing stays in
//! `doom-headless`.

#![forbid(unsafe_code)]

use doom::gameloop::{GameLoop, LoopError};
use doom_platform::config::Config;
use doom_platform::x11::X11Backend;
use std::time::{Duration, Instant};

/// TICRATE: 35 frames per second.
const TIC_MS: u64 = 1000 / 35;

fn main() {
    let mut wad_path = None;
    let mut map = "MAP01".to_string();
    let mut scale = 3u32;
    let mut argv = std::env::args().peekable();
    argv.next();
    while let Some(arg) = argv.next() {
        match arg.as_str() {
            "--wad" => wad_path = argv.next(),
            "--map" => map = argv.next().unwrap_or_else(|| map.clone()),
            "--scale" => {
                scale = argv.next().and_then(|v| v.parse().ok()).unwrap_or(scale);
            }
            other => {
                eprintln!("doom: unknown argument {other:?}");
                eprintln!("usage: doom --wad <file> [--map <name>] [--scale <n>]");
                std::process::exit(1);
            }
        }
    }
    let wad_path = wad_path.unwrap_or_else(|| {
        eprintln!("doom: no --wad given");
        std::process::exit(1);
    });

    let bytes = match std::fs::read(&wad_path) {
        Ok(bytes) => bytes,
        Err(e) => {
            eprintln!("doom: reading {wad_path}: {e}");
            std::process::exit(1);
        }
    };
    let iwad = match doom_core::doom_wad::WadArchive::from_bytes(&bytes) {
        Ok(iwad) => iwad,
        Err(e) => {
            eprintln!("doom: {wad_path}: {e}");
            std::process::exit(1);
        }
    };
    let set = match doom_core::doom_wad::WadSet::from_archives(vec![iwad]) {
        Ok(set) => set,
        Err(e) => {
            eprintln!("doom: {wad_path}: {e}");
            std::process::exit(1);
        }
    };

    let config = match std::fs::read_to_string(doom_platform::config::DEFAULT_PATH) {
        Ok(text) => Config::parse(&text).unwrap_or_default(),
        Err(_) => Config::default(),
    };

    let out_width = 320 * scale as u16;
    let out_height = 200 * scale as u16;

    let result = run_windowed(&set, &map, out_width, out_height, &config);
    if let Err(error) = result {
        match error {
            LoopError::Quit => {}
            other => {
                eprintln!("doom: {other}");
                std::process::exit(1);
            }
        }
    }
}

/// The windowed session: connect, loop at 35 Hz.
fn run_windowed(
    set: &doom_core::doom_wad::WadSet,
    map: &str,
    out_width: u16,
    out_height: u16,
    config: &Config,
) -> Result<(), LoopError> {
    let video = X11Backend::connect(out_width, out_height, "DOOM")?;
    let mut game_loop = GameLoop::new(set, map, video, config)?;
    let frame = Duration::from_millis(TIC_MS);
    loop {
        let start = Instant::now();
        game_loop.step()?;
        let elapsed = start.elapsed();
        if elapsed < frame {
            std::thread::sleep(frame - elapsed);
        }
    }
}
