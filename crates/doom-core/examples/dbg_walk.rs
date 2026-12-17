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
    for i in 0..90 {
        let cmd = if i < 20 {
            walk
        } else if i < 23 {
            use_it
        } else {
            walk
        };
        game.tick(&[cmd]);
        if (10..25).contains(&i) {
            let player = game.player_mobj().unwrap();
            let x = game.mobj(player).unwrap().x;
            println!(
                "tick {}: x = {:?} (units {:.2}), ceil = {:?}",
                i + 1,
                x,
                x.0 as f64 / 65536.0,
                game.level().sectors[1].ceiling_height
            );
        }
    }
}
