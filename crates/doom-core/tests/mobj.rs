//! Behavioural tests for the mobj data model and spawning.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! Ports `p_mobj.c`'s spawn semantics: spawn z comes from the subsector's
//! sector floor (or ceiling for `MF_SPAWNCEILING`), the mobj joins the
//! game's arena, and stale handles never resolve.

use doom_core::fixed::{FRACUNIT, Fixed};
use doom_core::game::{Game, SaveError};
use doom_core::input::TickCommand;
use doom_core::mobj::{MFlags, MobjSpawn};
use doom_core::tables::Angle;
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

fn spawn_imp(game: &mut Game, x: i32, y: i32) -> doom_core::arena::Handle<doom_core::mobj::Mobj> {
    game.spawn_mobj(
        Fixed(x * FRACUNIT),
        Fixed(y * FRACUNIT),
        doom_core::tables::Angle(0),
        MobjSpawn {
            radius: Fixed(20 * FRACUNIT),
            height: Fixed(56 * FRACUNIT),
            flags: MFlags(MFlags::SOLID | MFlags::SHOOTABLE),
            ..MobjSpawn::default()
        },
    )
}

#[test]
fn flag_bits_match_the_original() {
    assert_eq!(MFlags::SOLID, 2);
    assert_eq!(MFlags::SHOOTABLE, 4);
    assert_eq!(MFlags::NOSECTOR, 8);
    assert_eq!(MFlags::NOBLOCKMAP, 16);
    assert_eq!(MFlags::SPAWNCEILING, 256);
    assert_eq!(MFlags::NOGRAVITY, 512);
    assert_eq!(MFlags::CORPSE, 0x100_000);
    assert_eq!(MFlags::COUNTKILL, 0x400_000);
}

#[test]
fn spawn_places_z_on_the_floor() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let handle = spawn_imp(&mut game, 128, 64);
    let mobj = game.mobj(handle).expect("spawned");
    assert_eq!(mobj.x, Fixed(128 * FRACUNIT));
    assert_eq!(mobj.y, Fixed(64 * FRACUNIT));
    // Room floor is 0; spawn z = floorz (p_mobj.c: mobj->z = mobj->floorz).
    assert_eq!(mobj.z, Fixed(0));
    assert_eq!(mobj.floor_z, Fixed(0));
    assert_eq!(mobj.ceiling_z, Fixed(128 * FRACUNIT));
    assert_eq!(mobj.radius, Fixed(20 * FRACUNIT));
    assert_eq!(mobj.height, Fixed(56 * FRACUNIT));
}

#[test]
fn spawn_ceiling_hangs_from_the_ceiling() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let handle = game.spawn_mobj(
        Fixed(128 * FRACUNIT),
        Fixed(64 * FRACUNIT),
        doom_core::tables::Angle(0),
        MobjSpawn {
            radius: Fixed(20 * FRACUNIT),
            height: Fixed(56 * FRACUNIT),
            flags: MFlags(MFlags::SOLID),
            // The caller passes the sentinel, like P_SpawnMapThing does.
            z: Some(Fixed(doom_core::mobj::ON_CEILING_Z)),
        },
    );
    // p_mobj.c: z = ceilingz - info->height.
    let mobj = game.mobj(handle).unwrap();
    assert_eq!(mobj.z, Fixed(128 * FRACUNIT) - Fixed(56 * FRACUNIT));
}

#[test]
fn removal_invalidates_the_handle() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let handle = spawn_imp(&mut game, 128, 64);
    assert_eq!(game.mobj_count(), 1);
    let removed = game.remove_mobj(handle);
    assert!(removed.is_some());
    assert_eq!(game.mobj(handle), None);
    assert_eq!(game.mobj_count(), 0);
}

#[test]
fn ticks_do_not_move_stationary_mobjs() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let handle = spawn_imp(&mut game, 128, 64);
    let commands = vec![TickCommand::default()];
    game.tick(&commands);
    game.tick(&commands);
    let mobj = game.mobj(handle).unwrap();
    assert_eq!(mobj.x, Fixed(128 * FRACUNIT));
    assert_eq!(mobj.y, Fixed(64 * FRACUNIT));
}

