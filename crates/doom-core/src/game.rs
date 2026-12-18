//! The `Game` shell: level, tick counter, RNG state, serialisation.
//!
//! Time enters only through the tick count (ADR 0001, decisions 2 and 3):
//! the platform decides when a tick is due and hands over one
//! `TickCommand` per player. Everything mutable lives here; static level
//! data is rebuilt from the WAD on load and on restore, so the dynamic
//! serialisation stays small. The format below is the prototype for the
//! real save format (ADR 0003); it stores authored state only.

use crate::arena::{Arena, Handle};
use crate::fixed::{FRACUNIT, Fixed};
use crate::input::TickCommand;
use crate::level::{BlockCursor, Level, LevelError, build_level, point_in_subsector};
use crate::mobj::{MFlags, Mobj, MobjSpawn, ON_CEILING_Z, ON_FLOOR_Z};
use crate::rng::Rng;
use crate::tables::{ANG90, Angle};
use doom_wad::WadSet;

/// Line flags from `doomdata.h`.
pub const ML_BLOCKING: u16 = 1;
pub const ML_BLOCKMONSTERS: u16 = 2;
/// `MT_TELEPORTMAN` (index from `MT_PLAYER = 0`).
pub const MT_TELEPORTMAN: u16 = 41;
/// `VDOORSPEED`: 2 units/tic.
pub const VDOOR_SPEED: Fixed = Fixed(2 * 65_536);
/// `VDOORWAIT`: 150 tics.
pub const VDOOR_WAIT: u32 = 150;
/// `PLATSPEED * 4` for `downWaitUpStay` lifts.
pub const LIFT_SPEED: Fixed = Fixed(4 * 65_536);
/// `TICRATE * PLATWAIT`: 105 tics.
pub const LIFT_WAIT: u32 = 105;

/// Door kinds, port of `vldoor_e` (the ones the fixtures exercise first).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorKind {
    Normal,
    Open,
}

/// Port of `vldoor_t`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoorThinker {
    pub kind: DoorKind,
    pub sector: u16,
    /// -1 closing, 0 waiting, 1 opening.
    pub direction: i32,
    pub speed: Fixed,
    pub top_wait: u32,
    pub top_countdown: u32,
    pub top_height: Fixed,
}

/// Plat states, port of `plat_e`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatStatus {
    Up,
    Down,
    Waiting,
    InStasis,
}

/// Port of `plat_t` (the `downWaitUpStay` lift).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatThinker {
    pub sector: u16,
    pub speed: Fixed,
    pub low: Fixed,
    pub high: Fixed,
    pub wait: u32,
    pub count: u32,
    pub status: PlatStatus,
    pub crush: bool,
}

/// The thinker list, port of the `thinkercap` chain — an enum instead of C
/// action function pointers (ADR 0001, decision 4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Thinker {
    Door(DoorThinker),
    Plat(PlatThinker),
    /// The mobj thinker: `P_MobjThinker` runs for every mobj.
    Mobj(Handle<Mobj>),
}

/// `result_e` from `T_MovePlane`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveResult {
    Ok,
    PastDest,
    Crushed,
}

/// `MAXMOVE` from `p_local.h`.
pub const MAX_MOVE: Fixed = Fixed(30 * 65_536);
/// `STOPSPEED` from `p_mobj.c`.
pub const STOP_SPEED: Fixed = Fixed(0x1000);
/// `FRICTION` from `p_mobj.c`.
pub const FRICTION: Fixed = Fixed(0xe800);
/// `GRAVITY` from `p_local.h`.
pub const GRAVITY: Fixed = Fixed(65_536);
/// `VIEWHEIGHT` from `p_local.h`.
pub const MAX_BOB: Fixed = Fixed(0x100000);
pub const VIEW_HEIGHT: Fixed = Fixed(41 * 65_536);

/// Port of `player_t` (the movement-relevant fields; weapons/powers arrive
/// with their ports).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Player {
    pub mo: Handle<Mobj>,
    /// Last tick's command (`player->cmd`).
    pub cmd: TickCommand,
    pub view_z: Fixed,
    pub view_height: Fixed,
    pub bob: Fixed,
    pub health: i32,
    pub usedown: bool,
    pub attackdown: bool,
}

// Thinkers carry their sector in their payloads (Door/Plat) or via the
// mobj arena (Mobj); the removal path matches per variant.

/// The working state of one `P_CheckPosition` run, returned alongside the
/// verdict instead of living in globals.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PositionCheck {
    pub floor_z: Fixed,
    pub ceiling_z: Fixed,
    pub drop_off_z: Fixed,
    pub ceiling_line: Option<u16>,
    pub float_ok: bool,
    pub special_hits: Vec<u16>,
    pub subsector: u16,
}

/// Serialisation failures of the dynamic-state prototype.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveError {
    /// The magic signature does not match this engine's format.
    BadMagic,
    /// The format version is not one this build reads.
    UnsupportedVersion(u8),
    /// The data ends before the payload is complete.
    Truncated,
    /// The payload contradicts itself (e.g. arena indices out of order).
    Corrupt,
}

/// Magic and version of the dynamic-state prototype.
const MAGIC: [u8; 4] = *b"DMD1";
const VERSION: u8 = 1;

/// Everything mutable in a running game. Grows with M3: players, mobjs,
/// thinkers, movers, sound commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameState {
    tick: u32,
    rng: Rng,
    /// Set by the S1 exit special (`G_ExitLevel`), one-shot on read.
    exit_level: bool,
}

/// A loaded game: validated level plus mutable state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    level: Level,
    state: GameState,
    mobjs: Arena<Mobj>,
    /// The thinker chain, port of `thinkercap`.
    thinkers: Arena<Thinker>,
    /// Per-sector mover link, port of `sector_t::specialdata`.
    sector_specialdata: Vec<Option<Handle<Thinker>>>,
    /// The players (single-player v1).
    players: Vec<Player>,
    /// Heads of the sector thing lists, port of `sector_t::thinglist`.
    sector_thing_heads: Vec<Option<Handle<Mobj>>>,
    /// Heads of the blockmap thing lists, flattened (column-major).
    block_thing_heads: Vec<Option<Handle<Mobj>>>,
    /// Queue of crossed special lines from `P_TryMove`.
    pending_line_crosses: Vec<(u16, u32, Handle<Mobj>)>,
    /// The mobj currently acting (use/teleport), like the vanilla globals.
    teleport_candidate: Option<Handle<Mobj>>,
    /// The single player's mobj, when spawned.
    player_mobj: Option<Handle<Mobj>>,
}

impl Game {
    /// Builds the level from the WAD set and starts fresh state.
    ///
    /// Port of `P_SpawnMapThing` (staged): player starts and teleport
    /// destinations spawn as mobjs now; monsters and items arrive with
    /// their behaviour ports.
    pub fn load_level(set: &WadSet, map: &str) -> Result<Game, LevelError> {
        let level = build_level(set, map)?;
        let sector_count = level.sectors.len();
        let block_count = (level.blockmap.columns as usize) * (level.blockmap.rows as usize);
        let mut game = Game {
            sector_thing_heads: vec![None; sector_count],
            block_thing_heads: vec![None; block_count],
            level,
            state: GameState {
                tick: 0,
                rng: Rng::new(),
                exit_level: false,
            },
            mobjs: Arena::new(),
            thinkers: Arena::new(),
            sector_specialdata: vec![None; sector_count],
            players: Vec::new(),
            pending_line_crosses: Vec::new(),
            teleport_candidate: None,
            player_mobj: None,
        };
        // Map things: player starts and teleport destinations.
        let things = game.level.things.clone();
        for thing in &things {
            let x = Fixed((i32::from(thing.x)) << 16);
            let y = Fixed((i32::from(thing.y)) << 16);
            let angle = Angle((u32::from(thing.angle)) << 16);
            match thing.thing_type {
                1 => {
                    // MT_PLAYER start.
                    let handle = game.spawn_mobj(
                        x,
                        y,
                        angle,
                        MobjSpawn {
                            radius: Fixed(16 * FRACUNIT),
                            height: Fixed(56 * FRACUNIT),
                            flags: MFlags(MFlags::SOLID | MFlags::SHOOTABLE),
                            ..MobjSpawn::default()
                        },
                    );
                    game.mobj_mut(handle).unwrap().player = true;
                    game.players.push(Player {
                        mo: handle,
                        cmd: TickCommand::default(),
                        view_z: Fixed(0),
                        view_height: VIEW_HEIGHT,
                        bob: Fixed(0),
                        health: 100,
                        usedown: false,
                        attackdown: false,
                    });
                    game.player_mobj = Some(handle);
                }
                14 => {
                    // MT_TELEPORTMAN: the teleport destination.
                    let handle = game.spawn_mobj(
                        x,
                        y,
                        angle,
                        MobjSpawn {
                            radius: Fixed(20 * FRACUNIT),
                            height: Fixed(16 * FRACUNIT),
                            flags: MFlags(0),
                            ..MobjSpawn::default()
                        },
                    );
                    game.mobj_mut(handle).unwrap().type_id = MT_TELEPORTMAN;
                }
                _ => {}
            }
        }
        Ok(game)
    }

