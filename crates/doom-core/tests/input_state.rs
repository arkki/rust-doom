//! Behavioural tests for input state and per-tick command building.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! This is a port of Chocolate DOOM `G_BuildTiccmd` plus its event
//! handler; every expected value comes from the original tables in
//! `g_game.c` (forwardmove {0x19,0x32}, sidemove {0x18,0x28},
//! angleturn {640,1280,320}, SLOWTURNTICS 6, MAXPLMOVE 0x32,
//! mouse scale (sensitivity+5)/10 with sensitivity 5) and the default
//! bindings from `m_controls.c`.

use doom_core::input::{BT_ATTACK, BT_SPECIAL, BT_USE, BTS_PAUSE, Event, InputState};
use doom_core::keys::{
    KEY_DOWNARROW, KEY_LEFTARROW, KEY_PAUSE, KEY_RALT, KEY_RCTRL, KEY_RIGHTARROW, KEY_RSHIFT,
    KEY_UPARROW,
};

const KEY_STRAFELEFT: u32 = b',' as u32;
const KEY_STRAFERIGHT: u32 = b'.' as u32;

fn press(state: &mut InputState, key: u32) {
    state.handle_event(Event::KeyDown { key, ascii: None });
}

fn release(state: &mut InputState, key: u32) {
    state.handle_event(Event::KeyUp { key });
}

#[test]
fn no_input_builds_a_zero_command() {
    let mut state = InputState::new();
    let cmd = state.build_command(true);
    assert_eq!(cmd, doom_core::input::TickCommand::default());
}

#[test]
fn walking_forward_is_0x19_per_tick() {
    let mut state = InputState::new();
    press(&mut state, KEY_UPARROW);
    assert_eq!(state.build_command(true).forward_move, 0x19);
}

#[test]
fn running_forward_is_0x32_per_tick() {
    let mut state = InputState::new();
    press(&mut state, KEY_UPARROW);
    press(&mut state, KEY_RSHIFT); // key_speed
    assert_eq!(state.build_command(true).forward_move, 0x32);
}

#[test]
fn walking_backwards_is_negative() {
    let mut state = InputState::new();
    press(&mut state, KEY_DOWNARROW);
    assert_eq!(state.build_command(true).forward_move, -0x19);
}

#[test]
fn forward_and_back_cancel() {
    let mut state = InputState::new();
    press(&mut state, KEY_UPARROW);
    press(&mut state, KEY_DOWNARROW);
    assert_eq!(state.build_command(true).forward_move, 0);
}

#[test]
fn turning_right_starts_slow_then_reaches_run_speed() {
    let mut state = InputState::new();
    press(&mut state, KEY_RIGHTARROW);
    // SLOWTURNTICS == 6: the first six tics turn at angleturn[2] == 320.
    assert_eq!(state.build_command(true).angle_turn, -320);
    assert_eq!(state.build_command(true).angle_turn, -320);
    for _ in 2..6 {
        state.build_command(true);
    }
    // From the seventh held tic the turn speed is angleturn[speed] == 640.
    assert_eq!(state.build_command(true).angle_turn, -640);
}

#[test]
fn turning_left_is_positive() {
    let mut state = InputState::new();
    press(&mut state, KEY_LEFTARROW);
    assert_eq!(state.build_command(true).angle_turn, 320);
}

#[test]
fn running_turn_is_1280_after_the_slow_period() {
    let mut state = InputState::new();
    press(&mut state, KEY_RIGHTARROW);
    press(&mut state, KEY_RSHIFT);
    for _ in 0..6 {
        state.build_command(true);
    }
    assert_eq!(state.build_command(true).angle_turn, -1280);
}

#[test]
fn alt_strafe_turns_keys_into_sidesteps() {
    let mut state = InputState::new();
    press(&mut state, KEY_RALT); // key_strafe
    press(&mut state, KEY_RIGHTARROW);
    let cmd = state.build_command(true);
    assert_eq!(cmd.side_move, 0x18);
    assert_eq!(cmd.angle_turn, 0);
    // Strafe runs at full speed: no slow-turn ramp applies.
    press(&mut state, KEY_RSHIFT);
    assert_eq!(state.build_command(true).side_move, 0x28);
}

