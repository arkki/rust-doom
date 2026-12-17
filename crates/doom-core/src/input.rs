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

use crate::keys::{
    KEY_DOWNARROW, KEY_LEFTARROW, KEY_PAUSE, KEY_RALT, KEY_RCTRL, KEY_RIGHTARROW, KEY_RSHIFT,
    KEY_UPARROW,
};

// Original tables and constants from `g_game.c`.
const NUM_KEYS: usize = 256;
const SLOW_TURN_TICS: i32 = 6;
/// forwardmove[2]: walk, run (fixed_t values, effectively small ints).
const FORWARD_MOVE: [i32; 2] = [0x19, 0x32];
/// sidemove[2]: walk, run.
const SIDE_MOVE: [i32; 2] = [0x18, 0x28];
/// angleturn[3]: slow, medium, fast.
const ANGLE_TURN: [i16; 3] = [640, 1280, 320];
/// MAXPLMOVE == forwardmove[1].
const MAX_PL_MOVE: i32 = FORWARD_MOVE[1];

// Default bindings from `m_controls.c`.
const KEY_SPEED: u32 = KEY_RSHIFT;
const KEY_STRAFE: u32 = KEY_RALT;
const KEY_FIRE: u32 = KEY_RCTRL;
const KEY_USE: u32 = b' ' as u32;
const KEY_STRAFELEFT: u32 = b',' as u32;
const KEY_STRAFERIGHT: u32 = b'.' as u32;
// Mouse buttons: 0 fire, 1 strafe, 2 forward, 3 speed; the rest unbound
// (-1 in the original), read as false.
const MOUSEB_FIRE: i32 = 0;
const MOUSEB_STRAFE: i32 = 1;
const MOUSEB_SPEED: i32 = 3;
const MOUSEB_TURNLEFT: i32 = -1;
const MOUSEB_TURNRIGHT: i32 = -1;
const MOUSEB_STRAFELEFT: i32 = -1;
const MOUSEB_STRAFERIGHT: i32 = -1;
// Joy buttons: 0 fire, 1 strafe, 2 speed, 3 use; the rest unbound.
const JOYB_FIRE: i32 = 0;
const JOYB_STRAFE: i32 = 1;
const JOYB_SPEED: i32 = 2;
const JOYB_USE: i32 = 3;
const JOYB_STRAFELEFT: i32 = -1;
const JOYB_STRAFERIGHT: i32 = -1;

/// Accumulated input state, port of the game-side globals in `g_game.c`
/// (`gamekeydown`, mouse and joystick accumulators, double-click state).
///
/// Owned by the game; the platform layer never touches it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputState {
    keys: [bool; NUM_KEYS],
    mouse_buttons: [bool; 4],
    joy_buttons: [bool; 8],
    mouse_x: i32,
    mouse_y: i32,
    joy_x: i32,
    joy_y: i32,
    joy_strafe: i32,
    mouse_sensitivity: i32,
    turnheld: i32,
    dclicks: i32,
    dclick_state: bool,
    dclick_time: i32,
    dclicks2: i32,
    dclick_state2: bool,
    dclick_time2: i32,
    send_pause: bool,
}

impl Default for InputState {
    fn default() -> Self {
        InputState {
            keys: [false; NUM_KEYS],
            mouse_buttons: [false; 4],
            joy_buttons: [false; 8],
            mouse_x: 0,
            mouse_y: 0,
            joy_x: 0,
            joy_y: 0,
            joy_strafe: 0,
            mouse_sensitivity: 5,
            turnheld: 0,
            dclicks: 0,
            dclick_state: false,
            dclick_time: 0,
            dclicks2: 0,
            dclick_state2: false,
            dclick_time2: 0,
            send_pause: false,
        }
    }
}

impl InputState {
    pub fn new() -> InputState {
        InputState::default()
    }

