//! Status bar skin and view: a port of `st_lib.c`'s number/background
//! drawing over a skin of patch indices (the fixture skin carries the
//! patch ids the renderer resolves; real WAD skins resolve STBAR/STTNUM
//! lumps the same way).

use crate::frame::{Frame, HEIGHT, WIDTH};

/// `ST_HEIGHT` from `st_stuff.h`.
pub const ST_HEIGHT: usize = 32;
/// Digit patch width in the vanilla status bar.
pub const DIGIT_WIDTH: i32 = 14;
/// `ST_ARMSXSPACE` (the arms digits' horizontal pitch).
pub const DIGIT_WIDTH_ODD: i32 = 12;
/// `ST_ARMSYSPACE` (the arms digits' vertical pitch).
pub const DIGIT_HEIGHT_ODD: i32 = 10;

/// The skin: patch ids resolved by the caller (fixtures pass the ids of
/// the generated status-bar patches).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusBarSkin {
    /// The 320×32 background patch (`STBAR`).
    pub background: u8,
    /// Digits 0..9 (`STTNUM0`..`STTNUM9`).
    pub digits: [u8; 10],
    /// The percent symbol (`STTPRCNT`).
    pub percent: u8,
    /// The minus sign (`STTMINUS`).
    pub minus: u8,
    /// The ARMS background box (`ARMSBOX`).
    pub arms_bg: u8,
    /// The small yellow digits for weapons 2..7 (`STYSNUM2`..`STYSNUM7`).
    pub arms_digits: [u8; 6],
    /// The key boxes (blue, yellow, red — `STKEYS0`..`STKEYS2`).
    pub key_icons: [u8; 3],
}

/// The read-only status-bar state: the widgets' game fields (the
/// `player_t` fields `ST_drawWidgets` reads). Weapon/arms/keys fields
/// arrive with their ports; the numeric widgets wire first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StatusBarState {
    pub health: i32,
    pub armor: i32,
    /// Ready-weapon ammo (`w_ready`).
    pub ammo: i32,
    /// Weapons 2..7 owned (`weaponowned`, the `w_arms` widgets).
    pub arms: [bool; 6],
    /// Key boxes held (`keyboxes[0..3]`: blue, yellow, red).
    pub keys: [bool; 3],
}

/// Draws the status bar into the bottom `ST_HEIGHT` rows of a frame.
pub struct StatusBarView {
    skin: StatusBarSkin,
    /// The screen row of the bar's top (`200 - ST_HEIGHT` by default).
    top: usize,
}

impl StatusBarView {
    pub fn new(skin: StatusBarSkin, top: usize) -> StatusBarView {
        StatusBarView { skin, top }
    }

    /// Draws the background patch across the bar's rows.
    pub fn draw(&self, frame: &mut Frame) {
        let top = self.top;
        for y in top..HEIGHT {
            for x in 0..WIDTH {
                // fill_span-equivalent: one patch pixel per screen pixel,
                // the fixture skin's background is a solid index.
                frame.draw_span(y, x, self.skin.background, 1);
            }
        }
    }

    /// Port of `ST_drawWidgets`'s numeric widgets at the vanilla slot
    /// coordinates: ammo at `ST_AMMOX` 44, health percent at `ST_HEALTHX`
    /// 90, armor percent at `ST_ARMORX` 221, all at `ST_AMMOY` 171 with
    /// width 3 (`ST_AMMOWIDTH`/`ST_HEALTHWIDTH`/`ST_ARMORWIDTH`).
    pub fn draw_state(&self, frame: &mut Frame, state: &StatusBarState) {
        self.draw_num(frame, 44, state.ammo, 3, 0);
        self.draw_percent(frame, 90, state.health, 3, 0);
        self.draw_percent(frame, 221, state.armor, 3, 0);
        // STlib_updateBinIcon(&w_armsbg): the ARMS box label.
        self.draw_box(frame, self.skin.arms_bg, 104, 168, 12, 12);
        // STlib_updateMultIcon(&w_arms[i]): ST_ARMSX+(i%3)*ST_ARMSXSPACE,
        // ST_ARMSY+(i/3)*ST_ARMSYSPACE.
        for (i, owned) in state.arms.iter().enumerate() {
            if *owned {
                let x = 111 + (i % 3) as i32 * DIGIT_WIDTH_ODD;
                let y = 172 + (i / 3) as i32 * DIGIT_HEIGHT_ODD;
                self.draw_box(frame, self.skin.arms_digits[i], x, y, 7, 7);
            }
        }
        // STlib_updateMultIcon(&w_keyboxes[i]): ST_KEY0X/0Y + 10-row steps.
        for (i, held) in state.keys.iter().enumerate() {
            if *held {
                let y = 171 + i as i32 * 10;
                self.draw_box(frame, self.skin.key_icons[i], 239, y, 8, 5);
            }
        }
    }

