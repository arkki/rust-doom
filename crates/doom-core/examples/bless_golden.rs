//! Bless helper: regenerates the golden tick snapshots (M6 moves this to a
//! `doom-headless --bless` flag).
use doom_core::game::Game;
use doom_core::input::TickCommand;
use doom_wad::{WadArchive, WadSet};

fn main() {
    let bytes = std::fs::read("assets/tests/door.wad").unwrap();
    let iwad = WadArchive::from_bytes(&bytes).unwrap();
    let set = WadSet::from_archives(vec![iwad]).unwrap();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let walk = TickCommand {
        forward_move: 25,
        ..TickCommand::default()
    };
    let use_it = TickCommand {
        buttons: 2,
        ..TickCommand::default()
    };
    for command in std::iter::repeat_n(walk, 20)
        .chain(std::iter::repeat_n(use_it, 3))
        .chain(std::iter::repeat_n(walk, 60))
        .chain(std::iter::repeat_n(TickCommand::default(), 283))
    {
        game.tick(&[command]);
    }
    let mut state = Vec::new();
    game.save_dynamic(&mut state);
    let path = "crates/doom-core/tests/golden/door-ticks.golden";
    std::fs::write(path, &state).unwrap();
    println!("wrote {path} ({} bytes)", state.len());
    let player = game.player_mobj().unwrap();
    println!("player x = {:?}", game.mobj(player).unwrap().x);
    println!(
        "door ceiling = {:?}",
        game.level().sectors[1].ceiling_height
    );
}