#[test]
fn mobjs_are_part_of_the_serialised_state() {
    // The save format carries the arena: index order, with generations.
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let a = spawn_imp(&mut game, 128, 64);
    spawn_imp(&mut game, 64, 96);
    game.remove_mobj(a); // slot 0 is free with generation 1
    let c = spawn_imp(&mut game, 192, 32); // reuses slot 0
    let mut saved = Vec::new();
    game.save_dynamic(&mut saved);

    let mut restored = Game::load_level(&set, "MAP01").unwrap();
    restored.restore_dynamic(&saved).expect("restores");
    assert_eq!(restored.mobj_count(), game.mobj_count());
    // The reused slot keeps its generation: the old handle stays stale in
    // the restored game too.
    assert!(
        restored.mobj(handle_of_same_slot(a, c)).is_none(),
        "stale generation must not resolve after restore"
    );
    let mobj = restored.mobj(c).unwrap();
    assert_eq!(mobj.x, Fixed(192 * FRACUNIT));
}

fn handle_of_same_slot(
    old: doom_core::arena::Handle<doom_core::mobj::Mobj>,
    new: doom_core::arena::Handle<doom_core::mobj::Mobj>,
) -> doom_core::arena::Handle<doom_core::mobj::Mobj> {
    assert_eq!(old.index(), new.index());
    assert_ne!(old.generation(), new.generation());
    old
}

#[test]
fn restore_rejects_incompatible_mobj_payloads() {
    // A save whose mobj payload is truncated fails cleanly.
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    spawn_imp(&mut game, 128, 64);
    let mut saved = Vec::new();
    game.save_dynamic(&mut saved);
    saved.truncate(saved.len() - 1);
    let mut restored = Game::load_level(&set, "MAP01").unwrap();
    assert!(matches!(
        restored.restore_dynamic(&saved),
        Err(SaveError::Truncated)
    ));
}

// ------------------------------------------------- thing position linking

#[test]
fn spawned_mobjs_join_their_sector_thing_list() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let a = spawn_imp(&mut game, 64, 64);
    let b = spawn_imp(&mut game, 192, 32);
    // Both are in sector 0 (the fixture room is one sector).
    let list: Vec<_> = game.sector_things(0).collect();
    assert!(list.contains(&a) && list.contains(&b));
    // MF_NOSECTOR mobjs stay out of every sector list.
    let ghost = game.spawn_mobj(
        Fixed(64 * 65_536),
        Fixed(96 * 65_536),
        Angle(0),
        MobjSpawn {
            radius: Fixed(16 * 65_536),
            height: Fixed(56 * 65_536),
            flags: MFlags(MFlags::SOLID | MFlags::NOSECTOR),
            ..MobjSpawn::default()
        },
    );
    assert!(!game.sector_things(0).any(|h| h == ghost));
    // Removal unlinks: P_UnsetThingPosition runs before the mobj goes.
    game.remove_mobj(b);
    assert!(!game.sector_things(0).any(|h| h == b));
    assert!(game.sector_things(0).any(|h| h == a));
}

#[test]
fn spawned_mobjs_join_their_blockmap_block() {
    use doom_core::level::{block_column, block_row};
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let a = spawn_imp(&mut game, 128, 64);
    // Centre block: (128 + 128) >> 7 = 2, (64 + 128) >> 7 = 1.
    let (org_x, org_y) = game.level().blockmap_origin();
    let column = block_column(Fixed(128 * 65_536), org_x);
    let row = block_row(Fixed(64 * 65_536), org_y);
    assert!(game.block_things(column, row).any(|h| h == a));
    // A different block does not contain it.
    assert!(!game.block_things(column + 1, row).any(|h| h == a));
    // MF_NOBLOCKMAP mobjs stay out of every block.
    let ghost = game.spawn_mobj(
        Fixed(128 * 65_536),
        Fixed(64 * 65_536),
        Angle(0),
        MobjSpawn {
            radius: Fixed(16 * 65_536),
            height: Fixed(56 * 65_536),
            flags: MFlags(MFlags::SOLID | MFlags::NOBLOCKMAP),
            ..MobjSpawn::default()
        },
    );
    assert!(!game.block_things(column, row).any(|h| h == ghost));
}

#[test]
fn thing_links_survive_a_save_round_trip() {
    let set = one_room();
    let mut game = Game::load_level(&set, "MAP01").unwrap();
    let a = spawn_imp(&mut game, 128, 64);
    spawn_imp(&mut game, 64, 96);
    let mut saved = Vec::new();
    game.save_dynamic(&mut saved);
    let mut restored = Game::load_level(&set, "MAP01").unwrap();
    restored.restore_dynamic(&saved).unwrap();
    // The sector list still reaches the restored mobj.
    assert!(restored.sector_things(0).any(|h| h == a));
}