    /// Port of `STlib_drawNum`: right-aligned digits at `x` (the vanilla
    /// slot's right edge), `width` digit slots, drawing from the ones
    /// place leftward. Negatives clamp to the width's minimum (−9 for
    /// width 2, −99 for width 3) and draw the minus patch.
    pub fn draw_num(&self, frame: &mut Frame, x: i32, number: i32, width: u32, _colormap: u8) {
        let mut num = number;
        let neg = num < 0;
        if neg {
            if width == 2 && num < -9 {
                num = -9;
            } else if width == 3 && num < -99 {
                num = -99;
            }
            num = -num;
        }
        let digit_width = DIGIT_WIDTH as i64;
        let x_digit = x - width as i32 * DIGIT_WIDTH;
        // Vanilla copies the background region over the number area
        // first (V_CopyRect from the backing screen); with a solid skin
        // background the same effect is a repaint of the region.
        let region_left = x_digit.max(0) as usize;
        let region_width =
            (width as i64 * digit_width).min(WIDTH as i64 - region_left as i64) as usize;
        for y in self.top..HEIGHT {
            frame.draw_span(y, region_left, self.skin.background, region_width);
        }
        if neg {
            // The minus patch draws at x - 8 after the digits.
            self.draw_patch(frame, self.skin.minus, x_digit - 8);
        }
        let mut x_right = x;
        if num == 0 {
            self.draw_patch(frame, self.skin.digits[0], x_right - DIGIT_WIDTH);
        }
        while num != 0 {
            x_right -= DIGIT_WIDTH;
            let digit = (num % 10) as usize;
            self.draw_patch(frame, self.skin.digits[digit], x_right);
            num /= 10;
        }
        if neg {
            self.draw_patch(frame, self.skin.minus, x_digit - 8);
        }
        let _ = digit_width;
    }

    /// Port of the vanilla percent number: digits then the percent patch
    /// at the left edge of the number area.
    pub fn draw_percent(&self, frame: &mut Frame, x: i32, number: i32, width: u32, colormap: u8) {
        self.draw_num(frame, x, number, width, colormap);
        // The percent patch draws just left of the number area, at the
        // leftmost digit slot's x: x - width*DIGIT_WIDTH.
        self.draw_patch(frame, self.skin.percent, x - width as i32 * DIGIT_WIDTH);
    }

    /// Draws a bounded patch box clipped to the frame (the small arms
    /// and key widgets, unlike the full-height digit patches).
    fn draw_box(&self, frame: &mut Frame, id: u8, x: i32, y: i32, w: i64, h: i64) {
        for dy in 0..h {
            let row = y as i64 + dy;
            if row < 0 || row >= HEIGHT as i64 || x < 0 {
                continue;
            }
            let left = x as usize;
            let span = w.min(WIDTH as i64 - left as i64).max(0) as usize;
            frame.draw_span(row as usize, left, id, span);
        }
    }

    /// Draws a digit/symbol patch: in the real game a `patch_t` blit; the
    /// skin carries ids and the fixture skin's digits draw as their id
    /// value repeated over the patch's 14×14 box (see the fixture
    /// generator's PATCH1 pattern).
    fn draw_patch(&self, frame: &mut Frame, id: u8, x: i32) {
        if x < 0 {
            return;
        }
        for y in self.top..HEIGHT {
            frame.draw_span(y, x as usize, id, 14);
        }
    }
}
