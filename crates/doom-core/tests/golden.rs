//! Golden tick tests: a recorded command sequence replayed on a fixture
//! must produce byte-identical state (ADR 0001, decision 14). The snapshot
//! is the canonical `save_dynamic` serialization. Regenerate only via the
//! bless flag on the headless binary (M6) and review in the same commit.

use doom_core::fixed::{FRACUNIT, Fixed};
use doom_core::game::Game;
use doom_core::input::TickCommand;
use doom_core::mobj::MFlags;
use doom_core::tables::Angle;
use doom_wad::{WadArchive, WadSet};

fn door() -> WadSet {
    let path = format!("{}/../../assets/tests/door.wad", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap();
    let iwad = WadArchive::from_bytes(&bytes).unwrap();
    WadSet::from_archives(vec![iwad]).unwrap()
}

/// The scripted sequence: walk east 20 ticks, use (opens the door), walk
/// through the doorway and to the east wall, wait out the door cycle.
fn script() -> Vec<TickCommand> {
    let walk = TickCommand {
        forward_move: 25,
        ..TickCommand::default()
    };
    let use_it = TickCommand {
        buttons: 2,
        ..TickCommand::default()
    };
    let mut script = Vec::new();
    for _ in 0..20 {
        script.push(walk);
    }
    for _ in 0..3 {
        script.push(use_it);
    }
    for _ in 0..60 {
        script.push(walk);
    }
    for _ in 0..63 + 150 + 70 {
        script.push(TickCommand::default());
    }
    script
}

fn replay() -> Game {
    let set = door();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    for command in script() {
        game.tick(&[command]);
    }
    game
}

#[test]
fn replay_is_deterministic_across_two_runs() {
    let mut a = Vec::new();
    let mut b = Vec::new();
    replay().save_dynamic(&mut a);
    replay().save_dynamic(&mut b);
    assert_eq!(a, b, "two identical replays must be byte-identical");
}

#[test]
fn replay_matches_the_committed_golden_snapshot() {
    let mut state = Vec::new();
    replay().save_dynamic(&mut state);
    let golden_path = format!(
        "{}/tests/golden/door-ticks.golden",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var("BLESS").is_ok() {
        std::fs::write(&golden_path, &state).expect("write golden");
        panic!("golden snapshot regenerated; review it in this commit");
    }
    let golden = std::fs::read(&golden_path)
        .unwrap_or_else(|e| panic!("reading {golden_path}: {e} (regenerate with BLESS=1)"));
    assert_eq!(state, golden, "golden tick state diverged");
}

#[test]
fn the_walk_crosses_the_doorway_while_the_door_is_open() {
    // The gameplay assertion behind the golden snapshot: the player ends
    // up east of the door line (x=144) with the door closed again.
    let set = door();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    for command in script() {
        game.tick(&[command]);
    }
    let player = game.player_mobj().unwrap();
    let x = game.mobj(player).unwrap().x.0;
    assert!(x > 144 * FRACUNIT, "player passed the doorway: x = {x}"); // x = 96 units
    assert_eq!(game.level().sectors[1].ceiling_height, Fixed(0));
    let _ = MFlags(MFlags::SOLID);
    let _ = Angle(0);
}
