//! Golden frame tests: the renderer's output for a fixed view is compared
//! byte-for-byte against a committed reference (ADR 0001, decision 14).
//!
//! References regenerate only via the `BLESS` env var and must be reviewed
//! (visually, via the PPM dump) in the same commit. Pending review is
//! tracked in the design doc.

use doom_core::doom_wad::{WadArchive, WadSet};
use doom_core::game::Game;
use doom_core::input::TickCommand;
use doom_render::{Frame, Textures, View, render};

fn one_room() -> (WadSet, Game) {
    let path = format!(
        "{}/../../assets/tests/one-room.wad",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(&path).unwrap();
    let iwad = WadArchive::from_bytes(&bytes).unwrap();
    let set = WadSet::from_archives(vec![iwad]).unwrap();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    game.tick(&[TickCommand::default()]);
    (set, game)
}

fn render_player_view(game: &Game, set: &WadSet) -> Frame {
    let textures = Textures::from_set(set).expect("textures load");
    let player = game.player_mobj().unwrap();
    let mo = game.mobj(player).unwrap();
    let view = View {
        x: mo.x,
        y: mo.y,
        z: game.players()[0].view_z,
        angle: mo.angle,
    };
    let mut frame = Frame::new();
    render(game.level(), &view, &textures, &mut frame);
    frame
}

#[test]
fn one_room_frame_matches_the_committed_reference() {
    let (set, game) = one_room();
    let frame = render_player_view(&game, &set);
    let golden_path = format!("{}/tests/golden/one-room.frame", env!("CARGO_MANIFEST_DIR"));
    if std::env::var("BLESS").is_ok() {
        std::fs::write(&golden_path, frame.bytes()).expect("write golden frame");
        panic!("golden frame regenerated; review the PPM in this commit");
    }
    let golden = std::fs::read(&golden_path)
        .unwrap_or_else(|e| panic!("reading {golden_path}: {e} (regenerate with BLESS=1)"));
    assert_eq!(frame.bytes(), &golden[..], "golden frame diverged");
}

#[test]
fn rendering_is_deterministic() {
    let (set, game) = one_room();
    let a = render_player_view(&game, &set);
    let (set, game) = one_room();
    let b = render_player_view(&game, &set);
    assert_eq!(a.bytes(), b.bytes());
}
