//! Behavioural tests for the status bar rendering (st_stuff / st_lib).
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! The status bar occupies the bottom 32 rows of the 320×200 frame
//! (`ST_HEIGHT 32`, `ST_WIDTH 320`), and numbers draw right-aligned
//! digit patches exactly like `STlib_drawNum`: digits from the ones
//! place leftward, width 2 clamps negatives to −9, width 3 to −99. The
//! skin maps digit values to patch ids; the number area is repainted
//! with the background first (the vanilla `V_CopyRect` from the backing
//! screen), so untouched slots show the background id.

use doom_render::frame::HEIGHT;
use doom_render::{Frame, ST_HEIGHT, StatusBarSkin, StatusBarState, StatusBarView};

/// The skin: background id 1, digit n → patch id n+2 (so digits are
/// distinguishable from the background), percent 12, minus 13.
const SKIN: StatusBarSkin = StatusBarSkin {
    background: 1,
    digits: [2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
    percent: 12,
    minus: 13,
    arms_bg: 14,
    arms_digits: [15, 16, 17, 18, 19, 20],
    key_icons: [21, 22, 23],
};

const BAR_TOP: usize = HEIGHT - ST_HEIGHT; // 168

fn bar() -> StatusBarView {
    StatusBarView::new(SKIN, BAR_TOP)
}

#[test]
fn status_bar_occupies_the_bottom_32_rows() {
    let mut frame = Frame::new();
    bar().draw(&mut frame);
    assert_eq!(frame.pixel(0, BAR_TOP - 1), 0, "above the bar: untouched");
    assert_eq!(
        frame.pixel(0, BAR_TOP),
        SKIN.background,
        "bar background at the top row"
    );
    assert_eq!(frame.pixel(319, 199), SKIN.background, "bar at the corner");
}

#[test]
fn number_draws_right_aligned_digits() {
    let mut frame = Frame::new();
    bar().draw(&mut frame);
    // Health 12 at the vanilla health slot: ST HealthX = 48, width 3.
    // The ones digit box is x 34..48, the tens box x 20..34.
    bar().draw_num(&mut frame, 48, 12, 3, 0);
    assert_eq!(frame.pixel(40, HEIGHT - 8), 4, "ones digit 2 → patch 4");
    assert_eq!(frame.pixel(26, HEIGHT - 8), 3, "tens digit 1 → patch 3");
}

#[test]
fn number_zero_draws_only_the_ones_digit() {
    let mut frame = Frame::new();
    bar().draw(&mut frame);
    bar().draw_num(&mut frame, 48, 0, 3, 0);
    // Zero draws the digits[0] patch over the ones box; the tens and
    // hundreds boxes keep the background repaint.
    assert_eq!(frame.pixel(40, HEIGHT - 8), 2, "zero digit patch");
    assert_eq!(
        frame.pixel(26, HEIGHT - 8),
        SKIN.background,
        "no leading zero"
    );
}

#[test]
fn negative_two_digit_number_clamps_to_minus_nine() {
    let mut frame = Frame::new();
    bar().draw(&mut frame);
    bar().draw_num(&mut frame, 48, -12, 2, 0);
    // Width 2 clamps to −9: the ones digit draws 9 → patch 11, and the
    // minus patch draws at x_digit - 8 = 48 - 28 - 8 = 12.
    assert_eq!(frame.pixel(13, HEIGHT - 8), 13, "the minus patch");
    assert_eq!(frame.pixel(40, HEIGHT - 8), 11, "digit 9 patch");
}

#[test]
fn percent_symbol_draws_after_the_number() {
    let mut frame = Frame::new();
    bar().draw(&mut frame);
    bar().draw_percent(&mut frame, 48, 75, 3, 0);
    // 75 → ones digit 5 → patch 7, tens digit 7 → patch 9, then the
    // percent patch at x_digit - 8 = 48 - 42 - 8 = ... the vanilla
    // percent draws right after the leftmost digit: x_digit - 8.
    assert_eq!(frame.pixel(40, HEIGHT - 8), 7, "ones digit 5 → patch 7");
    assert_eq!(frame.pixel(26, HEIGHT - 8), 9, "tens digit 7 → patch 9");
    assert_eq!(frame.pixel(6, HEIGHT - 8), 12, "the percent patch");
}

#[test]
fn game_state_renders_the_vanilla_widget_slots() {
    let mut frame = Frame::new();
    bar().draw(&mut frame);
    // Vanilla slot coordinates from st_stuff.c: ST_AMMOX=44, ST_HEALTHX=90,
    // ST_ARMORX=221, all at ST_AMMOY=171 (width 3, right-aligned).
    let state = StatusBarState {
        health: 75,
        armor: 50,
        ammo: 42,
        arms: [false; 6],
        keys: [false; 3],
    };
    bar().draw_state(&mut frame, &state);
    // Ammo 42: ones digit 2 at 30..44, tens digit 4 at 16..30.
    assert_eq!(frame.pixel(40, HEIGHT - 8), 4, "ammo ones digit 2");
    assert_eq!(frame.pixel(26, HEIGHT - 8), 6, "ammo tens digit 4");
    // Health 75%: ones 5 → patch 7 at 76..90, tens 7 → patch 9, percent
    // patch at 48..62 (draw_percent puts it left of the digit group).
    assert_eq!(frame.pixel(86, HEIGHT - 8), 7, "health ones digit 5");
    assert_eq!(frame.pixel(72, HEIGHT - 8), 9, "health tens digit 7");
    assert_eq!(
        frame.pixel(48, HEIGHT - 8),
        SKIN.percent,
        "the percent patch"
    );
    // Armor 50: ones 0 → patch 2 at 207..221, tens 5 → patch 7.
    assert_eq!(frame.pixel(217, HEIGHT - 8), 2, "armor ones digit 0");
    assert_eq!(frame.pixel(203, HEIGHT - 8), 7, "armor tens digit 5");
    // An untouched slot (frags area, 138..152 with no state) stays background.
    assert_eq!(frame.pixel(140, HEIGHT - 8), SKIN.background);
}

#[test]
fn arms_and_keys_render_at_the_vanilla_slots() {
    let mut frame = Frame::new();
    bar().draw(&mut frame);
    // Weapons 2 and 4 owned (arms indices 0 and 3); the yellow key held.
    let state = StatusBarState {
        arms: [true, false, false, true, false, false],
        keys: [false, true, false],
        ..StatusBarState::default()
    };
    bar().draw_state(&mut frame, &state);
    // The ARMS background box at ST_ARMSBGX 104, ST_ARMSBGY 168.
    assert_eq!(frame.pixel(104, 168), SKIN.arms_bg, "the ARMS box");
    // Arms digit for weapon 2 at 111, 172; weapon 5 at 111, 182.
    assert_eq!(frame.pixel(111, 174), SKIN.arms_digits[0], "arms 2");
    assert_eq!(frame.pixel(123, 174), SKIN.background, "arms 3 not owned");
    assert_eq!(frame.pixel(111, 184), SKIN.arms_digits[3], "arms 5");
    // The yellow key box at 239, 181 (8 wide, 5 tall).
    assert_eq!(frame.pixel(240, 182), SKIN.key_icons[1], "yellow key");
    assert_eq!(frame.pixel(240, 172), SKIN.background, "no blue key");
}
