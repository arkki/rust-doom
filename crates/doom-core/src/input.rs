//! Engine-neutral events and per-tick player commands (ADR 0001, decisions
//! 8 and 3). The platform layer translates raw device input into `Event`
//! values; the game drains them once per tick, offers them to the menu
//! first, and folds what remains into input state that builds one
//! `TickCommand` per player. The simulation sees only these types — never a
//! keyboard or a window.

/// Button/action bits, ported from `d_event.h`.
pub const BT_ATTACK: u8 = 1;
pub const BT_USE: u8 = 2;
pub const BT_CHANGE: u8 = 4;
pub const BT_WEAPONSHIFT: u32 = 3;
pub const BT_WEAPONMASK: u8 = (8 + 16 + 32) as u8;
pub const BT_SPECIAL: u8 = 128;
pub const BT_SPECIALMASK: u8 = 3;
pub const BTS_PAUSE: u8 = 1;
pub const BTS_SAVEGAME: u8 = 2;
pub const BTS_SAVEMASK: u8 = (4 + 8 + 16) as u8;
pub const BTS_SAVESHIFT: u32 = 2;

/// An engine-neutral input event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Key press. `key` is a US-layout `doomkeys.h` position; `ascii` is the
    /// layout-dependent character, if the key has one.
    KeyDown { key: u32, ascii: Option<char> },
    /// Key release.
    KeyUp { key: u32 },
    /// Mouse movement. `buttons` is a bitfield of held buttons
    /// (bit 0 left, bit 1 right, bit 2 middle); `x` turns, `y` moves.
    Mouse { buttons: u32, x: i32, y: i32 },
    /// Joystick state: held buttons bitfield and axis values.
    Joystick {
        buttons: u32,
        x: i32,
        y: i32,
        strafe: i32,
        look: i32,
        dpad: i32,
    },
    /// The user closed the window.
    Quit,
}

/// One player's command for one tick; port of `ticcmd_t` (the DOOM fields;
/// Strife/Heretic extras and the netgame consistency byte are not used).
///
/// Movement values are the original's signed-char units: the simulation
/// multiplies `forward_move`/`side_move` by its movement speed constants,
/// and `angle_turn` by `<<16` into an `Angle` delta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TickCommand {
    /// Forward/backward movement, -128..=127.
    pub forward_move: i8,
    /// Left/right strafe movement, -128..=127.
    pub side_move: i8,
    /// Turn delta in `Angle >> 16` units.
    pub angle_turn: i16,
    /// Character typed into chat mode, if any.
    pub chat_char: u8,
    /// `BT_*` button bits.
    pub buttons: u8,
}
