//! Behavioural tests for the HUD text/message overlay (hu_lib port).
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! `HUlib_drawTextLine`: uppercase, per-char patch widths (7 in the
//! fixture font), spaces and unknown chars advance 4, and the line
//! breaks when the next patch would cross `SCREENWIDTH`. The message
//! overlay (`HUlib_SText` + the `HU_Ticker` timeout) holds a ring of
//! lines, shows the newest first, and expires after
//! `HU_MSGTIMEOUT = 4*TICRATE` ticks.

use doom_core::tables::TICRATE;
use doom_render::Frame;
use doom_ui::hu::{HuFont, MessageOverlay, draw_text_line};

/// Font patch id for a char: 100 + (c - '!'), uniform 7-wide boxes.
fn font() -> HuFont {
    HuFont::sequential(100)
}

fn id(c: char) -> u8 {
    100 + (c as u8 - b'!')
}

#[test]
fn text_line_draws_uppercase_patch_ids() {
    let mut frame = Frame::new();
    // "ab" at (0,0): 'a' → id('A') at 0..7, 'b' → id('B') at 7..14.
    draw_text_line(&mut frame, &font(), 0, 0, "ab");
    assert_eq!(frame.pixel(0, 0), id('A'), "the 'A' patch");
    assert_eq!(frame.pixel(7, 0), id('B'), "the 'B' patch");
}

#[test]
fn spaces_advance_four_pixels() {
    let mut frame = Frame::new();
    // "a b": A at 0..7, space skips 7..11, B at 11..18.
    draw_text_line(&mut frame, &font(), 0, 0, "a b");
    assert_eq!(frame.pixel(11, 0), id('B'), "B after the 4-pixel space");
    // Space and unknown chars both advance 4 (the else branch).
    draw_text_line(&mut frame, &font(), 0, 10, "a\x7f b");
    assert_eq!(
        frame.pixel(18, 10),
        id('B'),
        "unknown char advances 4 like a space"
    );
}

#[test]
fn line_breaks_before_crossing_the_screen_edge() {
    // Start at 314: 314+7 = 321 > 320 breaks before drawing.
    let mut frame = Frame::new();
    draw_text_line(&mut frame, &font(), 314, 0, "a");
    assert_eq!(frame.pixel(314, 0), 0, "321 > 320 breaks before drawing");
    // At 313: 313+7 = 320 fits exactly.
    let mut frame = Frame::new();
    draw_text_line(&mut frame, &font(), 313, 0, "a");
    assert_eq!(frame.pixel(313, 0), id('A'), "320 fits exactly");
    // At 316: 316+7 = 323 > 320 → nothing draws (vanilla breaks first).
    let mut frame = Frame::new();
    draw_text_line(&mut frame, &font(), 316, 0, "a");
    assert_eq!(frame.pixel(316, 0), 0, "the break happens before drawing");
}

#[test]
fn message_overlay_shows_the_newest_line_and_expires() {
    let mut frame = Frame::new();
    let mut overlay = MessageOverlay::new();
    overlay.add_message(Some("P1: "), "found secret");
    assert!(overlay.is_on(), "a message switches the overlay on");
    overlay.draw(&mut frame, &font());
    // The prefix chars draw at HU_MSGX 0, HU_MSGY 0: 'P' 0..7, '1'
    // 7..14, ':' 14..21, space advances 4, so 'F' starts at 25.
    assert_eq!(frame.pixel(0, 0), id('P'), "the prefix");
    assert_eq!(frame.pixel(25, 0), id('F'), "the message after the prefix");
    // Expiry: 4*TICRATE ticks turn the overlay off, and drawing stops.
    for _ in 0..4 * TICRATE {
        overlay.tick();
    }
    assert!(!overlay.is_on());
    let mut off = Frame::new();
    overlay.draw(&mut off, &font());
    assert_eq!(off.pixel(0, 0), 0, "nothing drawn while off");
}

#[test]
fn a_new_message_replaces_the_old_one() {
    let mut frame = Frame::new();
    let mut overlay = MessageOverlay::new();
    overlay.add_message(None, "first");
    overlay.add_message(None, "second");
    overlay.draw(&mut frame, &font());
    // HU_MSGHEIGHT = 1: the ring holds one line; 'S' of "second" at 0.
    assert_eq!(frame.pixel(0, 0), id('S'), "the newest message");
    // One overlay line at HU_MSGY 0; nothing at the second line slot.
    assert_eq!(frame.pixel(0, 9), 0, "a single message line");
}