    /// Folds one event into the held-input state; port of the event switch
    /// in `G_BuildTiccmd`'s surroundings (`D_ProcessEvents` body).
    pub fn handle_event(&mut self, event: Event) {
        match event {
            Event::KeyDown { key, ascii: _ } => {
                if key == KEY_PAUSE {
                    self.send_pause = true;
                } else if (key as usize) < NUM_KEYS {
                    self.keys[key as usize] = true;
                }
            }
            Event::KeyUp { key } => {
                if (key as usize) < NUM_KEYS {
                    self.keys[key as usize] = false;
                }
            }
            Event::Mouse { buttons, x, y } => {
                self.set_mouse_buttons(buttons);
                self.mouse_x = x * (self.mouse_sensitivity + 5) / 10;
                self.mouse_y = y * (self.mouse_sensitivity + 5) / 10;
            }
            Event::Joystick {
                buttons,
                x,
                y,
                strafe,
                ..
            } => {
                self.set_joy_buttons(buttons);
                self.joy_x = x;
                self.joy_y = y;
                self.joy_strafe = strafe;
            }
            Event::Quit => {}
        }
    }

    fn set_mouse_buttons(&mut self, bitfield: u32) {
        for (index, slot) in self.mouse_buttons.iter_mut().enumerate() {
            *slot = bitfield & (1 << index) != 0;
        }
    }

    fn set_joy_buttons(&mut self, bitfield: u32) {
        for (index, slot) in self.joy_buttons.iter_mut().enumerate() {
            *slot = bitfield & (1 << index) != 0;
        }
    }

    /// Reads a mouse button through its configured binding; unbound
    /// (negative in the original) reads as false.
    fn mouse_bind(&self, binding: i32) -> bool {
        binding >= 0 && self.mouse_buttons[binding as usize]
    }

    /// Reads a joystick button through its configured binding.
    fn joy_bind(&self, binding: i32) -> bool {
        binding >= 0 && self.joy_buttons[binding as usize]
    }

