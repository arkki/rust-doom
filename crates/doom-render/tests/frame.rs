//! Behavioural tests for the framebuffer and palette application.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).

use doom_render::{Frame, Palette};

fn palette() -> Palette {
    let mut data = vec![0u8; 768];
    // Colour 0 = red, colour 1 = green, colour 2 = blue.
    data[0..3].copy_from_slice(&[255, 0, 0]);
    data[3..6].copy_from_slice(&[0, 255, 0]);
    data[6..9].copy_from_slice(&[0, 0, 255]);
    Palette::from_bytes(&data).expect("valid")
}

#[test]
fn frame_dimensions_and_clear() {
    let mut frame = Frame::new();
    assert_eq!(frame.width(), 320);
    assert_eq!(frame.height(), 200);
    frame.clear(2);
    assert_eq!(frame.pixel(0, 0), 2);
    assert_eq!(frame.pixel(319, 199), 2);
}

#[test]
fn column_write_fills_vertical_runs() {
    let mut frame = Frame::new();
    // Column x=10, rows 5..8 (top_delta 5, length 3), colour 1.
    frame.draw_column(10, 5, &[1, 1, 1]);
    assert_eq!(frame.pixel(10, 5), 1);
    assert_eq!(frame.pixel(10, 7), 1);
    assert_eq!(frame.pixel(10, 8), 0);
    assert_eq!(frame.pixel(11, 5), 0);
}

#[test]
fn span_write_fills_horizontal_runs() {
    let mut frame = Frame::new();
    frame.draw_span(5, 12, 3, 7); // row 5, x 12..19, colour 3
    assert_eq!(frame.pixel(12, 5), 3);
    assert_eq!(frame.pixel(18, 5), 3);
    assert_eq!(frame.pixel(19, 5), 0);
}

#[test]
fn palette_converts_indexed_to_rgb() {
    let mut data = vec![0u8; 768];
    data[0..3].copy_from_slice(&[10, 20, 30]);
    let set = Palette::from_bytes(&data).expect("valid");
    let frame = Frame::new();
    let rgba = frame.to_rgba(&set);
    assert_eq!(rgba.len(), 320 * 200 * 3);
    // Pixel 0 is index 0 = (10, 20, 30).
    assert_eq!(&rgba[0..3], &[10, 20, 30]);
}

#[test]
fn to_rgba_applies_the_given_palette() {
    let frame_data = palette();
    let mut frame = Frame::new();
    frame.draw_span(0, 0, 2, 3); // colour 2 = blue, x 0..3
    let rgba = frame.to_rgba(&frame_data);
    assert_eq!(&rgba[6..9], &[0, 0, 255]);
}
