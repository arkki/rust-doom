//! Behavioural tests for the demo record/playback format.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! The demo file stores the tick command sequence verbatim (5 bytes per
//! tick), so a replay drives the simulation through the same public
//! `Game::tick` path as live play.

use doom_core::demo::{Demo, DemoError};
use doom_core::doom_wad::{WadArchive, WadSet};
use doom_core::game::Game;
use doom_core::input::TickCommand;

fn walk() -> TickCommand {
    TickCommand {
        forward_move: 25,
        ..TickCommand::default()
    }
}

fn turn_and_use() -> TickCommand {
    TickCommand {
        angle_turn: 320,
        buttons: 2,
        ..TickCommand::default()
    }
}

fn door() -> WadSet {
    let path = format!("{}/../../assets/tests/door.wad", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap();
    let iwad = WadArchive::from_bytes(&bytes).unwrap();
    WadSet::from_archives(vec![iwad]).unwrap()
}

#[test]
fn demo_round_trips_commands() {
    let demo = Demo::new(vec![walk(), turn_and_use(), walk(), walk()]);
    let bytes = demo.to_bytes();
    let parsed = Demo::from_bytes(&bytes).expect("parses");
    assert_eq!(parsed.commands().len(), 4);
    assert_eq!(parsed.commands()[0], walk());
    assert_eq!(parsed.commands()[1], turn_and_use());
}

#[test]
fn demo_empty_is_valid() {
    let bytes = Demo::new(Vec::new()).to_bytes();
    let parsed = Demo::from_bytes(&bytes).expect("parses");
    assert!(parsed.commands().is_empty());
}

#[test]
fn demo_rejects_bad_magic_and_truncation() {
    assert!(matches!(
        Demo::from_bytes(b"XXXX"),
        Err(DemoError::BadMagic)
    ));
    // A partial command is truncated data, not a shorter demo.
    let bytes = Demo::new(vec![walk(); 3]).to_bytes();
    let truncated = &bytes[..bytes.len() - 2];
    assert!(matches!(
        Demo::from_bytes(truncated),
        Err(DemoError::Truncated)
    ));
}

#[test]
fn playing_a_recorded_demo_matches_live_play() {
    let set = door();
    let script = vec![
        walk(),
        walk(),
        turn_and_use(),
        walk(),
        walk(),
        walk(),
        TickCommand::default(),
    ];
    // Live play.
    let mut live = Game::load_level(&set, "MAP01").unwrap();
    for command in &script {
        live.tick(std::slice::from_ref(command));
    }
    // Demo playback drives the same public tick path.
    let mut replayed = Game::load_level(&set, "MAP01").unwrap();
    let demo = Demo::new(script.clone());
    for command in demo.commands() {
        replayed.tick(std::slice::from_ref(command));
    }
    let mut live_state = Vec::new();
    let mut replay_state = Vec::new();
    live.save_dynamic(&mut live_state);
    replayed.save_dynamic(&mut replay_state);
    assert_eq!(live_state, replay_state);
}

#[test]
fn demo_state_hash_is_stable_and_sensitive() {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let set = door();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    game.tick(&[walk()]);
    let mut state = Vec::new();
    game.save_dynamic(&mut state);
    let mut hasher = DefaultHasher::new();
    state.hash(&mut hasher);
    let hash_a = hasher.finish();
    let mut hasher = DefaultHasher::new();
    state.hash(&mut hasher);
    let hash_b = hasher.finish();
    assert_eq!(hash_a, hash_b, "stable across runs in one process");
    game.tick(&[walk()]);
    let mut state = Vec::new();
    game.save_dynamic(&mut state);
    let mut hasher = DefaultHasher::new();
    state.hash(&mut hasher);
    assert_ne!(hasher.finish(), hash_a, "state change moves the hash");
}
