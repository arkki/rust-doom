//! Behavioural tests for player think and mobj movement (p_user.c,
//! p_mobj.c).
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! Values from the originals: thrust `move*2048` against the fine tables,
//! `MAXMOVE 30*FRACUNIT`, `STOPSPEED 0x1000`, `FRICTION 0xe800`,
//! `GRAVITY` 1 unit/tic (2 on the first zero-momentum tic),
//! `VIEWHEIGHT 41*FRACUNIT`.

use doom_core::fixed::{FRACUNIT, Fixed};
use doom_core::game::Game;
use doom_core::input::TickCommand;
use doom_core::mobj::{MFlags, MobjSpawn};
use doom_core::tables::{ANG90, Angle};
use doom_wad::{WadArchive, WadSet};

fn one_room() -> WadSet {
    let path = format!(
        "{}/../../assets/tests/one-room.wad",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(&path).unwrap();
    let iwad = WadArchive::from_bytes(&bytes).unwrap();
    WadSet::from_archives(vec![iwad]).unwrap()
}

fn cmd(forward: i8, side: i8, turn: i16, use_pressed: bool) -> TickCommand {
    TickCommand {
        forward_move: forward,
        side_move: side,
        angle_turn: turn,
        chat_char: 0,
        buttons: u32::from(use_pressed) as u8 * 2, // BT_USE
    }
}

#[test]
fn forward_command_thrusts_and_moves_east() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let player = game.player_mobj().expect("player start");
    // P_Thrust: momx += mul(25 * 2048, finecosine[0]); the mobj thinker
    // then applies the momentum through P_TryMove steps.
    game.tick(&[cmd(25, 0, 0, false)]);
    let x = game.mobj(player).unwrap().x.0;
    assert!(x > 0, "moved east, got {x}");
}

#[test]
fn angle_turn_rotates_the_player() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let player = game.player_mobj().expect("player start");
    game.tick(&[cmd(0, 0, 320, false)]);
    // angle += 320 << 16 (wrapping Angle arithmetic).
    assert_eq!(
        game.mobj(player).unwrap().angle,
        Angle((320u32 << 16) & 0xFFFF_FFFF)
    );
}

#[test]
fn walking_into_a_wall_stops_at_the_radius() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let player = game.player_mobj().expect("player start");
    // Face east (angle 0), walk 30 ticks: wall at x=256, radius 16.
    for _ in 0..30 {
        game.tick(&[cmd(25, 0, 0, false)]);
    }
    let x = game.mobj(player).unwrap().x;
    assert!(
        x <= Fixed((256 - 16) * FRACUNIT),
        "blocked by the east wall: {x:?}"
    );
}

#[test]
fn use_button_is_edge_triggered() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let player = game.player_mobj().expect("player start");
    // Hold use for three ticks facing the partition line (no special on
    // it, so the only observable is that held use fires once): drive it
    // through a door line instead — use the door fixture's player.
    let _ = player;
    let path = format!("{}/../../assets/tests/door.wad", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap();
    let iwad = WadArchive::from_bytes(&bytes).unwrap();
    let set = WadSet::from_archives(vec![iwad]).unwrap();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let player = game.player_mobj().expect("player start");
    // The map player start faces the door trigger line.
    game.tick(&[cmd(0, 0, 0, true)]);
    game.tick(&[cmd(0, 0, 0, true)]);
    game.tick(&[cmd(0, 0, 0, true)]);
    // One use fired: the door opened for a while, then closed again.
    // Wait out the full cycle (63 + 150 + 63) and check the door ended
    // closed — a held use would have kept reopening it.
    for _ in 0..63 + 150 + 65 {
        game.tick(&[cmd(0, 0, 0, true)]);
    }
    assert_eq!(game.level().sectors[1].ceiling_height, Fixed(0));
}

#[test]
fn gravity_pulls_an_airborne_mobj_down() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    // Spawn at an explicit height above the floor.
    let mobj = game.spawn_mobj(
        Fixed(128 * FRACUNIT),
        Fixed(64 * FRACUNIT),
        Angle(0),
        MobjSpawn {
            radius: Fixed(16 * FRACUNIT),
            height: Fixed(56 * FRACUNIT),
            flags: MFlags(0),
            z: Some(Fixed(40 * FRACUNIT)),
        },
    );
    game.tick(&[TickCommand::default()]);
    // momz -= GRAVITY*2 on the first zero-momentum tic, then z += momz.
    assert!(game.mobj(mobj).unwrap().z.0 < Fixed(40 * FRACUNIT).0);
    // After enough ticks it rests on the floor.
    for _ in 0..30 {
        game.tick(&[TickCommand::default()]);
    }
    assert_eq!(game.mobj(mobj).unwrap().z, Fixed(0));
    assert_eq!(game.mobj(mobj).unwrap().mom_z, Fixed(0));
}

#[test]
fn momentum_friction_stops_the_player() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let player = game.player_mobj().unwrap();
    game.tick(&[cmd(25, 0, 0, false)]);
    // Release the controls; FRICTION 0xe800 per tick brings it to rest.
    for _ in 0..40 {
        game.tick(&[TickCommand::default()]);
    }
    let mobj = game.mobj(player).unwrap();
    assert_eq!(mobj.mom_x, Fixed(0));
    assert_eq!(mobj.mom_y, Fixed(0));
}

#[test]
fn player_view_sits_at_viewheight() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let player = game.player_mobj().unwrap();
    game.tick(&[TickCommand::default()]);
    // P_CalcHeight: viewz = mo->z + viewheight (floor 0, height 41).
    let player_state = game.players()[0].clone();
    assert_eq!(player_state.view_z, Fixed(41 * FRACUNIT));
}

#[test]
fn turning_changes_the_walk_direction() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let player = game.player_mobj().unwrap();
    // Turn exactly north: angle_turn units are Angle >> 16, so ANG90 is
    // one tick of angle_turn = 16384.
    game.tick(&[cmd(0, 0, 16384, false)]);
    assert_eq!(game.mobj(player).unwrap().angle.0, 0x4000_0000);
    game.tick(&[cmd(25, 0, 0, false)]);
    let mobj = game.mobj(player).unwrap();
    assert!(mobj.y.0 > 0, "walked north");
    assert!(mobj.x.0.abs() - (128 * FRACUNIT) <= 1, "no east drift");
}
