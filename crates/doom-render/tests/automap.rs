//! Behavioural tests for the automap slice (am_map port).
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! The automap transforms map-space (fixed 16.16) into framebuffer
//! coordinates via a scale + centre, clips lines with the vanilla
//! outcode algorithm, and rasterises with `AM_drawFline`'s Bresenham.

use doom_render::Frame;
use doom_render::automap::{Automap, AutomapColours, MapLine};

fn one_room_lines() -> Vec<MapLine> {
    // The one-room fixture's linedefs in map space (fixed): 5 lines.
    let unit = 65_536i64;
    vec![
        MapLine::new(0, 0, 0, 128 * unit, false), // west wall
        MapLine::new(256 * unit, 0, 256 * unit, 128 * unit, false), // east
        MapLine::new(0, 0, 256 * unit, 0, false), // south
        MapLine::new(0, 128 * unit, 256 * unit, 128 * unit, false), // north
        MapLine::new(128 * unit, 0, 128 * unit, 128 * unit, true), // partition
    ]
}

#[test]
fn wall_lines_rasterise_in_map_order() {
    let mut frame = Frame::new();
    // Scale 1: the 256×128 room fits the 320×200 framebuffer with the
    // centre at the room's middle.
    let mut map = Automap::new(160, 100, 1, AutomapColours::greyscale());
    map.centre_on(128 * 65_536, 64 * 65_536);
    let lines = one_room_lines();
    map.draw_walls(&lines, &mut frame);
    // The west wall projects to screen x = 160-128 = 32, the east wall to
    // 160+128 = 288; both are vertical lines lit along their length.
    let mut lit_west = 0;
    let mut lit_east = 0;
    for y in 40..160 {
        if frame.pixel(32, y) != 0 {
            lit_west += 1;
        }
        if frame.pixel(288, y) != 0 {
            lit_east += 1;
        }
    }
    assert!(lit_west > 100, "the west wall spans its projected length");
    assert!(lit_east > 100, "the east wall spans its projected length");
    // The room interior stays dark: sample away from the partition line
    // (x=160) and the boundary rows.
    assert_eq!(frame.pixel(100, 100), 0, "the room interior stays dark");
}

#[test]
fn clip_rejects_fully_outside_lines() {
    let mut frame = Frame::new();
    let mut map = Automap::new(160, 100, 4, AutomapColours::greyscale());
    map.centre_on(128 * 65_536, 64 * 65_536);
    // A line entirely beyond the right edge: world x 2000..2100 →
    // screen x ≈ 160 + (2000-128)*4 ≫ 320 → outside.
    let lines = vec![MapLine::new(
        2000 * 65_536,
        0,
        2100 * 65_536,
        64 * 65_536,
        false,
    )];
    map.draw_walls(&lines, &mut frame);
    assert_eq!(frame.pixel(160, 100), 0, "nothing drawn for off-map lines");
}

#[test]
fn two_sided_lines_draw_a_different_colour() {
    let mut frame = Frame::new();
    let colours = AutomapColours::greyscale();
    let mut map = Automap::new(160, 100, 1, colours);
    map.centre_on(128 * 65_536, 64 * 65_536);
    // Two parallel horizontal lines through the middle: a one-sided wall
    // colour at y=64 and a two-sided (floor-change) colour at y=68.
    let lines = vec![
        MapLine::new(0, 64 * 65_536, 256 * 65_536, 64 * 65_536, false),
        MapLine::new(0, 68 * 65_536, 256 * 65_536, 68 * 65_536, true),
    ];
    map.draw_walls(&lines, &mut frame);
    let one_sided = colours.one_sided;
    let two_sided = colours.floor_change;
    assert_ne!(one_sided, two_sided, "distinct colour ids");
    assert_eq!(frame.pixel(160, 100), one_sided, "one-sided wall row");
    assert_eq!(frame.pixel(160, 96), two_sided, "two-sided wall row");
}

#[test]
fn scale_transforms_map_space_to_screen() {
    let mut frame = Frame::new();
    // Scale 2: a 64-unit wall maps to 128 screen pixels.
    let mut map = Automap::new(160, 100, 2, AutomapColours::greyscale());
    map.centre_on(0, 0);
    let lines = vec![MapLine::new(0, 0, 64 * 65_536, 0, false)];
    map.draw_walls(&lines, &mut frame);
    // From the centre (160,100) rightward 128 pixels: lit.
    assert_eq!(frame.pixel(161, 100), AutomapColours::greyscale().one_sided);
    assert_eq!(frame.pixel(287, 100), AutomapColours::greyscale().one_sided);
    assert_eq!(frame.pixel(289, 100), 0, "past the wall end");
}

#[test]
fn player_arrow_points_by_the_view_angle() {
    let mut frame = Frame::new();
    // The arrow at the room centre pointing east (angle 0): the stem
    // spans R = 8*PLAYERRADIUS/7 ≈ 18 units right and 16 units left.
    let mut map = Automap::new(160, 100, 1, AutomapColours::greyscale());
    map.centre_on(128 * 65_536, 64 * 65_536);
    let colours = AutomapColours::greyscale();
    map.draw_player_arrow(
        128 * 65_536,
        64 * 65_536,
        doom_core::tables::Angle(0),
        &mut frame,
    );
    assert_eq!(frame.pixel(163, 100), colours.arrow, "the east stem tip");
    assert_eq!(frame.pixel(150, 100), colours.arrow, "the stem tail");
    // The chevrons reach to -R-R/8 (screen x ≈ 139); beyond them: dark.
    assert_eq!(frame.pixel(137, 100), 0, "past the chevrons: dark");
}

#[test]
fn player_arrow_rotates_north_at_90_degrees() {
    let mut frame = Frame::new();
    let mut map = Automap::new(160, 100, 1, AutomapColours::greyscale());
    map.centre_on(128 * 65_536, 64 * 65_536);
    let colours = AutomapColours::greyscale();
    map.draw_player_arrow(
        128 * 65_536,
        64 * 65_536,
        doom_core::tables::ANG90,
        &mut frame,
    );
    // The stem now runs north: lit above the centre, dark to the east.
    assert_eq!(frame.pixel(160, 86), colours.arrow, "the north stem");
    assert_eq!(frame.pixel(163, 100), 0, "east is dark after rotation");
}