    /// Spawns a mobj; port of `P_SpawnMobj`'s placement: z comes from the
    /// subsector's sector floor, or hangs from the ceiling with
    /// `MF_SPAWNCEILING`, or the explicit spawn z (`ON_FLOOR_Z` /
    /// `ON_CEILING_Z` sentinels included).
    pub fn spawn_mobj(
        &mut self,
        x: Fixed,
        y: Fixed,
        angle: Angle,
        spawn: MobjSpawn,
    ) -> Handle<Mobj> {
        let subsector = point_in_subsector(&self.level, x, y);
        let sector = self.level.ssector_sectors[subsector as usize] as usize;
        let floor_z = self.level.sectors[sector].floor_height;
        let ceiling_z = self.level.sectors[sector].ceiling_height;
        let z = match spawn.z {
            None => floor_z,
            Some(z) if z.0 == ON_FLOOR_Z => floor_z,
            Some(z) if z.0 == ON_CEILING_Z => ceiling_z - spawn.height,
            Some(z) => z,
        };
        let handle = self.mobjs.insert(Mobj {
            x,
            y,
            z,
            floor_z,
            ceiling_z,
            radius: spawn.radius,
            height: spawn.height,
            angle,
            flags: spawn.flags,
            mom_x: Fixed(0),
            mom_y: Fixed(0),
            mom_z: Fixed(0),
            type_id: 0,
            player: false,
            subsector,
            sector: 0,
            snext: None,
            sprev: None,
            block: None,
            bnext: None,
            bprev: None,
        });
        // Port of P_SetThingPosition at spawn.
        self.set_thing_position(handle);
        // Every mobj is also a thinker (vanilla P_AddThinker).
        self.thinkers.insert(Thinker::Mobj(handle));
        handle
    }

    /// Port of `P_SetThingPosition`: links a mobj into its sector's thing
    /// list and the centre block's thing list, honouring `MF_NOSECTOR` and
    /// `MF_NOBLOCKMAP`.
    pub fn set_thing_position(&mut self, handle: Handle<Mobj>) {
        // Sector list.
        if !self
            .mobjs
            .get(handle)
            .expect("live handle")
            .flags
            .any(MFlags::NOSECTOR)
        {
            let subsector = self.mobjs.get(handle).unwrap().subsector;
            let sector = self.level.ssector_sectors[subsector as usize] as usize;
            let previous = self.sector_thing_heads[sector];
            self.mobjs.get_mut(handle).unwrap().snext = previous;
            if let Some(prev_head) = previous {
                self.mobjs.get_mut(prev_head).unwrap().sprev = Some(handle);
            }
            self.mobjs.get_mut(handle).unwrap().sector = sector as u16;
            self.sector_thing_heads[sector] = Some(handle);
        }
        // Block list.
        if !self
            .mobjs
            .get(handle)
            .expect("live handle")
            .flags
            .any(MFlags::NOBLOCKMAP)
        {
            let (x, y) = {
                let mobj = self.mobjs.get(handle).unwrap();
                (mobj.x, mobj.y)
            };
            let (org_x, org_y) = self.level.blockmap_origin();
            let column = crate::level::block_column(x, org_x) as usize;
            let row = crate::level::block_row(y, org_y) as usize;
            if column < self.level.blockmap.columns as usize
                && row < self.level.blockmap.rows as usize
            {
                let index = row * self.level.blockmap.columns as usize + column;
                let previous = self.block_thing_heads[index];
                self.mobjs.get_mut(handle).unwrap().bnext = previous;
                if let Some(prev_head) = previous {
                    self.mobjs.get_mut(prev_head).unwrap().bprev = Some(handle);
                }
                self.mobjs.get_mut(handle).unwrap().block = Some(index as u32);
                self.block_thing_heads[index] = Some(handle);
            }
        }
    }

    /// Port of `P_UnsetThingPosition`: unlinks from both lists.
    pub fn unset_thing_position(&mut self, handle: Handle<Mobj>) {
        let mobj = match self.mobjs.get(handle) {
            Some(mobj) => *mobj,
            None => return,
        };
        if !mobj.flags.any(MFlags::NOSECTOR) {
            if let Some(next) = mobj.snext {
                self.mobjs.get_mut(next).unwrap().sprev = mobj.sprev;
            }
            if let Some(previous) = mobj.sprev {
                self.mobjs.get_mut(previous).unwrap().snext = mobj.snext;
            } else if (mobj.sector as usize) < self.sector_thing_heads.len() {
                self.sector_thing_heads[mobj.sector as usize] = mobj.snext;
            }
        }
        if !mobj.flags.any(MFlags::NOBLOCKMAP) {
            if let Some(next) = mobj.bnext {
                self.mobjs.get_mut(next).unwrap().bprev = mobj.bprev;
            }
            if let Some(previous) = mobj.bprev {
                self.mobjs.get_mut(previous).unwrap().bnext = mobj.bnext;
            } else if let Some(block) = mobj.block {
                self.block_thing_heads[block as usize] = mobj.bnext;
            }
        }
    }

