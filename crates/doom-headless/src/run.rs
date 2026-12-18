//! The headless run implementation, shared by the binary.

use doom_core::demo::Demo;
use doom_core::doom_wad::{WadArchive, WadSet};
use doom_core::game::Game;
use doom_core::input::TickCommand;
use doom_render::View;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Parsed command line (hand-rolled; no clap).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Args {
    pub wads: Vec<String>,
    pub map: String,
    pub ticks: usize,
    pub record: Option<String>,
    pub play: Option<String>,
    pub frame_out: Option<String>,
}

impl Args {
    /// Parses the argument list (argv-style, first element is the program
    /// name).
    pub fn parse(argv: &[&str]) -> Result<Args, String> {
        let mut args = Args {
            wads: Vec::new(),
            map: "MAP01".to_string(),
            ticks: 35,
            record: None,
            play: None,
            frame_out: None,
        };
        let mut index = 1;
        while index < argv.len() {
            match argv[index] {
                "--wad" => {
                    index += 1;
                    args.wads.push(
                        argv.get(index)
                            .copied()
                            .ok_or("--wad needs a file argument")?
                            .to_string(),
                    );
                }
                "--map" => {
                    index += 1;
                    args.map = argv
                        .get(index)
                        .copied()
                        .ok_or("--map needs a name argument")?
                        .to_string();
                }
                "--ticks" => {
                    index += 1;
                    let value = argv.get(index).copied().ok_or("--ticks needs a number")?;
                    args.ticks = value
                        .parse()
                        .map_err(|_| format!("--ticks: {value:?} is not a number"))?;
                }
                "--record" => {
                    index += 1;
                    args.record = Some(
                        argv.get(index)
                            .copied()
                            .ok_or("--record needs a file argument")?
                            .to_string(),
                    );
                }
                "--play" => {
                    index += 1;
                    args.play = Some(
                        argv.get(index)
                            .copied()
                            .ok_or("--play needs a file argument")?
                            .to_string(),
                    );
                }
                "--frame-out" => {
                    index += 1;
                    args.frame_out = Some(
                        argv.get(index)
                            .copied()
                            .ok_or("--frame-out needs a directory")?
                            .to_string(),
                    );
                }
                other => return Err(format!("unknown argument {other:?}")),
            }
            index += 1;
        }
        if args.wads.is_empty() {
            return Err("no --wad given".to_string());
        }
        Ok(args)
    }
}

/// The run summary printed by the binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub ticks: usize,
    pub exit_requested: bool,
    pub state_hash: u64,
}

/// Runs the headless shell: load WADs, build the level, tick (from the
/// demo when playing, otherwise empty commands), optionally record, and
/// optionally dump frames.
pub fn run(args: &Args) -> Result<Summary, String> {
    let mut archives = Vec::new();
    for path in &args.wads {
        let bytes = std::fs::read(path).map_err(|e| format!("reading {path}: {e}"))?;
        let archive = WadArchive::from_bytes(&bytes).map_err(|e| format!("{path}: {e}"))?;
        archives.push(archive);
    }
    let set = WadSet::from_archives(archives).map_err(|e| format!("building the WAD set: {e}"))?;
    let mut game =
        Game::load_level(&set, &args.map).map_err(|e| format!("loading {}: {e}", args.map))?;

    let demo = match &args.play {
        Some(path) => {
            let bytes = std::fs::read(path).map_err(|e| format!("reading {path}: {e}"))?;
            Some(Demo::from_bytes(&bytes).map_err(|e| format!("{path}: {e}"))?)
        }
        None => None,
    };
    // Playing a demo ticks the demo's own length unless --ticks overrides.
    let ticks = match (&demo, args.ticks) {
        (Some(demo), 35) => demo.commands().len(),
        _ => args.ticks,
    };
    let _ = ticks;

    let textures =
        doom_render::Textures::from_set(&set).map_err(|e| format!("loading textures: {e:?}"))?;
    let mut frame = doom_render::Frame::new();

    let mut recorded: Vec<TickCommand> = Vec::new();

    for tick in 0..ticks {
        let command = match &demo {
            Some(demo) => demo.commands().get(tick).cloned().unwrap_or_default(),
            None => TickCommand::default(),
        };
        if args.record.is_some() {
            recorded.push(command);
        }
        game.tick(std::slice::from_ref(&command));

        if let Some(dir) = &args.frame_out {
            // Camera: the player's mobj, or the first live mobj, or the
            // map origin at eye height.
            let player = game.player_mobj();
            let (x, y, angle) = match player.and_then(|p| game.mobj(p)) {
                Some(mo) => (mo.x, mo.y, mo.angle),
                None => (
                    doom_core::fixed::Fixed(0),
                    doom_core::fixed::Fixed(0),
                    doom_core::tables::Angle(0),
                ),
            };
            let view = View {
                x,
                y,
                z: game.players().first().map(|p| p.view_z).unwrap_or_default(),
                angle,
            };
            doom_render::render(game.level(), &view, &textures, &mut frame);
            std::fs::create_dir_all(dir).map_err(|e| format!("creating {dir}: {e}"))?;
            let path = format!("{dir}/frame-{tick:06}.frame");
            std::fs::write(&path, frame.bytes()).map_err(|e| format!("writing {path}: {e}"))?;
        }
    }

    if let Some(path) = &args.record {
        let bytes = Demo::new(recorded).to_bytes();
        std::fs::write(path, bytes).map_err(|e| format!("writing {path}: {e}"))?;
    }

    let mut state = Vec::new();
    game.save_dynamic(&mut state);
    let mut hasher = DefaultHasher::new();
    state.hash(&mut hasher);

    Ok(Summary {
        ticks,
        exit_requested: false,
        state_hash: hasher.finish(),
    })
}
