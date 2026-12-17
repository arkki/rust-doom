//! The `Game` shell: level, tick counter, RNG state, serialisation.
//!
//! Time enters only through the tick count (ADR 0001, decisions 2 and 3):
//! the platform decides when a tick is due and hands over one
//! `TickCommand` per player. Everything mutable lives here; static level
//! data is rebuilt from the WAD on load and on restore, so the dynamic
//! serialisation stays small. The format below is the prototype for the
//! real save format (ADR 0003); it stores authored state only.

use crate::arena::{Arena, Handle};
use crate::fixed::Fixed;
use crate::input::TickCommand;
use crate::level::{Level, LevelError, build_level, point_in_subsector};
use crate::mobj::{MFlags, Mobj, MobjSpawn, ON_CEILING_Z, ON_FLOOR_Z};
use crate::rng::Rng;
use crate::tables::Angle;
use doom_wad::WadSet;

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
}

/// A loaded game: validated level plus mutable state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    level: Level,
    state: GameState,
    mobjs: Arena<Mobj>,
    /// Heads of the sector thing lists, port of `sector_t::thinglist`.
    sector_thing_heads: Vec<Option<Handle<Mobj>>>,
    /// Heads of the blockmap thing lists, flattened (column-major).
    block_thing_heads: Vec<Option<Handle<Mobj>>>,
}

impl Game {
    /// Builds the level from the WAD set and starts fresh state.
    pub fn load_level(set: &WadSet, map: &str) -> Result<Game, LevelError> {
        let level = build_level(set, map)?;
        Ok(Game {
            sector_thing_heads: vec![None; level.sectors.len()],
            block_thing_heads: vec![
                None;
                (level.blockmap.columns as usize)
                    * (level.blockmap.rows as usize)
            ],
            level,
            state: GameState {
                tick: 0,
                rng: Rng::new(),
            },
            mobjs: Arena::new(),
        })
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

    /// The tick counter since level start.
    pub fn tick_count(&self) -> u32 {
        self.state.tick
    }
    /// Advances the world one tick, consuming one command per player.
    ///
    /// In M2 there are no thinkers yet, so the tick advances the counter
    /// and leaves the commands unused (documented; M3 wires them into
    /// `G_Ticker`'s player think path). The RNG is gameplay state: any
    /// gameplay randomness consumed inside a tick is part of the
    /// serialised state, keeping runs reproducible.
    pub fn tick(&mut self, commands: &[TickCommand]) {
        let _ = commands; // wired into the simulation in M3
        self.state.tick = self.state.tick.wrapping_add(1);
    }

    /// Read-only access to the built level for renderers and UI.
    pub fn level(&self) -> &Level {
        &self.level
    }

    /// Appends the canonical serialisation of the dynamic state.
    ///
    /// Mobjs are stored per arena slot (tag + generation + payload), so a
    /// restore rebuilds the arena exactly — free slots, generations and
    /// the ascending free order included.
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
                write_opt_u32(out, mobj.block);
                write_opt_handle(out, mobj.snext);
                write_opt_handle(out, mobj.sprev);
                write_opt_handle(out, mobj.bnext);
                write_opt_handle(out, mobj.bprev);
            }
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
            if pos + 52 > data.len() {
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
                sector: u16::from_le_bytes([data[pos + 50], data[pos + 51]]),
                snext: None,
                sprev: None,
                block: None,
                bnext: None,
                bprev: None,
            };
            pos += 52;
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