    /// Iterates the handles in a sector's thing list.
    pub fn sector_things<'a>(&'a self, sector: u16) -> impl Iterator<Item = Handle<Mobj>> + 'a {
        let mut current = self
            .sector_thing_heads
            .get(sector as usize)
            .copied()
            .flatten();
        std::iter::from_fn(move || {
            let handle = current?;
            current = self.mobjs.get(handle).and_then(|m| m.snext);
            Some(handle)
        })
    }

    /// Iterates the handles in a block's thing list.
    pub fn block_things<'a>(
        &'a self,
        column: u16,
        row: u16,
    ) -> impl Iterator<Item = Handle<Mobj>> + 'a {
        let columns = self.level.blockmap.columns as usize;
        let index = row as usize * columns + column as usize;
        let mut current = self.block_thing_heads.get(index).copied().flatten();
        std::iter::from_fn(move || {
            let handle = current?;
            current = self.mobjs.get(handle).and_then(|m| m.bnext);
            Some(handle)
        })
    }

    /// Removes a mobj, invalidating its handle.
    ///
    /// `P_UnsetThingPosition` runs first, so both lists stay intact.
    pub fn remove_mobj(&mut self, handle: Handle<Mobj>) -> Option<Mobj> {
        self.unset_thing_position(handle);
        self.mobjs.remove(handle)
    }

    /// A live mobj by handle, `None` for stale handles.
    pub fn mobj(&self, handle: Handle<Mobj>) -> Option<&Mobj> {
        self.mobjs.get(handle)
    }

    /// Number of live mobjs.
    pub fn mobj_count(&self) -> usize {
        self.mobjs.len()
    }

    /// Whether the S1 exit special has fired; reading consumes the flag
    /// (`G_ExitLevel` is one-shot).
    pub fn exit_requested(&mut self) -> bool {
        std::mem::take(&mut self.state.exit_level)
    }

    /// The single player's mobj, when the map has a player start.
    pub fn player_mobj(&self) -> Option<Handle<Mobj>> {
        self.player_mobj
    }

    /// The players, read-only (for the renderer's camera).
    pub fn players(&self) -> &[Player] {
        &self.players
    }

    /// Port of `P_PlayerThink` (the movement path) + `P_MovePlayer`.
    fn think_player(&mut self, index: usize) {
        let cmd = self.players[index].cmd;
        let mo = self.players[index].mo;
        let mobj = *self.mobjs.get(mo).expect("player mobj");
        // P_MovePlayer.
        let new_angle = Angle(
            mobj.angle
                .0
                .wrapping_add((cmd.angle_turn as i32 as i64).wrapping_mul(65_536) as u32),
        );
        self.mobjs.get_mut(mo).unwrap().angle = new_angle;
        let on_ground = mobj.z.0 <= mobj.floor_z.0;
        if cmd.forward_move != 0 && on_ground {
            self.thrust(new_angle, i32::from(cmd.forward_move) * 2048);
        }
        if cmd.side_move != 0 && on_ground {
            self.thrust(
                Angle(new_angle.0.wrapping_sub(ANG90.0)),
                i32::from(cmd.side_move) * 2048,
            );
        }
        // Use button: edge triggered.
        if cmd.buttons & 2 != 0 {
            if !self.players[index].usedown {
                self.use_lines(mo);
                self.players[index].usedown = true;
            }
        } else {
            self.players[index].usedown = false;
        }
        // P_CalcHeight.
        let mobj = *self.mobjs.get(mo).unwrap();
        let bob = ((mobj.mom_x * mobj.mom_x).0 + (mobj.mom_y * mobj.mom_y).0) >> 2;
        let bob = bob.min(MAX_BOB.0);
        self.players[index].bob = Fixed(bob);
        self.players[index].view_z = mobj.z + VIEW_HEIGHT;
    }

    /// Port of `P_Thrust`.
    fn thrust(&mut self, angle: Angle, move_amount: i32) {
        let fine = angle.0 >> crate::tables::ANGLE_TO_FINE_SHIFT;
        let fine = fine as usize & crate::tables::FINEMASK as usize;
        let mo = match self.players.first() {
            Some(player) => player.mo,
            None => return,
        };
        let mobj = self.mobjs.get_mut(mo).unwrap();
        mobj.mom_x.0 +=
            (((move_amount as i64) * (crate::tables::finecosine()[fine] as i64)) >> 16) as i32;
        mobj.mom_y.0 +=
            (((move_amount as i64) * (crate::tables::finesine()[fine] as i64)) >> 16) as i32;
    }

    /// Port of `P_MobjThinker` (movement path; states arrive later).
    fn think_mobj(&mut self, handle: Handle<Mobj>) -> Result<(), ()> {
        let mobj = *self.mobjs.get(handle).ok_or(())?;
        if mobj.mom_x.0 != 0 || mobj.mom_y.0 != 0 {
            self.think_mobj_xy(handle, mobj)?;
        }
        let mobj = *self.mobjs.get(handle).ok_or(())?;
        if mobj.z.0 != mobj.floor_z.0 || mobj.mom_z.0 != 0 {
            self.think_mobj_z(handle, mobj)?;
        }
        Ok(())
    }

    /// Port of `P_XYMovement` (with the player slide simplified to a stop:
    /// a recorded deviation pending `P_SlideMove`'s port).
    fn think_mobj_xy(&mut self, handle: Handle<Mobj>, mobj: Mobj) -> Result<(), ()> {
        let mut xmove = mobj.mom_x.0.clamp(-MAX_MOVE.0, MAX_MOVE.0);
        let mut ymove = mobj.mom_y.0.clamp(-MAX_MOVE.0, MAX_MOVE.0);
        loop {
            let (ptryx, ptryy);
            if xmove > MAX_MOVE.0 / 2 || ymove > MAX_MOVE.0 / 2 {
                ptryx = mobj.x.0 + xmove / 2;
                ptryy = mobj.y.0 + ymove / 2;
                xmove >>= 1;
                ymove >>= 1;
            } else {
                ptryx = mobj.x.0 + xmove;
                ptryy = mobj.y.0 + ymove;
                xmove = 0;
                ymove = 0;
            }
            if !self.try_move(handle, Fixed(ptryx), Fixed(ptryy)) {
                if mobj.player {
                    // P_SlideMove port pending; stop for now (deviation).
                    let m = self.mobjs.get_mut(handle).unwrap();
                    m.mom_x = Fixed(0);
                    m.mom_y = Fixed(0);
                } else {
                    let m = self.mobjs.get_mut(handle).unwrap();
                    m.mom_x = Fixed(0);
                    m.mom_y = Fixed(0);
                }
                break;
            }
            if xmove == 0 && ymove == 0 {
                break;
            }
        }
        let mobj = *self.mobjs.get(handle).ok_or(())?;
        // Friction tail.
        let on_ground = mobj.z.0 <= mobj.floor_z.0;
        let (cmd_forward, cmd_side) = if mobj.player {
            match self.players.iter().find(|p| p.mo == handle) {
                Some(player) => (player.cmd.forward_move, player.cmd.side_move),
                None => (0, 0),
            }
        } else {
            (0, 0)
        };
        if mobj.mom_x.0 > -STOP_SPEED.0
            && mobj.mom_x.0 < STOP_SPEED.0
            && mobj.mom_y.0 > -STOP_SPEED.0
            && mobj.mom_y.0 < STOP_SPEED.0
            && (!mobj.player || (cmd_forward == 0 && cmd_side == 0))
        {
            let m = self.mobjs.get_mut(handle).unwrap();
            m.mom_x = Fixed(0);
            m.mom_y = Fixed(0);
        } else if on_ground {
            let m = self.mobjs.get_mut(handle).unwrap();
            m.mom_x = mobj.mom_x * FRICTION;
            m.mom_y = mobj.mom_y * FRICTION;
        }
        Ok(())
    }

    /// Port of `P_ZMovement` (the player and generic paths).
    fn think_mobj_z(&mut self, handle: Handle<Mobj>, mobj: Mobj) -> Result<(), ()> {
        let mut momz = mobj.mom_z.0;
        if !mobj.flags.any(MFlags::NOGRAVITY) {
            if momz == 0 {
                momz = -2 * GRAVITY.0;
            } else {
                momz -= GRAVITY.0;
            }
        }
        let mut z = mobj.z.0 + momz;
        if z <= mobj.floor_z.0 {
            if momz < 0 {
                momz = 0;
            }
            z = mobj.floor_z.0;
        }
        if z + mobj.height.0 > mobj.ceiling_z.0 {
            if momz > 0 {
                momz = 0;
            }
            z = mobj.ceiling_z.0 - mobj.height.0;
        }
        let m = self.mobjs.get_mut(handle).unwrap();
        m.z = Fixed(z);
        m.mom_z = Fixed(momz);
        Ok(())
    }

    /// The tick counter since level start.
    pub fn tick_count(&self) -> u32 {
        self.state.tick
    }
    /// Advances the world one tick, consuming one command per player.
    ///
    /// Port of `G_Ticker`/`P_Ticker`'s per-level work: player think first
    /// (sets momentum), then the thinker pass in slot order with removals
    /// applied after it (the determinism contract), then queued line
    /// crosses.
    pub fn tick(&mut self, commands: &[TickCommand]) {
        // Player think (P_Ticker's per-player loop).
        let commands = commands.first().copied().unwrap_or_default();
        if let Some(player) = self.players.first_mut() {
            player.cmd = commands;
            self.think_player(0);
        }
        // Thinker pass: slot order; removals after the pass.
        let mut remove_slots = Vec::new();
        for slot in 0..self.thinkers.slots_len() {
            if !self.thinkers.slot_is_live(slot) {
                continue;
            }
            let _handle: Handle<Thinker> =
                Handle::from_parts(slot as u32, self.thinkers.slot_generation(slot));
            match self.thinkers.slot_value(slot).cloned() {
                Some(Thinker::Door(door)) => match self.think_door(&door) {
                    Ok(()) => {}
                    Err(_) => remove_slots.push(slot),
                },
                Some(Thinker::Plat(plat)) => match self.think_plat(&plat) {
                    Ok(()) => {}
                    Err(()) => remove_slots.push(slot),
                },
                Some(Thinker::Mobj(mobj)) => match self.think_mobj(mobj) {
                    Ok(()) => {}
                    Err(()) => remove_slots.push(slot),
                },
                None => {}
            }
        }
        // Removals after the pass (arena contract).
        for slot in remove_slots {
            let handle = Handle::from_parts(slot as u32, self.thinkers.slot_generation(slot));
            let thinker = self.thinkers.remove(handle).expect("live thinker");
            match thinker {
                Thinker::Door(_) => {}
                Thinker::Plat(plat) => {
                    self.sector_specialdata[plat.sector as usize] = None;
                }
                Thinker::Mobj(mo) => {
                    // Remove the mobj body too (vanilla frees it here).
                    let _ = self.mobjs.remove(mo);
                    if self.player_mobj == Some(mo) {
                        self.player_mobj = None;
                    }
                }
            }
        }
        // Line crosses dispatch (W1 types).
        for (line_index, old_side, mover) in self.take_pending_line_crosses() {
            self.cross_special_line(line_index, old_side, mover);
        }
        self.state.tick = self.state.tick.wrapping_add(1);
    }

    /// Port of `T_MovePlane` (both the floor and ceiling cases).
    pub fn move_plane(
        &mut self,
        sector: u16,
        speed: Fixed,
        dest: Fixed,
        crush: bool,
        floor_or_ceiling: u8,
        direction: i32,
    ) -> MoveResult {
        let current = match floor_or_ceiling {
            0 => self.level.sectors[sector as usize].floor_height,
            _ => self.level.sectors[sector as usize].ceiling_height,
        };
        let blocked = |game: &Self, new_height: Fixed| -> bool {
            // Simplified `P_ChangeSector`: any solid mobj in the sector
            // that would end up stuck blocks the move (crush cases aside).
            // Deviation: recorded in DEVIATIONS.md.
            for (_, mobj) in game.mobjs.iter() {
                if !mobj.flags.any(MFlags::SOLID) || mobj.subsector == u16::MAX {
                    continue;
                }
                if mobj.sector != sector {
                    continue;
                }
                match floor_or_ceiling {
                    0 => {
                        if new_height.0 > mobj.z.0 && new_height.0 < mobj.z.0 + mobj.height.0 {
                            return true;
                        }
                    }
                    _ => {
                        if new_height.0 < mobj.z.0 + mobj.height.0 && new_height.0 > mobj.z.0 {
                            return true;
                        }
                    }
                }
            }
            false
        };
        match (floor_or_ceiling, direction) {
            (0, -1) => {
                if current.0.wrapping_sub(speed.0) < dest.0 {
                    self.level.sectors[sector as usize].floor_height = dest;
                    return MoveResult::PastDest;
                }
                self.level.sectors[sector as usize].floor_height = current - speed;
                if blocked(self, self.level.sectors[sector as usize].floor_height) {
                    self.level.sectors[sector as usize].floor_height = current;
                    return MoveResult::Crushed;
                }
                MoveResult::Ok
            }
            (0, 1) => {
                if current.0.wrapping_add(speed.0) > dest.0 {
                    self.level.sectors[sector as usize].floor_height = dest;
                    return MoveResult::PastDest;
                }
                self.level.sectors[sector as usize].floor_height = current + speed;
                if blocked(self, self.level.sectors[sector as usize].floor_height) {
                    self.level.sectors[sector as usize].floor_height = current;
                    return MoveResult::Crushed;
                }
                MoveResult::Ok
            }
            (1, -1) => {
                if current.0.wrapping_sub(speed.0) < dest.0 {
                    self.level.sectors[sector as usize].ceiling_height = dest;
                    return MoveResult::PastDest;
                }
                self.level.sectors[sector as usize].ceiling_height = current - speed;
                if blocked(self, self.level.sectors[sector as usize].ceiling_height) {
                    self.level.sectors[sector as usize].ceiling_height = current;
                    return MoveResult::Crushed;
                }
                MoveResult::Ok
            }
            _ => {
                if current.0.wrapping_add(speed.0) > dest.0 {
                    self.level.sectors[sector as usize].ceiling_height = dest;
                    return MoveResult::PastDest;
                }
                self.level.sectors[sector as usize].ceiling_height = current + speed;
                if blocked(self, self.level.sectors[sector as usize].ceiling_height) {
                    self.level.sectors[sector as usize].ceiling_height = current;
                    if crush {
                        return MoveResult::Crushed;
                    }
                    return MoveResult::Crushed;
                }
                MoveResult::Ok
            }
        }
    }

    /// Port of `T_VerticalDoor`'s per-tick work. `Err(updated)` returns the
    /// new state when the door closed and the thinker must be removed.
    fn think_door(&mut self, door: &DoorThinker) -> Result<(), DoorThinker> {
        let mut door = door.clone();
        match door.direction {
            0 => {
                door.top_countdown = door.top_countdown.wrapping_sub(1);
                if door.top_countdown == 0 {
                    // Vanilla: `if (!--door->topcountdown)`.
                    door.direction = -1;
                }
                self.write_thinker_door(&door);
                Ok(())
            }
            1 => {
                let res = self.move_plane(door.sector, door.speed, door.top_height, false, 1, 1);
                if res == MoveResult::PastDest {
                    match door.kind {
                        DoorKind::Normal => {
                            door.direction = 0;
                            door.top_countdown = door.top_wait;
                            self.write_thinker_door(&door);
                            Ok(())
                        }
                        DoorKind::Open => {
                            // Open doors stay: remove the thinker.
                            Err(door)
                        }
                    }
                } else {
                    self.write_thinker_door(&door);
                    Ok(())
                }
            }
            _ => {
                let res = self.move_plane(
                    door.sector,
                    door.speed,
                    self.level.sectors[door.sector as usize].floor_height,
                    false,
                    1,
                    -1,
                );
                if res == MoveResult::PastDest {
                    // Closed: remove the thinker (vld_normal/vld_close).
                    Err(door)
                } else {
                    self.write_thinker_door(&door);
                    Ok(())
                }
            }
        }
    }

    fn write_thinker_door(&mut self, door: &DoorThinker) {
        for slot in 0..self.thinkers.slots_len() {
            if self.thinkers.slot_is_live(slot)
                && let Some(Thinker::Door(existing)) = self.thinkers.slot_value(slot)
                && existing.sector == door.sector
            {
                let handle = Handle::from_parts(slot as u32, self.thinkers.slot_generation(slot));
                self.thinkers
                    .get_mut(handle)
                    .unwrap()
                    .clone_from(&Thinker::Door(door.clone()));
                return;
            }
        }
    }

    /// Port of `T_PlatRaise`'s per-tick work; `Err(())` removes the thinker
    /// (the lift reached the top).
    fn think_plat(&mut self, plat: &PlatThinker) -> Result<(), ()> {
        let mut plat = plat.clone();
        match plat.status {
            PlatStatus::Down => {
                let res = self.move_plane(plat.sector, plat.speed, plat.low, plat.crush, 0, -1);
                if res == MoveResult::PastDest {
                    plat.count = plat.wait;
                    plat.status = PlatStatus::Waiting;
                    self.write_thinker_plat(&plat);
                }
                Ok(())
            }
            PlatStatus::Waiting => {
                plat.count = plat.count.wrapping_sub(1);
                if plat.count == 0 {
                    if self.level.sectors[plat.sector as usize].floor_height == plat.low {
                        plat.status = PlatStatus::Up;
                    } else {
                        plat.status = PlatStatus::Down;
                    }
                }
                // The countdown is state: persist every tick.
                self.write_thinker_plat(&plat);
                Ok(())
            }
            PlatStatus::Up => {
                let res = self.move_plane(plat.sector, plat.speed, plat.high, plat.crush, 0, 1);
                if res == MoveResult::PastDest {
                    // downWaitUpStay removes itself at the top.
                    Err(())
                } else {
                    self.write_thinker_plat(&plat);
                    Ok(())
                }
            }
            PlatStatus::InStasis => Ok(()),
        }
    }

    fn write_thinker_plat(&mut self, plat: &PlatThinker) {
        for slot in 0..self.thinkers.slots_len() {
            if self.thinkers.slot_is_live(slot)
                && let Some(Thinker::Plat(existing)) = self.thinkers.slot_value(slot)
                && existing.sector == plat.sector
            {
                let handle = Handle::from_parts(slot as u32, self.thinkers.slot_generation(slot));
                self.thinkers
                    .get_mut(handle)
                    .unwrap()
                    .clone_from(&Thinker::Plat(plat.clone()));
                return;
            }
        }
    }

    /// Port of `EV_DoDoor` (vld_normal / vld_open paths used by the
    /// fixtures). Returns whether a door was started.
    pub fn ev_do_door(&mut self, line: u16, kind: DoorKind) -> bool {
        let line = &self.level.lines[line as usize];
        let Some(back) = line.back_sector else {
            return false; // DR specials on one-sided lines are an error upstream
        };
        let sector = back as usize;
        // Retrigger handling (DR: closing goes back up; open doors have no
        // thinker once fully open).
        if let Some(handle) = self.sector_specialdata[sector]
            && let Some(Thinker::Door(door)) = self.thinkers.get(handle).cloned()
            && door.direction == -1
        {
            let mut door = door;
            door.direction = 1;
            self.write_thinker_door(&door);
            return false;
        }
        if self.sector_specialdata[sector].is_some() {
            return false;
        }
        let top_height =
            self.level.find_lowest_ceiling_surrounding(sector as u16) - Fixed(4 * FRACUNIT);
        let direction = match kind {
            DoorKind::Normal => 1,
            DoorKind::Open => 1,
        };
        let handle = self.thinkers.insert(Thinker::Door(DoorThinker {
            kind,
            sector: sector as u16,
            direction,
            speed: VDOOR_SPEED,
            top_wait: VDOOR_WAIT,
            top_countdown: 0,
            top_height,
        }));
        self.sector_specialdata[sector] = Some(handle);
        true
    }

    /// Port of `EV_VerticalDoor`'s manual path (special 1): the door
    /// sector is on the side opposite the user (`sides[sidenum[side^1]]`).
    pub fn ev_vertical_door(&mut self, line: u16, side: u32) {
        let line = &self.level.lines[line as usize];
        let sector = if side == 0 {
            match line.back_sector {
                Some(sector) => sector,
                None => return, // one-sided: I_Error upstream
            }
        } else {
            line.front_sector
        } as usize;
        if let Some(handle) = self.sector_specialdata[sector]
            && let Some(Thinker::Door(door)) = self.thinkers.get(handle).cloned()
        {
            if door.direction == -1 {
                let mut door = door;
                door.direction = 1; // go back up
                self.write_thinker_door(&door);
            }
            return; // bad guys never close doors; players retrigger
        }
        let top_height =
            self.level.find_lowest_ceiling_surrounding(sector as u16) - Fixed(4 * FRACUNIT);
        let handle = self.thinkers.insert(Thinker::Door(DoorThinker {
            kind: DoorKind::Normal,
            sector: sector as u16,
            direction: 1,
            speed: VDOOR_SPEED,
            top_wait: VDOOR_WAIT,
            top_countdown: 0,
            top_height,
        }));
        self.sector_specialdata[sector] = Some(handle);
    }

    /// Port of `EV_Teleport` (special 39, W1, front side only).
    pub fn ev_teleport(&mut self, line: u16, old_side: u32, mover: Handle<Mobj>) -> bool {
        let line = &self.level.lines[line as usize];
        if old_side == 1 {
            return false; // side == 1 rejects, exactly upstream
        }
        let tag = line.tag;
        // Find the teleport destination thing (MT_TELEPORTMAN) whose
        // sector carries the line's tag.
        let mut dest: Option<(Fixed, Fixed)> = None;
        for (_, mobj) in self.mobjs.iter() {
            if mobj.type_id != MT_TELEPORTMAN {
                continue;
            }
            let sector = self.level.ssector_sectors[mobj.subsector as usize];
            if self.level.sectors[sector as usize].tag == tag {
                dest = Some((mobj.x, mobj.y));
                break;
            }
        }
        let Some((dest_x, dest_y)) = dest else {
            return false;
        };
        let old = *self.mobjs.get(mover).unwrap();
        let _ = old;
        // P_TeleportMove: check, unset, place, set.
        let (can, check) = self.check_position(mover, dest_x, dest_y);
        if !can {
            return false;
        }
        self.unset_thing_position(mover);
        {
            let mobj = self.mobjs.get_mut(mover).unwrap();
            mobj.floor_z = check.floor_z;
            mobj.ceiling_z = check.ceiling_z;
            mobj.x = dest_x;
            mobj.y = dest_y;
            mobj.z = check.floor_z;
        }
        self.set_thing_position(mover);
        true
    }

    /// Port of `P_UseSpecialLine` (the specials the fixtures exercise).
    pub fn use_special_line(&mut self, _mobj: Handle<Mobj>, line_index: u16, side: u32) -> bool {
        let special = self.level.lines[line_index as usize].special;
        match special {
            1 => {
                self.ev_vertical_door(line_index, side);
                true
            }
            11 => {
                // P_ChangeSwitchTexture lands with the UI/textures; the
                // functional part is the exit.
                self.state.exit_level = true;
                true
            }
            62 => {
                self.ev_do_lift(line_index);
                true
            }
            _ => false,
        }
    }

    /// Port of `EV_DoPlat(downWaitUpStay)` (special 62, SR).
    pub fn ev_do_lift(&mut self, line: u16) -> bool {
        let line = &self.level.lines[line as usize];
        let tag = line.tag;
        for sector in 0..self.level.sectors.len() {
            if self.level.sectors[sector].tag != tag {
                continue;
            }
            if self.sector_specialdata[sector].is_some() {
                continue;
            }
            let low = self
                .level
                .find_lowest_floor_surrounding(sector as u16)
                .min(self.level.sectors[sector].floor_height);
            let high = self.level.sectors[sector].floor_height;
            let handle = self.thinkers.insert(Thinker::Plat(PlatThinker {
                sector: sector as u16,
                speed: LIFT_SPEED,
                low,
                high,
                wait: LIFT_WAIT,
                count: 0,
                status: PlatStatus::Down,
                crush: false,
            }));
            self.sector_specialdata[sector] = Some(handle);
            return true;
        }
        false
    }

    /// Port of `P_CrossSpecialLine` (the specials the fixtures exercise).
    pub fn cross_special_line(&mut self, line: u16, old_side: u32, mover: Handle<Mobj>) {
        let special = self.level.lines[line as usize].special;
        match special {
            39 => {
                self.ev_teleport(line, old_side, mover);
                self.level.lines[line as usize].special = 0; // W1
            }
            11 => {
                self.state.exit_level = true;
                self.level.lines[line as usize].special = 0;
            }
            _ => {}
        }
    }

    /// Port of `P_UseLines`' target selection: the nearest line within
    /// `USERANGE` whose intercept falls inside the segment, then
    /// `P_UseSpecialLine`. (Linear scan instead of `P_PathTraverse`'s
    /// blockmap walk; deviation recorded in DEVIATIONS.md.)
    pub fn use_lines(&mut self, mobj: Handle<Mobj>) {
        const USERANGE: i32 = 64 * FRACUNIT;
        let thing = *self.mobjs.get(mobj).expect("live mobj");
        let angle = thing.angle;
        // Trace direction from the fine tables, like P_PathTraverse.
        let fine = angle.0 >> crate::tables::ANGLE_TO_FINE_SHIFT;
        let dx = crate::tables::finecosine()[fine as usize];
        let dy = crate::tables::finesine()[fine as usize];
        let trace = crate::level::DivLine {
            x: thing.x,
            y: thing.y,
            dx: Fixed(dx),
            dy: Fixed(dy),
        };
        let mut best: Option<(u16, Fixed)> = None;
        for (line_index, line) in self.level.lines.iter().enumerate() {
            // Reject lines whose bbox is farther than USERANGE from the
            // origin on either axis.
            if (line.bbox[0].0 - thing.x.0).abs() > USERANGE
                && (line.bbox[1].0 - thing.x.0).abs() > USERANGE
            {
                continue;
            }
            let line_dl = crate::level::DivLine {
                x: self.level.vertexes[line.v1 as usize].0,
                y: self.level.vertexes[line.v1 as usize].1,
                dx: line.dx,
                dy: line.dy,
            };
            let frac = crate::level::intercept_vector(&trace, &line_dl);
            if frac.0 <= 0 || frac.0 > USERANGE {
                continue;
            }
            // The intercept must lie within the line segment.
            let hit_x = thing.x.0 + (((dx as i64) * (frac.0 as i64)) >> 16) as i32;
            let hit_y = thing.y.0 + (((dy as i64) * (frac.0 as i64)) >> 16) as i32;
            let v1 = self.level.vertexes[line.v1 as usize];
            let v2 = self.level.vertexes[line.v2 as usize];
            // Segment containment in 64-bit: fixed-point coordinates are
            // large enough to overflow i32 products.
            let along = i64::from(hit_x - v1.0.0) * i64::from(v2.0.0 - v1.0.0)
                + i64::from(hit_y - v1.1.0) * i64::from(v2.1.0 - v1.1.0);
            if along < 0 {
                continue;
            }
            let length_sq = i64::from(v2.0.0 - v1.0.0) * i64::from(v2.0.0 - v1.0.0)
                + i64::from(v2.1.0 - v1.1.0) * i64::from(v2.1.0 - v1.1.0);
            if along > length_sq {
                continue;
            }
            if best
                .map(|(_, best_frac)| frac.0 < best_frac.0)
                .unwrap_or(true)
            {
                best = Some((line_index as u16, frac));
            }
        }
        if let Some((line_index, _)) = best {
            let line = &self.level.lines[line_index as usize];
            // PTR_UseTraverse: the side is where the user stands.
            let side = crate::level::point_on_line_side(thing.x, thing.y, line);
            self.use_special_line(mobj, line_index, side);
        }
    }

    /// Pending line crosses, port of the immediate `P_CrossSpecialLine`
    /// dispatch: `(linedef index, old side)`. Drains the queue; the
    /// specials system consumes it.
    pub fn take_pending_line_crosses(&mut self) -> Vec<(u16, u32, Handle<Mobj>)> {
        std::mem::take(&mut self.pending_line_crosses)
    }

    /// Mutable access to a live mobj.
    pub fn mobj_mut(&mut self, handle: Handle<Mobj>) -> Option<&mut Mobj> {
        self.mobjs.get_mut(handle)
    }

    /// Port of `P_CheckPosition`: can the mobj stand at (x, y)?
    ///
    /// The original keeps its working state in globals; here a
    /// `PositionCheck` is returned alongside the verdict. Thing checks run
    /// first with `MAXRADIUS` padding, then line checks without, exactly as
    /// upstream. The skullfly-damage, missile-hit and touch-special
    /// branches of `PIT_CheckThing` are deferred to the interaction cycle
    /// and documented there.
    pub fn check_position(
        &mut self,
        handle: Handle<Mobj>,
        x: Fixed,
        y: Fixed,
    ) -> (bool, PositionCheck) {
        let thing = *self.mobjs.get(handle).expect("live mobj");
        let radius = thing.radius;
        let mut check = PositionCheck::default();
        // tmbbox order: BOXLEFT, BOXRIGHT, BOXBOTTOM, BOXTOP.
        let bbox = [x - radius, x + radius, y - radius, y + radius];
        let newsubsec = crate::level::point_in_subsector(&self.level, x, y);
        let sector = self.level.ssector_sectors[newsubsec as usize] as usize;
        check.floor_z = self.level.sectors[sector].floor_height;
        check.drop_off_z = check.floor_z;
        check.ceiling_z = self.level.sectors[sector].ceiling_height;
        check.subsector = newsubsec;
        if thing.flags.any(MFlags::NOCLIP) {
            return (true, check);
        }
        let (org_x, org_y) = self.level.blockmap_origin();
        let max_radius = Fixed(32 * FRACUNIT); // MAXRADIUS
        // Thing checks: padded blocks.
        let xl = (bbox[0].0 - org_x.0 - max_radius.0) >> crate::level::MAPBLOCK_SHIFT;
        let xh = (bbox[1].0 - org_x.0 + max_radius.0) >> crate::level::MAPBLOCK_SHIFT;
        let yl = (bbox[2].0 - org_y.0 - max_radius.0) >> crate::level::MAPBLOCK_SHIFT;
        let yh = (bbox[3].0 - org_y.0 + max_radius.0) >> crate::level::MAPBLOCK_SHIFT;
        for bx in xl..=xh {
            for by in yl..=yh {
                let column = bx as u16;
                let row = by as u16;
                for other in self.block_things(column, row).collect::<Vec<_>>() {
                    if other == handle {
                        continue;
                    }
                    let Some(other_mobj) = self.mobjs.get(other) else {
                        continue;
                    };
                    // Deferred branches (skullfly, missile, touch) land
                    // with the interaction port; the solid check matches
                    // the tail of PIT_CheckThing.
                    if !other_mobj
                        .flags
                        .any(MFlags::SOLID | MFlags::SPECIAL | MFlags::SHOOTABLE)
                    {
                        continue;
                    }
                    let blockdist = other_mobj.radius + radius;
                    if (other_mobj.x.0 - x.0).abs() >= blockdist.0
                        || (other_mobj.y.0 - y.0).abs() >= blockdist.0
                    {
                        continue;
                    }
                    if other_mobj.flags.any(MFlags::SOLID) {
                        return (false, check);
                    }
                }
            }
        }
        // Line checks: unpadded blocks.
        let xl = (bbox[0].0 - org_x.0) >> crate::level::MAPBLOCK_SHIFT;
        let xh = (bbox[1].0 - org_x.0) >> crate::level::MAPBLOCK_SHIFT;
        let yl = (bbox[2].0 - org_y.0) >> crate::level::MAPBLOCK_SHIFT;
        let yh = (bbox[3].0 - org_y.0) >> crate::level::MAPBLOCK_SHIFT;
        let mut cursor = BlockCursor::new(self.level.lines.len());
        for bx in xl..=xh {
            for by in yl..=yh {
                let column = bx as u16;
                let row = by as u16;
                let lines: Vec<u16> = cursor.block_lines(&self.level, column, row).collect();
                for linedef in lines {
                    let line = &self.level.lines[linedef as usize];
                    // PIT_CheckLine's early rejects.
                    if bbox[1].0 <= line.bbox[0].0
                        || bbox[0].0 >= line.bbox[1].0
                        || bbox[3].0 <= line.bbox[2].0
                        || bbox[2].0 >= line.bbox[3].0
                    {
                        continue;
                    }
                    if crate::level::box_on_line_side(&bbox, line) != -1 {
                        continue;
                    }
                    if line.back_sector.is_none() {
                        return (false, check); // one-sided line
                    }
                    if !thing.flags.any(MFlags::MISSILE) {
                        if line.flags & ML_BLOCKING != 0 {
                            return (false, check);
                        }
                        if !thing.player && line.flags & ML_BLOCKMONSTERS != 0 {
                            return (false, check);
                        }
                    }
                    let opening = crate::level::line_opening(&self.level, linedef);
                    if opening.open_top.0 < check.ceiling_z.0 {
                        check.ceiling_z = opening.open_top;
                        check.ceiling_line = Some(linedef);
                    }
                    if opening.open_bottom.0 > check.floor_z.0 {
                        check.floor_z = opening.open_bottom;
                    }
                    if opening.low_floor.0 < check.drop_off_z.0 {
                        check.drop_off_z = opening.low_floor;
                    }
                    if line.special != 0 {
                        // The original overran a fixed array of 8; the
                        // relaxed-limits rule makes this growable.
                        check.special_hits.push(linedef);
                    }
                }
            }
        }
        (true, check)
    }

    /// Port of `P_TryMove`: attempt a move; on success the position and
    /// links update and crossed special lines are queued.
    pub fn try_move(&mut self, handle: Handle<Mobj>, x: Fixed, y: Fixed) -> bool {
        let thing = *self.mobjs.get(handle).expect("live mobj");
        let (can_stand, mut check) = self.check_position(handle, x, y);
        if !can_stand {
            return false;
        }
        if !thing.flags.any(MFlags::NOCLIP) {
            if check.ceiling_z.0 - check.floor_z.0 < thing.height.0 {
                return false; // doesn't fit
            }
            check.float_ok = true;
            if !thing.flags.any(MFlags::TELEPORT) && check.ceiling_z.0 - thing.z.0 < thing.height.0
            {
                return false; // must lower itself to fit
            }
            if !thing.flags.any(MFlags::TELEPORT) && check.floor_z.0 - thing.z.0 > 24 * FRACUNIT {
                return false; // too big a step up
            }
            if !thing.flags.any(MFlags::DROPOFF | MFlags::FLOAT)
                && check.floor_z.0 - check.drop_off_z.0 > 24 * FRACUNIT
            {
                return false; // don't stand over a dropoff
            }
        }
        let old_x = thing.x;
        let old_y = thing.y;
        self.unset_thing_position(handle);
        {
            let mobj = self.mobjs.get_mut(handle).unwrap();
            mobj.floor_z = check.floor_z;
            mobj.ceiling_z = check.ceiling_z;
            mobj.x = x;
            mobj.y = y;
        }
        self.set_thing_position(handle);
        if !thing.flags.any(MFlags::TELEPORT | MFlags::NOCLIP) {
            for linedef in &check.special_hits {
                let line = &self.level.lines[*linedef as usize];
                let side = crate::level::point_on_line_side(x, y, line);
                let oldside = crate::level::point_on_line_side(old_x, old_y, line);
                if side != oldside {
                    // Vanilla dispatches P_CrossSpecialLine here; queued
                    // until the specials system lands.
                    self.pending_line_crosses.push((*linedef, oldside, handle));
                }
            }
        }
        true
    }

    /// Read-only access to the built level for renderers and UI.
    pub fn level(&self) -> &Level {
        &self.level
    }

    /// Appends the canonical serialisation of the dynamic state.
    ///
    /// Mobjs are stored per arena slot (tag + generation + payload), so a
    /// restore rebuilds the arena exactly — free slots, generations and
    /// the ascending free order included. Thinkers and players follow.
    pub fn save_dynamic(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&MAGIC);
        out.push(VERSION);
        out.extend_from_slice(&self.state.tick.to_le_bytes());
        let (prnd, rnd) = self.state.rng.state_bytes();
        out.push(prnd);
        out.push(rnd);
        out.extend_from_slice(&(self.mobjs.slots_len() as u32).to_le_bytes());
        for slot in 0..self.mobjs.slots_len() {
            out.push(u8::from(self.mobjs.slot_is_live(slot)));
            out.extend_from_slice(&self.mobjs.slot_generation(slot).to_le_bytes());
            if let Some(mobj) = self.mobjs.slot_value(slot) {
                out.extend_from_slice(&mobj.x.0.to_le_bytes());
                out.extend_from_slice(&mobj.y.0.to_le_bytes());
                out.extend_from_slice(&mobj.z.0.to_le_bytes());
                out.extend_from_slice(&mobj.floor_z.0.to_le_bytes());
                out.extend_from_slice(&mobj.ceiling_z.0.to_le_bytes());
                out.extend_from_slice(&mobj.radius.0.to_le_bytes());
                out.extend_from_slice(&mobj.height.0.to_le_bytes());
                out.extend_from_slice(&mobj.angle.0.to_le_bytes());
                out.extend_from_slice(&mobj.flags.bits().to_le_bytes());
                out.extend_from_slice(&mobj.mom_x.0.to_le_bytes());
                out.extend_from_slice(&mobj.mom_y.0.to_le_bytes());
                out.extend_from_slice(&mobj.mom_z.0.to_le_bytes());
                out.extend_from_slice(&mobj.subsector.to_le_bytes());
                out.extend_from_slice(&mobj.sector.to_le_bytes());
                out.push(u8::from(mobj.player));
                out.extend_from_slice(&mobj.type_id.to_le_bytes());
                write_opt_u32(out, mobj.block);
                write_opt_handle(out, mobj.snext);
                write_opt_handle(out, mobj.sprev);
                write_opt_handle(out, mobj.bnext);
                write_opt_handle(out, mobj.bprev);
            }
        }
        // Thinkers.
        out.extend_from_slice(&(self.thinkers.slots_len() as u32).to_le_bytes());
        for slot in 0..self.thinkers.slots_len() {
            match self.thinkers.slot_value(slot) {
                Some(Thinker::Door(door)) => {
                    out.push(1);
                    out.extend_from_slice(&self.thinkers.slot_generation(slot).to_le_bytes());
                    out.extend_from_slice(&door.sector.to_le_bytes());
                    out.push(match door.kind {
                        DoorKind::Normal => 0,
                        DoorKind::Open => 1,
                    });
                    out.extend_from_slice(&door.direction.to_le_bytes());
                    out.extend_from_slice(&door.speed.0.to_le_bytes());
                    out.extend_from_slice(&door.top_wait.to_le_bytes());
                    out.extend_from_slice(&door.top_countdown.to_le_bytes());
                    out.extend_from_slice(&door.top_height.0.to_le_bytes());
                }
                Some(Thinker::Plat(plat)) => {
                    out.push(2);
                    out.extend_from_slice(&self.thinkers.slot_generation(slot).to_le_bytes());
                    out.extend_from_slice(&plat.sector.to_le_bytes());
                    out.extend_from_slice(&plat.speed.0.to_le_bytes());
                    out.extend_from_slice(&plat.low.0.to_le_bytes());
                    out.extend_from_slice(&plat.high.0.to_le_bytes());
                    out.extend_from_slice(&plat.wait.to_le_bytes());
                    out.extend_from_slice(&plat.count.to_le_bytes());
                    out.push(match plat.status {
                        PlatStatus::Up => 0,
                        PlatStatus::Down => 1,
                        PlatStatus::Waiting => 2,
                        PlatStatus::InStasis => 3,
                    });
                    out.push(u8::from(plat.crush));
                }
                Some(Thinker::Mobj(_)) => {
                    // Mobj thinkers are rebuilt from the mobj arena.
                    out.push(3);
                    out.extend_from_slice(&self.thinkers.slot_generation(slot).to_le_bytes());
                    // The mobj slot index follows (next 4 bytes).
                    if let Some(Thinker::Mobj(mo)) = self.thinkers.slot_value(slot) {
                        out.extend_from_slice(&mo.index().to_le_bytes());
                    }
                }
                None => out.push(0),
            }
        }
        // Players.
        out.push(self.players.len() as u8);
        for player in &self.players {
            out.extend_from_slice(&player.mo.index().to_le_bytes());
            out.extend_from_slice(&player.mo.generation().to_le_bytes());
            out.extend_from_slice(&player.cmd.forward_move.to_le_bytes());
            out.extend_from_slice(&player.cmd.side_move.to_le_bytes());
            out.extend_from_slice(&player.cmd.angle_turn.to_le_bytes());
            out.extend_from_slice(&player.cmd.chat_char.to_le_bytes());
            out.push(player.cmd.buttons);
            out.push(u8::from(player.usedown));
            out.push(u8::from(player.attackdown));
            out.extend_from_slice(&player.health.to_le_bytes());
            out.extend_from_slice(&player.view_z.0.to_le_bytes());
            out.extend_from_slice(&player.bob.0.to_le_bytes());
        }
    }

    /// Restores dynamic state previously written by `save_dynamic`.
    pub fn restore_dynamic(&mut self, data: &[u8]) -> Result<(), SaveError> {
        if data.len() < 4 {
            return Err(SaveError::Truncated);
        }
        if data[0..4] != MAGIC {
            return Err(SaveError::BadMagic);
        }
        if data.len() < 5 {
            return Err(SaveError::Truncated);
        }
        if data[4] != VERSION {
            return Err(SaveError::UnsupportedVersion(data[4]));
        }
        if data.len() < 11 {
            return Err(SaveError::Truncated);
        }
        self.state.tick = u32::from_le_bytes(data[5..9].try_into().expect("4 bytes"));
        self.state.rng = Rng::from_byte_state(data[9], data[10]);
        self.mobjs = Arena::new();
        let slots_len = u32::from_le_bytes(data[11..15].try_into().expect("4 bytes")) as usize;
        let mut pos = 15usize;
        for slot in 0..slots_len {
            if pos + 5 > data.len() {
                return Err(SaveError::Truncated);
            }
            let tag = data[pos];
            let generation =
                u32::from_le_bytes(data[pos + 1..pos + 5].try_into().expect("4 bytes"));
            pos += 5;
            if tag > 1 {
                return Err(SaveError::Corrupt);
            }
            if tag == 0 {
                self.mobjs.restore_slot(slot, generation, None);
                continue;
            }
            if pos + 55 > data.len() {
                return Err(SaveError::Truncated);
            }
            let read_u32 = |p: usize| u32::from_le_bytes(data[p..p + 4].try_into().expect("4"));
            let read_i32 = |p: usize| i32::from_le_bytes(data[p..p + 4].try_into().expect("4"));
            let base = Mobj {
                x: Fixed(read_i32(pos)),
                y: Fixed(read_i32(pos + 4)),
                z: Fixed(read_i32(pos + 8)),
                floor_z: Fixed(read_i32(pos + 12)),
                ceiling_z: Fixed(read_i32(pos + 16)),
                radius: Fixed(read_i32(pos + 20)),
                height: Fixed(read_i32(pos + 24)),
                angle: crate::tables::Angle(read_u32(pos + 28)),
                flags: MFlags(read_u32(pos + 32)),
                mom_x: Fixed(read_i32(pos + 36)),
                mom_y: Fixed(read_i32(pos + 40)),
                mom_z: Fixed(read_i32(pos + 44)),
                subsector: u16::from_le_bytes([data[pos + 48], data[pos + 49]]),
                player: data[pos + 52] != 0,
                sector: u16::from_le_bytes([data[pos + 50], data[pos + 51]]),
                type_id: u16::from_le_bytes([data[pos + 53], data[pos + 54]]),
                snext: None,
                sprev: None,
                block: None,
                bnext: None,
                bprev: None,
            };
            pos += 55;
            let block = read_opt_u32(data, &mut pos)?;
            let snext = read_opt_handle(data, &mut pos)?;
            let sprev = read_opt_handle(data, &mut pos)?;
            let bnext = read_opt_handle(data, &mut pos)?;
            let bprev = read_opt_handle(data, &mut pos)?;
            self.mobjs.restore_slot(
                slot,
                generation,
                Some(Mobj {
                    block,
                    snext,
                    sprev,
                    bnext,
                    bprev,
                    ..base
                }),
            );
        }
        // Thinkers.
        let thinker_slots = u32::from_le_bytes(data[pos..pos + 4].try_into().expect("4")) as usize;
        pos += 4;
        self.thinkers = Arena::new();
        self.sector_specialdata = vec![None; self.level.sectors.len()];
        for slot in 0..thinker_slots {
            if pos + 5 > data.len() {
                return Err(SaveError::Truncated);
            }
            let tag = data[pos];
            let generation =
                u32::from_le_bytes(data[pos + 1..pos + 5].try_into().expect("4 bytes"));
            pos += 5;
            let read_u32 = |p: usize| u32::from_le_bytes(data[p..p + 4].try_into().expect("4"));
            let read_i32 = |p: usize| i32::from_le_bytes(data[p..p + 4].try_into().expect("4"));
            match tag {
                0 => self.thinkers.restore_slot(slot, generation, None),
                1 => {
                    if pos + 23 > data.len() {
                        return Err(SaveError::Truncated);
                    }
                    let door = DoorThinker {
                        sector: u16::from_le_bytes([data[pos], data[pos + 1]]),
                        kind: match data[pos + 2] {
                            0 => DoorKind::Normal,
                            _ => DoorKind::Open,
                        },
                        direction: read_i32(pos + 3),
                        speed: Fixed(read_i32(pos + 7)),
                        top_wait: read_u32(pos + 11),
                        top_countdown: read_u32(pos + 15),
                        top_height: Fixed(read_i32(pos + 19)),
                    };
                    pos += 23;
                    self.thinkers
                        .restore_slot(slot, generation, Some(Thinker::Door(door.clone())));
                    self.sector_specialdata[door.sector as usize] =
                        Some(Handle::from_parts(slot as u32, generation));
                }
                2 => {
                    if pos + 24 > data.len() {
                        return Err(SaveError::Truncated);
                    }
                    let plat = PlatThinker {
                        sector: u16::from_le_bytes([data[pos], data[pos + 1]]),
                        speed: Fixed(read_i32(pos + 2)),
                        low: Fixed(read_i32(pos + 6)),
                        high: Fixed(read_i32(pos + 10)),
                        wait: read_u32(pos + 14),
                        count: read_u32(pos + 18),
                        status: match data[pos + 22] {
                            0 => PlatStatus::Up,
                            1 => PlatStatus::Down,
                            2 => PlatStatus::Waiting,
                            _ => PlatStatus::InStasis,
                        },
                        crush: data[pos + 23] != 0,
                    };
                    pos += 24;
                    self.thinkers
                        .restore_slot(slot, generation, Some(Thinker::Plat(plat.clone())));
                    self.sector_specialdata[plat.sector as usize] =
                        Some(Handle::from_parts(slot as u32, generation));
                }
                3 => {
                    if pos + 4 > data.len() {
                        return Err(SaveError::Truncated);
                    }
                    let mo_index = read_u32(pos) as usize;
                    pos += 4;
                    if mo_index >= self.mobjs.slots_len() {
                        return Err(SaveError::Corrupt);
                    }
                    let mo =
                        Handle::from_parts(mo_index as u32, self.mobjs.slot_generation(mo_index));
                    self.thinkers
                        .restore_slot(slot, generation, Some(Thinker::Mobj(mo)));
                }
                _ => return Err(SaveError::Corrupt),
            }
        }
        // Players.
        if pos + 1 > data.len() {
            return Err(SaveError::Truncated);
        }
        let player_count = data[pos] as usize;
        pos += 1;
        self.players.clear();
        for _ in 0..player_count {
            if pos + 28 > data.len() {
                return Err(SaveError::Truncated);
            }
            let player_read_u32 =
                |p: usize| u32::from_le_bytes(data[p..p + 4].try_into().expect("4"));
            let player_read_i32 =
                |p: usize| i32::from_le_bytes(data[p..p + 4].try_into().expect("4"));
            let mo_index = player_read_u32(pos);
            let mo_gen = player_read_u32(pos + 4);
            let player = Player {
                mo: Handle::from_parts(mo_index, mo_gen),
                cmd: TickCommand {
                    forward_move: data[pos + 8] as i8,
                    side_move: data[pos + 9] as i8,
                    angle_turn: i16::from_le_bytes([data[pos + 10], data[pos + 11]]),
                    chat_char: data[pos + 12],
                    buttons: data[pos + 13],
                },
                usedown: data[pos + 14] != 0,
                attackdown: data[pos + 15] != 0,
                health: player_read_i32(pos + 16),
                view_z: Fixed(player_read_i32(pos + 20)),
                bob: Fixed(player_read_i32(pos + 24)),
                view_height: VIEW_HEIGHT,
            };
            pos += 28;
            self.players.push(player);
        }
        // Rebuild the list heads from the restored links: a head is a mobj
        // whose previous link is None. Deterministic, no extra format data.
        self.sector_thing_heads = vec![None; self.level.sectors.len()];
        self.block_thing_heads = vec![
            None;
            (self.level.blockmap.columns as usize)
                * (self.level.blockmap.rows as usize)
        ];
        for slot in 0..self.mobjs.slots_len() {
            if !self.mobjs.slot_is_live(slot) {
                continue;
            }
            let handle = Handle::from_parts(slot as u32, self.mobjs.slot_generation(slot));
            let mobj = self.mobjs.slot_value(slot).expect("live slot");
            if mobj.sprev.is_none() && (mobj.sector as usize) < self.sector_thing_heads.len() {
                self.sector_thing_heads[mobj.sector as usize] = Some(handle);
            }
            if mobj.bprev.is_none()
                && let Some(block) = mobj.block
                && (block as usize) < self.block_thing_heads.len()
            {
                self.block_thing_heads[block as usize] = Some(handle);
            }
        }
        Ok(())
    }
}

