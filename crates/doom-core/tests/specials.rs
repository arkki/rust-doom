//! Behavioural tests for the specials engine: doors, teleport, exit, lift.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! Ports `p_doors.c`, `p_plats.c`, `p_spec.c`, `p_telept.c`: the DR door
//! special 1 (use), the S1 exit special 11 (use), the SR lift special 62
//! (use), and the W1 teleport special 39 (cross). Values come from the
//! upstream constants: VDOORSPEED 2, VDOORWAIT 150, PLATSPEED*4, wait
//! 3*35, and the open height = lowest surrounding ceiling - 4.

use doom_core::fixed::{FRACUNIT, Fixed};
use doom_core::game::Game;
use doom_core::input::TickCommand;
use doom_core::mobj::{MFlags, MobjSpawn};
use doom_core::tables::Angle;
use doom_wad::{WadArchive, WadSet};

fn fixture(name: &str) -> WadSet {
    let path = format!("{}/../../assets/tests/{name}", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(&path).unwrap();
    let iwad = WadArchive::from_bytes(&bytes).unwrap();
    WadSet::from_archives(vec![iwad]).unwrap()
}

fn spawn_player_at(
    game: &mut Game,
    x: i32,
    y: i32,
    angle: Angle,
) -> doom_core::arena::Handle<doom_core::mobj::Mobj> {
    let handle = game.spawn_mobj(
        Fixed(x * FRACUNIT),
        Fixed(y * FRACUNIT),
        angle,
        MobjSpawn {
            radius: Fixed(16 * FRACUNIT),
            height: Fixed(56 * FRACUNIT),
            flags: MFlags(MFlags::SOLID | MFlags::SHOOTABLE),
            ..MobjSpawn::default()
        },
    );
    game.mobj_mut(handle).unwrap().player = true;
    handle
}

fn spawn_player(
    game: &mut Game,
    x: i32,
    y: i32,
) -> doom_core::arena::Handle<doom_core::mobj::Mobj> {
    spawn_player_at(game, x, y, Angle(0))
}

fn run_ticks(game: &mut Game, n: usize) {
    let commands = vec![TickCommand::default()];
    for _ in 0..n {
        game.tick(&commands);
    }
}

#[test]
fn dr_door_opens_waits_and_closes() {
    let set = fixture("door.wad");
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let player = spawn_player_at(&mut game, 60, 64, Angle(0)); // 52 units from the door line
    // Face east at the door line (x=112, within USERANGE) and use it:
    // P_UseLines computes the intercept side itself.
    game.use_lines(player);
    // Ceiling starts at 0 (closed), rises at 2 units/tic; pastdest is
    // detected on the tick after the ceiling reaches the top, exactly
    // like T_VerticalDoor (open completes at tick 63).
    assert_eq!(game.level().sectors[1].ceiling_height, Fixed(0));
    run_ticks(&mut game, 63);
    assert_eq!(
        game.level().sectors[1].ceiling_height,
        Fixed(124 * FRACUNIT)
    );
    // Waits VDOORWAIT == 150 tics at the top, then closes at 2/tic.
    run_ticks(&mut game, 150);
    assert_eq!(
        game.level().sectors[1].ceiling_height,
        Fixed(124 * FRACUNIT)
    );
    run_ticks(&mut game, 63);
    assert_eq!(game.level().sectors[1].ceiling_height, Fixed(0));
}

#[test]
fn dr_door_retrigger_while_closing_reopens() {
    let set = fixture("door.wad");
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let player = spawn_player_at(&mut game, 60, 64, Angle(0)); // 52 units from the door line
    game.use_lines(player);
    run_ticks(&mut game, 63 + 150 + 10); // open, wait, closing for 10 tics
    let mid_close = game.level().sectors[1].ceiling_height;
    assert!(mid_close.0 > 0 && mid_close.0 < 124 * FRACUNIT);
    // Retrigger: a closing door goes back up.
    game.use_lines(player);
    run_ticks(&mut game, 70);
    assert_eq!(
        game.level().sectors[1].ceiling_height,
        Fixed(124 * FRACUNIT)
    );
}

#[test]
fn teleport_moves_the_player_to_the_destination() {
    let set = fixture("teleport.wad");
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    // The map's player start is west of the teleporter line; vanilla
    // teleports only when the line is crossed from its front side, so
    // walk EAST to WEST over it.
    let player = game.player_mobj().expect("map spawns a player start");
    // The cross fires when a landing straddles the line: at x=64 the
    // player's box (48..80) straddles it with the side flipped.
    for x in [96, 80, 64] {
        game.try_move(player, Fixed(x * FRACUNIT), Fixed(64 * FRACUNIT));
    }
    run_ticks(&mut game, 1);
    let mobj = game.mobj(player).unwrap();
    // The destination thing sits at (192, 64); z snaps to the floor.
    assert_eq!(mobj.x, Fixed(192 * FRACUNIT));
    assert_eq!(mobj.y, Fixed(64 * FRACUNIT));
    assert_eq!(mobj.z, Fixed(0));
    // W1: the line's special is consumed.
    assert_eq!(game.level().lines[5].special, 0);
}

#[test]
fn exit_switch_sets_the_exit_flag() {
    let set = fixture("switch.wad");
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let player = spawn_player(&mut game, 200, 64);
    // Face east: the exit switch is the east wall (linedef 1, special 11),
    // 56 units away, within USERANGE.
    game.use_lines(player);
    assert!(game.exit_requested(), "S1 exit level");
    assert!(!game.exit_requested(), "the exit flag is one-shot");
}

#[test]
fn sr_lift_lowers_waits_and_raises() {
    let set = fixture("lift.wad");
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let player = spawn_player_at(&mut game, 128, 64, Angle(0x8000_0000)); // facing west at the lift line
    // The player stands on the platform (floor 64); face west at the
    // platform's west edge line 7 (special 62) and use it.
    game.use_lines(player);
    // Lowers at PLATSPEED*4 = 4 units/tic from 64 to the lowest
    // surrounding floor (0): 16 tics.
    run_ticks(&mut game, 16);
    assert_eq!(game.level().sectors[1].floor_height, Fixed(0));
    // Waits 3 * 35 = 105 tics, then raises back.
    run_ticks(&mut game, 105);
    assert_eq!(game.level().sectors[1].floor_height, Fixed(0));
    run_ticks(&mut game, 17);
    assert_eq!(game.level().sectors[1].floor_height, Fixed(64 * FRACUNIT));
}