    /// Builds this tick's command from held input; port of `G_BuildTiccmd`.
    ///
    /// `in_level` mirrors the `gamestate == GS_LEVEL` guard around the
    /// double-click-to-use logic. Weapon-change keys are not yet bound;
    /// they arrive with the player state in M3.
    pub fn build_command(&mut self, in_level: bool) -> TickCommand {
        let mut cmd = TickCommand::default();
        let key = |keys: &[bool; NUM_KEYS], k: u32| keys[k as usize];

        let strafe = key(&self.keys, KEY_STRAFE)
            || self.mouse_bind(MOUSEB_STRAFE)
            || self.joy_bind(JOYB_STRAFE);
        let speed = key(&self.keys, KEY_SPEED)
            || self.mouse_bind(MOUSEB_SPEED)
            || self.joy_bind(JOYB_SPEED);

        let turning = self.joy_x != 0
            || key(&self.keys, KEY_RIGHTARROW)
            || key(&self.keys, KEY_LEFTARROW)
            || self.mouse_bind(MOUSEB_TURNLEFT)
            || self.mouse_bind(MOUSEB_TURNRIGHT);
        if turning {
            self.turnheld += 1; // ticdup == 1 in single-player v1
        } else {
            self.turnheld = 0;
        }
        let tspeed = if self.turnheld < SLOW_TURN_TICS {
            2
        } else {
            speed as usize
        };

        let mut forward: i32 = 0;
        let mut side: i32 = 0;

        if strafe {
            if key(&self.keys, KEY_RIGHTARROW) || self.mouse_bind(MOUSEB_TURNRIGHT) {
                side += SIDE_MOVE[speed as usize];
            }
            if key(&self.keys, KEY_LEFTARROW) || self.mouse_bind(MOUSEB_TURNLEFT) {
                side -= SIDE_MOVE[speed as usize];
            }
            if self.joy_x > 0 {
                side += SIDE_MOVE[speed as usize];
            }
            if self.joy_x < 0 {
                side -= SIDE_MOVE[speed as usize];
            }
        } else {
            if key(&self.keys, KEY_RIGHTARROW) || self.mouse_bind(MOUSEB_TURNRIGHT) {
                cmd.angle_turn -= ANGLE_TURN[tspeed];
            }
            if key(&self.keys, KEY_LEFTARROW) || self.mouse_bind(MOUSEB_TURNLEFT) {
                cmd.angle_turn += ANGLE_TURN[tspeed];
            }
            if self.joy_x > 0 {
                cmd.angle_turn -= ANGLE_TURN[tspeed];
            }
            if self.joy_x < 0 {
                cmd.angle_turn += ANGLE_TURN[tspeed];
            }
        }

        if key(&self.keys, KEY_UPARROW) {
            forward += FORWARD_MOVE[speed as usize];
        }
        if key(&self.keys, KEY_DOWNARROW) {
            forward -= FORWARD_MOVE[speed as usize];
        }
        if self.joy_y < 0 {
            forward += FORWARD_MOVE[speed as usize];
        }
        if self.joy_y > 0 {
            forward -= FORWARD_MOVE[speed as usize];
        }

        if key(&self.keys, KEY_STRAFELEFT)
            || self.joy_bind(JOYB_STRAFELEFT)
            || self.mouse_bind(MOUSEB_STRAFELEFT)
        {
            side -= SIDE_MOVE[speed as usize];
        }
        if key(&self.keys, KEY_STRAFERIGHT)
            || self.joy_bind(JOYB_STRAFERIGHT)
            || self.mouse_bind(MOUSEB_STRAFERIGHT)
        {
            side += SIDE_MOVE[speed as usize];
        }
        if self.joy_strafe < 0 {
            side -= SIDE_MOVE[speed as usize];
        }
        if self.joy_strafe > 0 {
            side += SIDE_MOVE[speed as usize];
        }

        // cmd->chatchar stays zero until chat mode lands with the HUD (M5).

        if key(&self.keys, KEY_FIRE) || self.mouse_bind(MOUSEB_FIRE) || self.joy_bind(JOYB_FIRE) {
            cmd.buttons |= BT_ATTACK;
        }
        if key(&self.keys, KEY_USE) || self.joy_bind(JOYB_USE) || self.mouse_bind(-1) {
            cmd.buttons |= BT_USE;
            self.dclicks = 0;
        }

        // Mouse double-click-to-use; the original keeps this inside the
        // `gamestate == GS_LEVEL` branch.
        if in_level {
            let bstrafe = self.mouse_bind(MOUSEB_STRAFE) || self.joy_bind(JOYB_STRAFE);
            if bstrafe != self.dclick_state && self.dclick_time > 1 {
                self.dclick_state = bstrafe;
                if self.dclick_state {
                    self.dclicks += 1;
                }
                if self.dclicks == 2 {
                    cmd.buttons |= BT_USE;
                    self.dclicks = 0;
                } else {
                    self.dclick_time = 0;
                }
            } else {
                self.dclick_time += 1;
                if self.dclick_time > 20 {
                    self.dclicks = 0;
                    self.dclick_state = false;
                }
            }
            let bstrafe2 = self.mouse_bind(MOUSEB_STRAFE) || self.joy_bind(JOYB_STRAFE);
            if bstrafe2 != self.dclick_state2 && self.dclick_time2 > 1 {
                self.dclick_state2 = bstrafe2;
                if self.dclick_state2 {
                    self.dclicks2 += 1;
                }
                if self.dclicks2 == 2 {
                    cmd.buttons |= BT_USE;
                    self.dclicks2 = 0;
                } else {
                    self.dclick_time2 = 0;
                }
            } else {
                self.dclick_time2 += 1;
                if self.dclick_time2 > 20 {
                    self.dclicks2 = 0;
                    self.dclick_state2 = false;
                }
            }
        }

        forward += self.mouse_y;
        if strafe {
            side += self.mouse_x * 2;
        } else {
            cmd.angle_turn -= (self.mouse_x * 0x8) as i16;
        }
        self.mouse_x = 0;
        self.mouse_y = 0;

        forward = forward.clamp(-MAX_PL_MOVE, MAX_PL_MOVE);
        side = side.clamp(-MAX_PL_MOVE, MAX_PL_MOVE);
        cmd.forward_move = forward as i8;
        cmd.side_move = side as i8;

        if self.send_pause {
            self.send_pause = false;
            cmd.buttons = BT_SPECIAL | BTS_PAUSE;
        }

        cmd
    }
}
