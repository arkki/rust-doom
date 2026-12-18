//! The HUD text layer: `hu_lib.c`'s text-line drawing and the message
//! overlay (`HUlib_SText` + the `HU_Ticker` timeout). Font patches are
//! ids the caller resolves — the fixture font assigns one id per char
//! (`HU_FONTSTART` '!' .. `HU_FONTEND` '_'), and a real WAD's
//! STCFN033..STCFN095 lumps resolve through the same structure.

use doom_core::tables::TICRATE;
use doom_render::Frame;
use doom_render::frame::{HEIGHT, WIDTH};

/// `HU_FONTSTART`/`HU_FONTEND`: the printable range '!'..'_'.
pub const HU_FONTSTART: u8 = b'!';
pub const HU_FONTEND: u8 = b'_';
/// `HU_FONTSIZE`.
pub const HU_FONTSIZE: usize = (HU_FONTEND - HU_FONTSTART + 1) as usize;
/// `HU_MSGX`/`HU_MSGY`.
pub const HU_MSGX: i32 = 0;
pub const HU_MSGY: i32 = 0;
/// `HU_MSGHEIGHT`: message lines in the overlay ring.
pub const HU_MSGHEIGHT: usize = 1;
/// `HU_MSGTIMEOUT`.
pub const HU_MSGTIMEOUT: u32 = 4 * TICRATE as u32;

/// The font: patch ids per char index (0 = '!'). The fixture font gives
/// every patch the same 7-pixel box; real `patch_t` widths replace it
/// when the WAD-backed font lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HuFont {
    /// Patch id of char `HU_FONTSTART + i`.
    pub base: u8,
    /// The uniform patch box width (7 until real patches are read).
    pub patch_width: i32,
}

impl HuFont {
    /// A fixture font: char c → `base + (c - '!')`.
    pub fn sequential(base: u8) -> HuFont {
        HuFont {
            base,
            patch_width: 7,
        }
    }

    /// The patch id for a char in range, `None` outside '!'..'_'.
    pub fn id(&self, c: u8) -> Option<u8> {
        if (HU_FONTSTART..=HU_FONTEND).contains(&c) {
            Some(self.base + (c - HU_FONTSTART))
        } else {
            None
        }
    }
}

/// Port of `HUlib_drawTextLine`: uppercase; chars in font range draw
/// their patch (breaking the line before crossing the screen edge);
/// spaces and out-of-range chars advance 4. Returns the final x.
pub fn draw_text_line(frame: &mut Frame, font: &HuFont, x: i32, y: i32, text: &str) -> i32 {
    let mut x = x;
    for ch in text.chars() {
        let c = ch.to_ascii_uppercase() as u8;
        match font.id(c) {
            Some(id) => {
                let w = font.patch_width;
                if x + w > WIDTH as i32 {
                    break;
                }
                draw_patch_box(frame, id, x, y, w, 7);
                x += w;
            }
            None => {
                x += 4;
                if x >= WIDTH as i32 {
                    break;
                }
            }
        }
    }
    x
}

/// Draws a bounded patch box clipped to the frame.
fn draw_patch_box(frame: &mut Frame, id: u8, x: i32, y: i32, w: i32, h: i64) {
    for dy in 0..h {
        let row = y as i64 + dy;
        if row < 0 || row >= HEIGHT as i64 || x < 0 || x >= WIDTH as i32 {
            continue;
        }
        let span = (w as i64).min(WIDTH as i64 - x as i64).max(0) as usize;
        frame.draw_span(row as usize, x as usize, id, span);
    }
}

/// The message overlay: `hu_stext_t` (a ring of `HU_MSGHEIGHT` lines)
/// plus the visibility flag and counter from `HU_Ticker`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MessageOverlay {
    /// The ring, newest at index 0 (the vanilla ring rotates `cl`; the
    /// draw order is newest first either way).
    lines: Vec<String>,
    on: bool,
    counter: u32,
}

impl MessageOverlay {
    pub fn new() -> MessageOverlay {
        MessageOverlay {
            lines: Vec::new(),
            on: false,
            counter: 0,
        }
    }

    /// Port of `HUlib_addMessageToSText`: prefix + message as the new
    /// newest line, overlay on, timeout armed.
    pub fn add_message(&mut self, prefix: Option<&str>, msg: &str) {
        let mut line = String::new();
        if let Some(prefix) = prefix {
            line.push_str(prefix);
        }
        line.push_str(msg);
        if self.lines.len() == HU_MSGHEIGHT {
            self.lines.pop();
        }
        self.lines.insert(0, line);
        self.on = true;
        self.counter = HU_MSGTIMEOUT;
    }

    /// Port of `HU_Ticker`'s timeout: counts down to 0, then off.
    pub fn tick(&mut self) {
        if self.counter != 0 {
            self.counter -= 1;
            if self.counter == 0 {
                self.on = false;
            }
        }
    }

    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Port of `HUlib_drawSText`: newest line first at HU_MSGX/MSGY,
    /// stepping down one row per older line (the vanilla ring draws
    /// `HU_MSGHEIGHT` lines at the same slot; the fixture font box is
    /// 7 tall, so one row per line keeps them distinguishable).
    pub fn draw(&self, frame: &mut Frame, font: &HuFont) {
        if !self.on {
            return;
        }
        for (i, line) in self.lines.iter().enumerate() {
            let y = HU_MSGY + i as i32 * 9;
            draw_text_line(frame, font, HU_MSGX, y, line);
        }
    }
}

/// One constant the port needs: `SCREENWIDTH` re-exported for callers.
pub fn screen_width() -> usize {
    WIDTH
}
