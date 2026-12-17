//! The mobj data model: map objects in a typed arena, ported from
//! `p_mobj.h` and the spawn semantics of `p_mobj.c`.

/// `MF_*` flag bits, verbatim from `p_mobj.h`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MFlags(pub u32);

impl MFlags {
    pub const SPECIAL: u32 = 1;
    pub const SOLID: u32 = 2;
    pub const SHOOTABLE: u32 = 4;
    pub const NOSECTOR: u32 = 8;
    pub const NOBLOCKMAP: u32 = 16;
    pub const AMBUSH: u32 = 32;
    pub const JUSTHIT: u32 = 64;
    pub const JUSTATTACKED: u32 = 128;
    pub const SPAWNCEILING: u32 = 256;
    pub const NOGRAVITY: u32 = 512;
    pub const DROPOFF: u32 = 0x400;
    pub const PICKUP: u32 = 0x800;
    pub const NOCLIP: u32 = 0x1000;
    pub const SLIDE: u32 = 0x2000;
    pub const FLOAT: u32 = 0x4000;
    pub const TELEPORT: u32 = 0x8000;
    pub const MISSILE: u32 = 0x10000;
    pub const DROPPED: u32 = 0x20000;
    pub const SHADOW: u32 = 0x40000;
    pub const NOBLOOD: u32 = 0x80000;
    pub const CORPSE: u32 = 0x100000;
    pub const INFLOAT: u32 = 0x200000;
    pub const COUNTKILL: u32 = 0x400000;
    pub const COUNTITEM: u32 = 0x800000;
    pub const SKULLFLY: u32 = 0x1000000;
    pub const NOTDMATCH: u32 = 0x2000000;
    pub const TRANSLATION: u32 = 0xc000000;
    pub const TRANSSHIFT: u32 = 26;

    /// `MFlags` as the raw u32, for serialisation.
    pub fn bits(self) -> u32 {
        self.0
    }

    /// True when any of the bits in `other` are set.
    pub fn any(self, other: u32) -> bool {
        self.0 & other != 0
    }
}

impl std::ops::BitOr for MFlags {
    type Output = MFlags;
    fn bitor(self, other: MFlags) -> MFlags {
        MFlags(self.0 | other.0)
    }
}

/// Spawn parameters: everything `P_SpawnMobj` takes from `mobjinfo_t` for
/// the fields the early simulation needs. The per-type table arrives with
/// `info.c`'s port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MobjSpawn {
    pub radius: crate::fixed::Fixed,
    pub height: crate::fixed::Fixed,
    pub flags: MFlags,
    /// Explicit z: `None` places on the floor; the `ON_FLOOR_Z` /
    /// `ON_CEILING_Z` sentinels mirror `p_mobj.c`.
    pub z: Option<crate::fixed::Fixed>,
}

/// `ONFLOORZ`: spawn z sentinel meaning "on the sector floor".
pub const ON_FLOOR_Z: i32 = i32::MIN;
/// `ONCEILINGZ`: spawn z sentinel meaning "hang from the ceiling".
pub const ON_CEILING_Z: i32 = i32::MAX;

/// A map object. Position is world-fixed; velocities are per-tick deltas.
/// State/frame/tics arrive with the states table port; thinker links are
/// the `Thinker` enum's job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mobj {
    pub x: crate::fixed::Fixed,
    pub y: crate::fixed::Fixed,
    pub z: crate::fixed::Fixed,
    /// Floor and ceiling under this mobj at spawn/last position update
    /// (`floorz`, `ceilingz`).
    pub floor_z: crate::fixed::Fixed,
    pub ceiling_z: crate::fixed::Fixed,
    pub radius: crate::fixed::Fixed,
    pub height: crate::fixed::Fixed,
    pub angle: crate::tables::Angle,
    pub flags: MFlags,
    /// Per-tick velocity, port of `momx/momy/momz`.
    pub mom_x: crate::fixed::Fixed,
    pub mom_y: crate::fixed::Fixed,
    pub mom_z: crate::fixed::Fixed,
    /// True for the player's mobj (affects `ML_BLOCKMONSTERS`).
    pub player: bool,
    /// The thing type, port of `mobj_t::type` (`MT_*` editor numbers).
    pub type_id: u16,
    /// Subsector index resolved at spawn/last move (`R_PointInSubsector`).
    pub subsector: u16,
    /// Sector of the subsector (`subsector_t::sector`), set by
    /// `P_SetThingPosition`.
    pub sector: u16,
    /// Sector thing-list links, port of `snext/sprev` (unless
    /// `MF_NOSECTOR`).
    pub snext: Option<crate::arena::Handle<Mobj>>,
    pub sprev: Option<crate::arena::Handle<Mobj>>,
    /// Flattened blockmap index of the centre block, port of the thing's
    /// blockmap link (unless `MF_NOBLOCKMAP`).
    pub block: Option<u32>,
    /// Block thing-list links, port of `bnext/bprev`.
    pub bnext: Option<crate::arena::Handle<Mobj>>,
    pub bprev: Option<crate::arena::Handle<Mobj>>,
}
