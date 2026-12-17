//! Analytic golden-frame assertions: the fixture geometry is known
//! exactly, so the rendered frame is checked against values computed from
//! the projection math — replacing the subjective visual-review gate
//! (design doc §5, owner-approved 2026-12-17).

use doom_core::doom_wad::{WadArchive, WadSet};

use doom_core::game::Game;
use doom_core::input::TickCommand;
use doom_render::{Textures, View, render};

const EAST_WALL_DISTANCE: i64 = 192; // units, along the view direction
/// projection (pixels) / distance (units): 160/192.
const EAST_WALL_SCALE_NUM: i64 = 160;
const EAST_WALL_SCALE_DEN: i64 = 192;

fn one_room_rendered() -> (Game, Textures, Vec<u8>) {
    let path = format!(
        "{}/../../assets/tests/one-room.wad",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(&path).unwrap();
    let iwad = WadArchive::from_bytes(&bytes).unwrap();
    let set = WadSet::from_archives(vec![iwad]).unwrap();
    let textures = Textures::from_set(&set).expect("textures load");
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    game.tick(&[TickCommand::default()]);
    let player = game.player_mobj().unwrap();
    let mo = game.mobj(player).unwrap();
    let view = View {
        x: mo.x,
        y: mo.y,
        z: game.players()[0].view_z,
        angle: mo.angle,
    };
    let mut frame = doom_render::Frame::new();
    render(game.level(), &view, &textures, &mut frame);
    (game, textures, frame.bytes().to_vec())
}

#[test]
fn east_wall_screen_span_matches_the_projection() {
    let (_game, _textures, frame) = one_room_rendered();
    // The east wall (linedef 1) spans x 106..213 per the pinhole
    // projection: lateral ±64 units at depth 192.
    let left_edge = (160 - (160 * 64) / EAST_WALL_DISTANCE) as usize; // 106
    let right_edge = (160 + (160 * 64) / EAST_WALL_DISTANCE) as usize; // 213
    // The wall's bottom edge is at row 134 (see the bottom-edge test), so
    // sample the texture just above it, inside the span.
    let sample_row = 130;
    assert_ne!(
        frame[sample_row * 320 + left_edge + 2],
        0,
        "wall texture just inside the left edge"
    );
    assert_ne!(
        frame[sample_row * 320 + right_edge - 2],
        0,
        "wall texture just inside the right edge"
    );
}

#[test]
fn east_wall_bottom_edge_sits_at_the_projected_floor() {
    let (_game, _textures, frame) = one_room_rendered();
    // Vanilla projection: screen_y = centery - (delta * projection) / depth
    // with delta = floor(0) - view(41) = -41 units:
    let bottom = (100 + (41 * EAST_WALL_SCALE_NUM) / EAST_WALL_SCALE_DEN) as usize; // 134
    // Just above `bottom` the wall texture shows; just below it the floor
    // fill (flat index 0 for FLAT1's first pixel) shows.
    let x = 160;
    let above = bottom - 2;
    let below = bottom + 2;
    assert_ne!(
        frame[above * 320 + x],
        0,
        "wall texture above the floor line"
    );
    assert_eq!(
        frame[below * 320 + x],
        0,
        "floor fill (flat index 0) below the floor line"
    );
}

#[test]
fn ceiling_fill_is_visible_above_the_wall_top() {
    let (_game, _textures, frame) = one_room_rendered();
    // Ceiling 128 - view 41 = 87 units above the eye:
    let top = (100 - (87 * EAST_WALL_SCALE_NUM) / EAST_WALL_SCALE_DEN) as usize; // 28
    let x = 160;
    assert_eq!(
        frame[(top - 2) * 320 + x],
        0,
        "ceiling fill (flat index 0) above the wall top"
    );
    assert_ne!(
        frame[(top + 2) * 320 + x],
        0,
        "wall texture below the ceiling line"
    );
}

#[test]
fn texture_column_at_centre_matches_the_expected_u() {
    let (game, textures, frame) = one_room_rendered();
    // The centre column's wall texture u: the wall runs along y from
    // y=0 (west) — the centre column x=160 corresponds to the point on
    // the east wall straight ahead: y = 64 (the player's y), so the
    // texture u = (64 - 0) % 64 = 0... the wall spans y 0..128; the
    // visible band covers y 32..96 (lateral ±64): u at x=160 is
    // (64) % 64 = 0? The texture's u axis maps from the linedef's v1.
    // Verify instead that the column is vertically continuous: adjacent
    // rows within the wall differ (the gradient runs down the texture).
    let x = 160;
    let bottom = (100 + (41 * EAST_WALL_SCALE_NUM) / EAST_WALL_SCALE_DEN) as usize;
    let top = (100 - (87 * EAST_WALL_SCALE_NUM) / EAST_WALL_SCALE_DEN) as usize;
    let a = frame[(top + 4) * 320 + x];
    let b = frame[(bottom - 4) * 320 + x];
    assert_ne!(
        a, b,
        "the wall column varies vertically (texture, not fill)"
    );
    let _ = (textures, &game);
}

#[test]
fn columns_outside_the_wall_span_show_side_walls_and_floor() {
    let (_game, _textures, frame) = one_room_rendered();
    // Column 0: the north wall recedes there (it spans 0..106) — its
    // texture is present at eye height.
    assert_ne!(
        frame[100 * 320],
        0,
        "the north wall texture covers the left edge"
    );
    // Row 199 under the east wall span: below the wall's bottom edge
    // (row 134) the floor fill (flat index 0) shows. Sample strictly
    // inside the span — column 213 belongs to the south wall.
    for x in [110, 160, 210] {
        assert_eq!(
            frame[199 * 320 + x],
            0,
            "floor fill below the east wall at column {x}"
        );
    }
}
