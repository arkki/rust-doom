//! Key codes, ported verbatim from Chocolate DOOM `doomkeys.h`
//! (GPL-2.0-or-later). Codes are US-layout positions, independent of the
//! keyboard layout the user has.

pub const KEY_RIGHTARROW: u32 = 0xae;
pub const KEY_LEFTARROW: u32 = 0xac;
pub const KEY_UPARROW: u32 = 0xad;
pub const KEY_DOWNARROW: u32 = 0xaf;
pub const KEY_ESCAPE: u32 = 27;
pub const KEY_ENTER: u32 = 13;
pub const KEY_TAB: u32 = 9;
pub const KEY_BACKSPACE: u32 = 0x7f;
pub const KEY_PAUSE: u32 = 0xff;
pub const KEY_EQUALS: u32 = 0x3d;
pub const KEY_MINUS: u32 = 0x2d;
pub const KEY_RSHIFT: u32 = 0x80 + 0x36;
pub const KEY_RCTRL: u32 = 0x80 + 0x1d;
pub const KEY_RALT: u32 = 0x80 + 0x38;
pub const KEY_LALT: u32 = KEY_RALT;
