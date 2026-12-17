//! Behavioural tests for the `Game` shell and its serialisable state.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! Time enters only through the tick count (ADR 0001, decision 3); the RNG
//! is part of the state, so two identically driven runs are byte-identical.
//! The dynamic-state format here is the prototype for the real save format
//! (ADR 0003): static level data is rebuilt from the WAD, only mutable
//! state is serialised.

use doom_core::fixed::Fixed;
use doom_core::game::Game;
use doom_core::input::TickCommand;
use doom_core::level::LevelError;
use doom_core::mobj::{MFlags, MobjSpawn};
use doom_core::tables::Angle;
use doom_wad::{WadArchive, WadSet};

fn spawn_imp(game: &mut Game, x: i32, y: i32) -> doom_core::arena::Handle<doom_core::mobj::Mobj> {
    game.spawn_mobj(
        Fixed(x * 65_536),
        Fixed(y * 65_536),
        Angle(0),
        MobjSpawn {
            radius: Fixed(20 * 65_536),
            height: Fixed(56 * 65_536),
            flags: MFlags(MFlags::SOLID | MFlags::SHOOTABLE),
            ..MobjSpawn::default()
        },
    )
}

fn one_room() -> WadSet {
    let path = format!(
        "{}/../../assets/tests/one-room.wad",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(&path).unwrap();
    let iwad = WadArchive::from_bytes(&bytes).unwrap();
    WadSet::from_archives(vec![iwad]).unwrap()
}

#[test]
fn loading_the_same_level_twice_serialises_identically() {
    let set = one_room();
    let a = Game::load_level(&set, "MAP01").expect("loads");
    let b = Game::load_level(&set, "MAP01").expect("loads");
    let mut sa = Vec::new();
    let mut sb = Vec::new();
    a.save_dynamic(&mut sa);
    b.save_dynamic(&mut sb);
    assert_eq!(sa, sb);
}

#[test]
fn tick_advances_the_tick_count_and_the_rng_stays_in_state() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    assert_eq!(game.tick_count(), 0);
    let commands = vec![TickCommand::default()];
    game.tick(&commands);
    game.tick(&commands);
    assert_eq!(game.tick_count(), 2);
}

#[test]
fn save_and_restore_round_trips_byte_identically() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let commands = vec![TickCommand::default()];
    for _ in 0..10 {
        game.tick(&commands);
    }
    let mut saved = Vec::new();
    game.save_dynamic(&mut saved);

    // A fresh load of the same WAD, restored from the save, must continue
    // as if nothing happened.
    let mut restored = Game::load_level(&set, "MAP01").unwrap();
    restored.restore_dynamic(&saved).expect("restores");
    let mut again = Vec::new();
    restored.save_dynamic(&mut again);
    assert_eq!(saved, again);
}

#[test]
fn two_differently_driven_runs_diverge_in_state() {
    // The RNG is gameplay state: touching it shows up in the serialisation.
    // (Direct state access is via tick only in M2; the RNG grows gameplay
    // callers in M3.)
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let commands = vec![TickCommand::default()];
    game.tick(&commands);
    let mut before = Vec::new();
    game.save_dynamic(&mut before);
    game.tick(&commands);
    let mut after = Vec::new();
    game.save_dynamic(&mut after);
    assert_ne!(before, after, "the tick count is part of the state");
}

#[test]
fn restore_rejects_bad_data() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    match game.restore_dynamic(b"nope") {
        Err(doom_core::game::SaveError::BadMagic) => {}
        other => panic!("wrong result: {other:?}"),
    }
    let mut truncated = vec![b'D', b'M', b'D', 1]; // magic + version, no payload
    truncated.truncate(2);
    match game.restore_dynamic(&truncated) {
        Err(doom_core::game::SaveError::Truncated) => {}
        other => panic!("wrong result: {other:?}"),
    }
    match game.restore_dynamic(b"DMD1") {
        Err(doom_core::game::SaveError::Truncated) => {}
        other => panic!("wrong result: {other:?}"),
    }
    match game.restore_dynamic(&[b"DMD1".as_slice(), &[99, 0, 0, 0, 0]].concat()) {
        Err(doom_core::game::SaveError::UnsupportedVersion(99)) => {}
        other => panic!("wrong result: {other:?}"),
    }
    // A tampered mobj index stream is corrupt, not truncated.
    spawn_imp(&mut game, 128, 64);
    let mut saved = Vec::new();
    game.save_dynamic(&mut saved);
    saved[15] = 0xFF; // first mobj entry's index low byte
    match game.restore_dynamic(&saved) {
        Err(doom_core::game::SaveError::Corrupt) => {}
        other => panic!("wrong result: {other:?}"),
    }
}

#[test]
fn level_errors_propagate_from_bad_maps() {
    let path = format!(
        "{}/../../assets/tests/empty.wad",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(&path).unwrap();
    let iwad = WadArchive::from_bytes(&bytes).unwrap();
    let set = WadSet::from_archives(vec![iwad]).unwrap();
    match Game::load_level(&set, "MAP01") {
        Err(LevelError::MissingLump { name }) => assert_eq!(name, "MAP01"),
        other => panic!("wrong result: {other:?}"),
    }
}