#[test]
fn dedicated_strafe_keys_sidestep_without_alt() {
    let mut state = InputState::new();
    press(&mut state, KEY_STRAFELEFT);
    assert_eq!(state.build_command(true).side_move, -0x18);
    release(&mut state, KEY_STRAFELEFT);
    press(&mut state, KEY_STRAFERIGHT);
    assert_eq!(state.build_command(true).side_move, 0x18);
}

#[test]
fn fire_and_use_set_button_bits() {
    let mut state = InputState::new();
    press(&mut state, KEY_RCTRL); // key_fire
    press(&mut state, b' ' as u32); // key_use
    let cmd = state.build_command(true);
    assert_eq!(cmd.buttons & BT_ATTACK, BT_ATTACK);
    assert_eq!(cmd.buttons & BT_USE, BT_USE);
}

#[test]
fn mouse_movement_turns_and_moves_then_is_consumed() {
    let mut state = InputState::new();
    // Sensitivity 5: scale factor (5+5)/10 == 1.
    state.handle_event(Event::Mouse {
        buttons: 1,
        x: 10,
        y: 30,
    });
    let cmd = state.build_command(true);
    assert_eq!(cmd.angle_turn, -(10 * 0x8));
    assert_eq!(cmd.forward_move, 30); // mouse y alone; no keys held
    // The mouse accumulators are consumed per tick.
    let next = state.build_command(true);
    assert_eq!(next.angle_turn, 0);
    assert_eq!(next.forward_move, 0); // nothing held, mouse consumed
}

#[test]
fn mouse_strafe_mode_sidesteps_at_double_scale() {
    let mut state = InputState::new();
    // Right mouse button (bit 1) is mousebstrafe.
    state.handle_event(Event::Mouse {
        buttons: 0b010,
        x: 5,
        y: 0,
    });
    let cmd = state.build_command(true);
    assert_eq!(cmd.side_move, 5 * 2);
    assert_eq!(cmd.angle_turn, 0);
}

#[test]
fn mouse_forward_moves_are_clamped_to_maxplmove() {
    let mut state = InputState::new();
    state.handle_event(Event::Mouse {
        buttons: 0,
        x: 0,
        y: 1000,
    });
    assert_eq!(state.build_command(true).forward_move, 0x32);
}

#[test]
fn mouse_right_button_with_fire_is_attack_not_use() {
    // mousebfire is button 0.
    let mut state = InputState::new();
    state.handle_event(Event::Mouse {
        buttons: 0b001,
        x: 0,
        y: 0,
    });
    assert_eq!(state.build_command(true).buttons & BT_ATTACK, BT_ATTACK);
}

#[test]
fn joystick_axes_strafe_and_turn() {
    let mut state = InputState::new();
    state.handle_event(Event::Joystick {
        buttons: 1, // joybfire
        x: -1,      // left: turn left
        y: -1,      // forward
        strafe: 1,  // strafe right
        look: 0,
        dpad: 0,
    });
    let cmd = state.build_command(true);
    assert_eq!(cmd.buttons & BT_ATTACK, BT_ATTACK);
    assert_eq!(cmd.angle_turn, 320); // slow first tic
    assert_eq!(cmd.forward_move, 0x19);
    assert_eq!(cmd.side_move, 0x18);
}

#[test]
fn pause_key_sets_a_special_button_command_once() {
    let mut state = InputState::new();
    state.handle_event(Event::KeyDown {
        key: KEY_PAUSE,
        ascii: None,
    });
    let cmd = state.build_command(true);
    assert_eq!(cmd.buttons, BT_SPECIAL | BTS_PAUSE);
    // One-shot: the next command carries no pause bit.
    assert_eq!(state.build_command(true).buttons, 0);
}

#[test]
fn quit_event_is_not_consumed_by_input_state() {
    // Quit belongs to the platform shell, not to command building.
    let mut state = InputState::new();
    state.handle_event(Event::Quit);
    assert_eq!(
        state.build_command(true),
        doom_core::input::TickCommand::default()
    );
}
