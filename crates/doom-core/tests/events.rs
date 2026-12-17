//! Behavioural tests for the engine-neutral event and tick command types.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! Values follow Chocolate DOOM: `d_event.h` for the event kinds and button
//! bits, `doomkeys.h` for key codes, `g_game.c`'s `ticcmd_t` for the
//! command layout.

use doom_core::input::{
    BT_ATTACK, BT_CHANGE, BT_SPECIAL, BT_USE, BT_WEAPONMASK, Event, TickCommand,
};
use doom_core::keys::{KEY_DOWNARROW, KEY_RIGHTARROW, KEY_UPARROW};

#[test]
fn button_bits_match_the_original() {
    assert_eq!(BT_ATTACK, 1);
    assert_eq!(BT_USE, 2);
    assert_eq!(BT_CHANGE, 4);
    assert_eq!(BT_SPECIAL, 128);
    // Weapon mask: bits 3..5 hold the weapon number.
    assert_eq!(BT_WEAPONMASK, 8 + 16 + 32);
}

#[test]
fn key_codes_match_the_original() {
    assert_eq!(KEY_UPARROW, 0xad);
    assert_eq!(KEY_DOWNARROW, 0xaf);
    assert_eq!(KEY_RIGHTARROW, 0xae);
}

#[test]
fn a_new_tick_command_is_all_zero() {
    let cmd = TickCommand::default();
    assert_eq!(cmd.forward_move, 0);
    assert_eq!(cmd.side_move, 0);
    assert_eq!(cmd.angle_turn, 0);
    assert_eq!(cmd.chat_char, 0);
    assert_eq!(cmd.buttons, 0);
}

#[test]
fn tick_command_fields_round_trip() {
    // signed-char moves: the original multiplies these by 2048 units.
    let cmd = TickCommand {
        forward_move: -128,
        side_move: 127,
        angle_turn: -320,
        chat_char: b'A',
        buttons: BT_USE,
    };
    assert_eq!(cmd.forward_move, -128);
    assert_eq!(cmd.side_move, 127);
    assert_eq!(cmd.angle_turn, -320);
    assert_eq!(cmd.chat_char, b'A');
    assert_eq!(cmd.buttons, BT_USE);
}

#[test]
fn events_carry_key_codes_and_mouse_state() {
    let down = Event::KeyDown {
        key: KEY_UPARROW,
        ascii: Some('w'),
    };
    match down {
        Event::KeyDown { key, ascii } => {
            assert_eq!(key, KEY_UPARROW);
            assert_eq!(ascii, Some('w'));
        }
        _ => panic!("wrong variant"),
    }
    let up = Event::KeyUp { key: KEY_DOWNARROW };
    assert!(matches!(up, Event::KeyUp { key: KEY_DOWNARROW }));
    let mouse = Event::Mouse {
        buttons: 0b011,
        x: -7,
        y: 3,
    };
    match mouse {
        Event::Mouse { buttons, x, y } => {
            assert_eq!(buttons, 0b011); // left + right held
            assert_eq!(x, -7);
            assert_eq!(y, 3);
        }
        _ => panic!("wrong variant"),
    }
    assert!(matches!(Event::Quit, Event::Quit));
}

#[test]
fn events_are_serialisable_plain_data() {
    // Events cross the platform boundary as plain data (ADR decision 8).
    let events: Vec<Event> = vec![
        Event::KeyDown {
            key: KEY_UPARROW,
            ascii: None,
        },
        Event::KeyUp { key: KEY_UPARROW },
        Event::Mouse {
            buttons: 1,
            x: 2,
            y: 3,
        },
        Event::Joystick {
            buttons: 0,
            x: -1,
            y: 0,
            strafe: 4,
            look: 0,
            dpad: 0,
        },
        Event::Quit,
    ];
    let cloned = events.clone();
    assert_eq!(events, cloned);
}