/// Appends an optional handle: tag byte, index, generation.
fn write_opt_handle(out: &mut Vec<u8>, handle: Option<Handle<Mobj>>) {
    match handle {
        None => out.push(0),
        Some(handle) => {
            out.push(1);
            out.extend_from_slice(&handle.index().to_le_bytes());
            out.extend_from_slice(&handle.generation().to_le_bytes());
        }
    }
}

/// Reads an optional handle written by `write_opt_handle`.
fn read_opt_handle(data: &[u8], pos: &mut usize) -> Result<Option<Handle<Mobj>>, SaveError> {
    if *pos + 1 > data.len() {
        return Err(SaveError::Truncated);
    }
    let tag = data[*pos];
    *pos += 1;
    if tag == 0 {
        return Ok(None);
    }
    if *pos + 8 > data.len() {
        return Err(SaveError::Truncated);
    }
    let index = u32::from_le_bytes(data[*pos..*pos + 4].try_into().expect("4"));
    let generation = u32::from_le_bytes(data[*pos + 4..*pos + 8].try_into().expect("4"));
    *pos += 8;
    Ok(Some(Handle::from_parts(index, generation)))
}

impl GameState {
    // RNG state is serialised directly through Rng::state_bytes /
    // from_byte_state; the indices are plain bytes (ADR decision 3).
}

/// Appends an optional u32: tag byte, value.
fn write_opt_u32(out: &mut Vec<u8>, value: Option<u32>) {
    match value {
        None => out.push(0),
        Some(value) => {
            out.push(1);
            out.extend_from_slice(&value.to_le_bytes());
        }
    }
}

/// Reads an optional u32 written by `write_opt_u32`.
fn read_opt_u32(data: &[u8], pos: &mut usize) -> Result<Option<u32>, SaveError> {
    if *pos + 1 > data.len() {
        return Err(SaveError::Truncated);
    }
    let tag = data[*pos];
    *pos += 1;
    if tag == 0 {
        return Ok(None);
    }
    if *pos + 4 > data.len() {
        return Err(SaveError::Truncated);
    }
    let value = u32::from_le_bytes(data[*pos..*pos + 4].try_into().expect("4"));
    *pos += 4;
    Ok(Some(value))
}

impl Game {
    /// Live mobj handles in slot order (headless shell introspection).
    pub fn mobjs_handles(&self) -> Vec<crate::arena::Handle<crate::mobj::Mobj>> {
        self.mobjs.iter().map(|(handle, _)| handle).collect()
    }
}
