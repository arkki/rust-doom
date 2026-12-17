//! Analytic golden-frame assertions: the fixture geometry is known
//! exactly, so the rendered frame is checked against values computed from
//! the projection math — replacing the subjective visual-review gate
//! (design doc §5, owner-approved 2026-12-17).

use doom_core::doom_wad::{WadArchive, WadSet};

use doom_core::game::Game;
use doom_core::input::TickCommand;
use doom_render::{Textures, View, render};

/// Distance (units) from the player start to the east wall.
const EAST_WALL_DISTANCE: i64 = 192;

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
fn east_wall_spans_the_projected_rows() {
    let (game, textures, frame) = one_room_rendered();
    // Vanilla projection with arithmetic-shift rounding: eye at 41 units,
    // ceiling 128, floor 0, wall 192 away → wall top row
    // 100 - (87*160/192) = 28, bottom row 135.
    let x = 160;
    assert_eq!(
        frame[(28 - 1) * 320 + x],
        0,
        "ceiling flat above the wall top"
    );
    assert_ne!(frame[28 * 320 + x], 0, "wall texture at the top row");
    assert_ne!(frame[135 * 320 + x], 0, "wall texture at the bottom row");
    assert_eq!(
        frame[(135 + 1) * 320 + x],
        0,
        "floor flat below the wall bottom"
    );
    let _ = (game, textures);
}

#[test]
fn texture_column_at_centre_is_nonzero_through_the_span() {
    let (game, textures, frame) = one_room_rendered();
    // The centre column samples the east wall at texture u = 54 (54 units
    // along the wall): STARTAN's composited column has a constant-base
    // gradient, so rows 28..135 are all nonzero.
    let x = 160;
    for row in [28usize, 60, 100, 135] {
        assert_ne!(frame[row * 320 + x], 0, "wall texture at row {row}");
    }
    let _ = (game, textures);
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
    // Row 199 below the east wall's bottom edge (row 135) is the
    // perspective floor. At column 110 the unprojected world point is
    // ≈(130.3, 84.7) → flat texel ≈ (2, 21) = 21; at row 136 it is
    // ≈(246.2, 120.9) → texel ≈ (54, 56) = 56. The exact fixed-point
    // rounding can differ by one texel from the hand calculation, so the
    // assertion allows ±1.
    let floor_texel = |frame: &[u8], row: usize, x: usize| -> i64 {
        // The documented unprojection (§4, flat_pixel_at) in plain units:
        // distance = 41*160/row_offset; world = view + dir*distance +
        // right*lateral with dir = (1,0) east and right = (0,-1).
        let _ = frame;
        let row_offset = row as i64 - 100;
        let distance = 41 * 160 / row_offset; // units straight ahead
        let lateral = (x as i64 - 160) * distance / 160; // units right
        let world_x = 64 + distance;
        let world_y = 64 - lateral;
        let u = (world_x & 63) as usize;
        let v = (world_y & 63) as usize;
        // FLAT1 is a gradient: texel = (v*64+u)/64.
        ((v * 64 + u) / 64) as i64
    };
    let rendered = frame[199 * 320 + 110] as i64;
    let expected = floor_texel(&frame, 199, 110);
    assert!(
        (rendered - expected).abs() <= 1,
        "floor texel at row 199 col 110: rendered {rendered}, analytic {expected}"
    );
    let rendered_far = frame[136 * 320 + 110] as i64;
    let expected_far = floor_texel(&frame, 136, 110);
    assert!(
        (rendered_far - expected_far).abs() <= 1,
        "floor texel at row 136 col 110: rendered {rendered_far}, analytic {expected_far}"
    );
    assert_ne!(
        rendered, rendered_far,
        "the floor texel varies with the row"
    );
}
