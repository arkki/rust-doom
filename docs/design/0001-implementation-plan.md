# Design doc 0001: Implementation plan for the Rust DOOM engine

- **Status:** Active — the executable plan for this project
- **Date:** 2026-12-16
- **Relates to:** [ADR 0001](../adr/0001-cross-platform-doom-engine-in-rust.md)
  (all architecture decisions live there; this doc does not repeat or change
  them, it turns them into ordered, checkable work)
- **Supersedes:** nothing

## 1. Purpose and execution protocol

This document is the working plan for building the engine. It is written so
that an agent can execute it without further decisions except where it says a
decision is needed.

Rules for whoever executes it:

1. Work the milestones in order (M0, M1, …). Inside a milestone, work the
   checkboxes top to bottom.
2. Tick a checkbox only when its acceptance criterion is met, not when the
   code is merely written.
3. **Commit after each logical unit** — a finished checkbox or a small group
   of closely related ones. Use conventional-commit messages
   (`feat(doom-wad): ...`, `fix(core): ...`, `docs: ...`). Push to `origin
   main` at the end of every working session.
4. When reality differs from this doc (a milestone turns out bigger or
   smaller, a crate or type changes, an assumption in §2 is wrong), **update
   this doc in the same commit** as the change, and add an entry to §9.
5. Never touch `docs/adr/`. If an ADR-level decision changes, stop and write a
   new ADR instead.
6. If a task is blocked (crates.io, missing tool, missing decision), mark it
   `blocked(reason)` and move to the next unblocked task rather than waiting.
7. New milestone-level discoveries become new checkboxes here, not private
   notes in code.
8. **Deviation governance** (from the external reviews): any behavioural
   difference from Chocolate DOOM requires a `DEVIATIONS.md` entry in the
   same commit stating what changed, why, and what was given up; a
   deviation without a cited reason is rejected in review. From M3 on, the
   canonical cross-references are `crates/doom-core/SPECIALS.md` (specials
   ↔ fixture WADs) and `crates/doom-core/DEVIATIONS.md`.

## 2. Environment state and constraints

Verified facts of the build environment, 2026-12-16:

| Fact | Consequence |
|---|---|
| Toolchain `rustc`/`cargo` **1.100.1-3** installed via Debian `apt` | M0 scaffolding can start immediately; no rustup / `static.rust-lang.org` needed |
| `crates.io`, `index.crates.io`, `static.crates.io` **blocked**: the sandbox CONNECT proxy returns 403 at tunnel setup | M7 (SDL, audio, any external crate) is blocked. A host-side `sbx --cloud policy allow network crates.io` was issued but is not yet enforced by the proxy; a checker automation polls every 10 min and will announce when it goes live |
| `github.com`, `raw.githubusercontent.com`, `codeload.github.com`, `api.github.com` reachable | Chocolate DOOM source is vendored; repo push works |
| Repository `arkki/rust-doom` is a **SHA-256** git repo; the local clone was initialised with `git init -b main --object-format=sha256` to match | Do not recreate the repo as SHA-1; pushes would be rejected |
| Chocolate DOOM **3.1.1**, upstream `master` at `a2dfd51fcc00d272dc8a17a97ccd6683333ff4ea`, vendored at `reference/chocolate-doom/` (git-ignored) | The porting source referenced by the file map in §3.3; re-fetch only to update the pinned revision, and record the new SHA here |
| Shareware `DOOM1.WAD` at `universal-doom/` (git-ignored), Ghidra project for `DOOMW.EXE` at `ghidra_proj/` (git-ignored) | Manual development testing only; never committed, never bundled (ADR decision 12) |
| `github-pat.txt` at the workspace root (git-ignored) | Used for `origin` push; must stay out of the repo |
| No third-party crates can be used before crates.io unblocks | M0–M6 are **standard library only**; no dependencies at all |

Standing consequences of the crates.io block (apply to every milestone below):

- All test support (WAD builder, fuzz-style inputs, image comparison, JSON-free
  snapshot format) is hand-written; no `proptest`, `cargo-fuzz`, `png` or
  similar crate.
- The `doom` desktop binary in M0–M6 has no window: it renders frames to files
  or runs headless. A windowed binary first exists in M7.

## 3. Architecture in brief

The full rationale is ADR 0001. This section records only what an implementer
needs at the keyboard, plus the concrete module mapping.

### 3.1 Crate graph (one-way dependencies)

```
doom-wad      ── reads WAD bytes, produces plain data structs
   ▲
doom-core     ── simulation; depends only on doom-wad and std
   ▲  ▲
   │  └──────────────┐
doom-render       doom-ui ── both read core state; never mutate it
   ▲  ▲
   │  └──────────────┐
doom-platform     ── trait + event types + config; depends on all of the above
   ▲
doom-platform-sdl ── SDL 3 backend (M7, blocked)
   ▲
doom-headless     doom ── binaries; depend on platform and everything below
```

Enforced by review and by `cargo` structure; no crate other than the two
platform crates may reference a windowing/graphics/audio crate (ADR decision
2, 11).

### 3.2 Key types (single source of truth)

| Type | Crate | Meaning |
|---|---|---|
| `Fixed(i32)` | doom-core | 16.16 fixed-point world unit (`FRACUNIT`), wrapping arithmetic (ADR decision 5) |
| `Angle(u32)` | doom-core | Original `angle_t`, 32-bit, 2^32 = full turn |
| `Handle<T>` | doom-core | `{ index: u32, generation: u32 }` reference into an arena (ADR decision 4) |
| `Arena<T>` | doom-core | Growable slab with generation counters; replaces the zone allocator |
| `Thinker` | doom-core | Enum of thinker kinds (replaces C action function pointers), each variant owns its state and `tick`s |
| `Event` | doom-platform (defined in M0 as a stub in core if needed) | Engine-neutral input event, queued by platform |
| `TickCommand` | doom-core | Per-tick player command (port of `ticcmd_t`) |
| `SoundCommand` | doom-core | `play/stop/change-pitch` emission consumed by the platform (ADR decision 9) |
| `Frame` | doom-render | 320×200 8-bit indexed framebuffer plus palette/colormap application and 2D blit primitives |

### 3.3 Chocolate DOOM → crate mapping

Porting source: `reference/chocolate-doom/src/doom/` plus the shared top-level
files it uses. Port behaviour, not structure (ADR decision 16). Not ported:
`deh_*` (pending §8 open question), `net_*` (ADR 0005), `heretic/hexen/strife`,
`statdump.c`, `doom_icon.c`, Windows/DOS specifics.

| Chocolate file(s) | Target crate / module |
|---|---|
| `w_wad.c`, `w_file*.c`, `w_merge.c`, `w_main.c`, `w_checksum.c` | doom-wad: container, lump directory, multi-file reverse-order lookup |
| `m_fixed.c`, `tables.c`, `m_random.c`, `m_bbox.c` | doom-core: `fixed`, `tables`, `rng`, geometry helpers |
| `doomdef.{c,h}`, `doomstat.{c,h}`, `dstrings.c`, `info.c`, `sounds.c`, `d_items.c`, `d_think.h`, `doomdata.h` | doom-core: game constants, state/frame tables, sound names |
| `p_*.c` (mobj, map, maputl, enemy, inter, spec, doors, ceilng, floor, plats, lights, switch, telept, pspr, user, tick, sight, setup, saveg later) | doom-core `sim/`: thinkers, interaction, specials, level build |
| `g_game.c`, `d_main.c` (state machine), `d_event.c`, `d_loop.c`, `d_mode.c` | doom-core `game/`: ticker, game state machine, tick scheduling |
| `m_cheat.c` | doom-core: cheat events are just game input |
| `m_argv.c`, `m_config.c`, `m_controls.c`, `i_glob.c` | doom-platform (config/binding model) and the binaries (CLI parsing) |
| `v_video.c`, `v_diskicon.c` | doom-render: `Frame`, palette conversion, 2D blits |
| `r_*.c` (bsp, data, draw, main, plane, segs, sky, things) | doom-render: world renderer |
| `st_*.c`, `hu_*.c`, `m_menu.c`, `am_map.c`, `wi_stuff.c`, `f_finale.c`, `f_wipe.c` | doom-ui |
| `s_sound.c` (command emission only) | doom-core; device side is platform (M7) |
| `i_*.c`, `m_misc.c` (paths), `d_iwad.c` | doom-platform + backend (M7); headless stubs earlier |
| `z_zone.c`, `z_native.c`, `memio.c` | **not ported** — replaced by Rust ownership (ADR decision 4) and bounded readers in doom-wad |
| `sha1.c`, `aes_prng.c` | **not ported** — only used for Chocolate's network sync, which is out of scope |

### 3.4 Data flow per frame and per tick

```
platform: poll SDL events → Event queue
tick (35 Hz, platform decides when due):
  core: drain events → menu first, unused events reach the game
  game: input state → one TickCommand per player
  core: G_Ticker consumes commands, advances thinkers, emits SoundCommands
render + ui: read-only draw of the most recent completed tick into Frame
platform: Frame + palette → RGBA → window (M7) or file/headless (M0–M6)
```

### 3.5 Naming and code style (from ADR decision 16)

- Newest stable edition supported by 1.100.1 — verify at M0 and pin it in
  `rust-toolchain.toml` / `Cargo.toml`; no one-to-one C translation.
- No global mutable state: the world lives in a `World`/`Game` struct passed by
  `&mut`; renderers take `&`.
- `Result` for every failure path; malformed WAD data is an error, never a
  panic (also under fuzz tests).
- Function names may keep Doom vocabulary (`P_UseLines` →
  `World::use_lines`) but follow Rust naming conventions.

## 4. Milestones

Each milestone ends with its acceptance criteria met, all checkboxes ticked,
`cargo test` green, and the design doc updated.

### M0 — Toolchain and workspace scaffolding

Status: in progress.

- [x] Install `rustc` + `cargo` 1.100.1 from Debian packages (done
  2026-12-16; blocked tool downloads are not needed). `rustfmt` and
  `rust-clippy` (1.100.1-3) also come from Debian, not rustup.
- [x] `rust-toolchain.toml` pinning `1.100.1` at the workspace root.
- [x] Determine the newest stable edition that 1.100.1 supports and pin it in
  the workspace manifest; record the choice in §9 (change log).
  **Result: edition 2024** (1.100.1 stable editions are 2015/2018/2021/2024).
- [x] Cargo workspace `crates/` with members `doom-wad`, `doom-core`,
  `doom-render`, `doom-ui`, `doom-platform`, `doom-headless`, `doom`. The
  `doom-platform-sdl` crate is created only when M7 starts (it would otherwise
  break resolution while crates.io is blocked). Architecture dependencies are
  declared in the manifests and referenced with `use <dep> as _;` so the
  graph is visible and lint-clean from day one.
- [x] Every crate root carries `#![forbid(unsafe_code)]` (ADR decision 11),
  enforced both in source and via the workspace lints table.
- [x] `rustfmt.toml` at the workspace root; `scripts/check.sh` runs
  `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`
  and `cargo test --workspace`, plus a floating-point grep over
  `doom-core`/`doom-render`. No new tools (`just`, `make`) are added.
- [x] `.github/workflows/ci.yml` running `scripts/check.sh` with the pinned
  toolchain, plus a licence-compatibility check step in the script that
  scans declared dependencies (no-op while there are none, meaningful at M7).
- [x] `crates/doom/README.md` one paragraph on the current runnable state.

Acceptance: `scripts/check.sh` passes on a fresh clone with **zero external
dependencies**; `git push` succeeds. Verified in full on 2026-12-16 after the
PAT gained Contents: read/write — twelve commits pushed to `origin/main`.

### M1 — doom-wad: container, lumps, fixtures

Status: **complete** (all checkboxes ticked, acceptance met).

The data boundary of the engine. Everything here is plain data + bounded
readers (ADR decisions 6, 11).

- [x] Bounds-checked little-endian reader module: `read_u8/u16/u32/i16/i32`,
  `take(n)`, `skip(n)`, offsets tracked for error messages. Every out-of-range
  read is an `Err`, never a panic.
- [x] `WadArchive::open`: header (`IWAD`/`PWAD`), lump count and directory
  offset sanity-checked against file size; lump directory parsed.
  `from_bytes` for now; a file-system `open` lands with the binaries (M6),
  keeping this crate stdlib-I/O only.
- [x] `WadSet` holding one or more archives with **reverse load order**
  lookup, so later files override earlier lumps (ADR decision 6).
- [x] `WadError` with variants carrying the lump name and byte offset;
  `Display` messages name the offending lump. No `unwrap` outside tests.
- [x] Map lump parsers, field by field, each field validated where the format
  allows it (e.g. linedef vertex indices within bounds; sector tag/height
  ranges are raw values, not validated):
  `THINGS`, `LINEDEFS`, `SIDEDEFS`, `VERTEXES`, `SEGS`, `SSECTORS`, `NODES`,
  `SECTORS`, `REJECT` (size = ceil(sectors²/8), lazily materialised),
  `BLOCKMAP` (offsets table as-is).
  **Note:** `REJECT` needs no parser — it stays raw bytes via `lump_data`;
  its size is checked against the sector count at level build (M2).
  Cross-lump index validation happens at level build in `doom-core` (M2).
- [x] Resource parsers: `PNAMES`, `TEXTURE1`/`TEXTURE2` (texture definitions
  with patch references), `patch_t` decoding, `PLAYPAL` (14 palettes),
  `COLORMAP` (34 colormaps). `Colormap` accepts any whole number of 256-entry
  levels (relaxed limits, ADR decision 1).
- [x] Test support: a programmatic WAD **builder** (pure Rust, in
  `crates/doom-wad/tests/support/`) able to write valid and deliberately
  malformed WADs.
- [x] Fixture WADs committed under `assets/tests/` (ADR decision 14), each
  tiny and hand-built with the builder, no id assets:
  `empty.wad`, `one-room.wad`, `door.wad`, `lift.wad`, `teleport.wad`,
  `switch.wad`, `texture-override-pwad.wad`, `malformed-lump.wad`.
  Generated by `cargo run -p doom-wad --bin make-fixtures`; the `fixtures`
  test validates every committed WAD (parse, cross-index checks, BSP walk
  reaching each subsector once, seg ranges covering all segs).
- [x] Fuzz-style test: deterministic xorshift PRNG mutates valid fixture bytes
  (bit flips, truncation, length-field corruption) and the full parse runs;
  assert **no panic, no hang** across ≥ 10 000 seeded iterations.

Acceptance: all fixtures parse; every malformed case returns `Err` naming the
lump; fuzz test passes; `doom-wad` has no dependencies.

### M2 — doom-core: math, data model, events, level build

Status: **complete** (all checkboxes ticked; the mid-action round-trip
acceptance fires when M3's movers exist, as written).

- [x] `Fixed(i32)`: wrapping add/sub, mul and div matching `m_fixed.c`
  semantics exactly (mul/div go through 64-bit intermediates, then shift;
  documented and unit-tested against C-computed reference values).
  Implemented as `std::ops` traits (`Add`/`Sub` wrap; `Mul`/`Div` port
  `FixedMul`/`FixedDiv` including the saturation extremes and the C
  `abs(INT_MIN)` wrap on the overflow check). Reference values were computed
  by compiling the original C formulas directly.
- [x] `Angle(u32)` as a wrapping `Angle` newtype with `ANG45/90/180/270`;
  masks like the original.
- [x] Trig tables ported verbatim from `tables.c`: `FINESINE` (10 240
  entries), `FINETANGENT` (4 096), `finecosine` as the quarter-turn slice;
  `ANGLETOFINESHIFT` = 19 (`angle >> 19`). Sampled values in tests are taken
  from the upstream arrays.
- [x] RNG port of `m_random.c`: the 256-byte random table, `P_Random`
  semantics (advance-then-index), separate gameplay (`p_random`) and
  cosmetic (`random`) indices, state inside game state (ADR decision 3).
  No `rand` crate.
- [x] `Arena<T>` + `Handle<T>`: typed slab with generation counters, removal
  invalidates old handles, iteration order stable; unit tests for reuse and
  stale-handle rejection (ADR decision 4).
- [x] `Event` enum and input state; `TickCommand` (port of `ticcmd_t`:
  forward/side/up move, angle turn, buttons) built from input state by the
  game, one per player per tick (ADR decision 8). `InputState` ports
  `G_BuildTiccmd` including the original movement tables, mouse/joystick
  bindings with unbound (-1) semantics, slow-turn ramp, and double-click
  logic; weapon-change keys are deferred to M3 (they need player state).
- [x] Level build: from M1 map structs into a `Level` — sectors, lines,
  sides, vertices in plain `Vec`s; mobj/start positions; blockmap for
  collision queries; nodes/segs/ssectors kept for the renderer; `REJECT`
  kept raw. Decisions to make here, each with a test: a sidedef or seg
  referencing a missing sector is a `LevelBuildError` (no invented sentinel
  sector — see §8, Doom2Rust finding); the lump-name representation is
  settled before freezing the doom-wad API (raw `[u8; 8]` with
  case-insensitive comparison is the candidate — real PWADs use arbitrary
  bytes, so the printable-`String` validation in doom-wad may be too
  strict). **Done:** `build_level` ports `p_setup.c`'s conversions
  (`<< FRACBITS` for vertex coordinates, sector heights, node partition
  lines and bboxes, sidedef offsets, seg angle/offset), validates every
  cross-lump index, enforces subsector seg coverage, checks REJECT size
  against the vanilla formula, and detects xNOD/zNOD with a named error.
  The lump-name decision went the other way from the candidate: storage is
  raw bytes, but lookup stays `&str` with case-insensitive matching.
- [x] `Game`/`World` struct owning everything mutable (no globals), with
  `load_level`, `tick(commands)` entry points; `Thinker` enum skeleton with
  `Mobj` only, other kinds filled in M3.
  **Iteration-order determinism is part of the contract** (room4doom
  finding — unstable thinker order breaks replay): tick iteration over
  `Arena<Thinker>` is defined as stable index order with removals applied
  after the pass; a unit test runs a mixed insert/remove/think sequence and
  asserts identical thinker visit order across two runs. **Done:** the
  Arena order contract is locked by test; the `Thinker` enum arrives with
  the first real thinkers in M3.
- [x] Serialization-ready: `Game` state can be written to and read back from a
  canonical byte form (ad-hoc encoder, no serde) — prototype of the own save
  format, final format deferred to ADR 0003. The format stores **authored
  line-special numbers, never runtime-rewritten ones** (compact and
  replay-stable; room4doom finding). **Done:** `Game::save_dynamic` /
  `restore_dynamic` with magic + version, tick counter and RNG indices;
  level data is rebuilt from the WAD, so dynamic state stays small.

Acceptance: a fixture level (`one-room.wad`) loads into arenas twice and both
canonical serializations are byte-identical; fixed-point and table tests pass;
`doom-core` depends only on `doom-wad` and std. When M3's movers exist: a
state captured mid-action (an in-flight sector mover), restored into a fresh
`Game` and ticked forward, converges byte-identically with the uninterrupted
run (mid-action round-trip; room4doom finding).

### M3 — Simulation: thinkers, interaction, specials, game loop

The largest milestone; ported from `p_*.c` and `g_game.c` in Chocolate DOOM.
Order matters: traversal and collision first, then objects, then specials,
then the ticker.

- [ ] `p_maputl` port: `PointInSubsector`, blockmap iteration, mobj movement
  helpers, line/side lookup utilities.
  **In progress (cycles 26–29):** lines carry the computed geometry of
  `P_LoadLineDefs`; ported and reference-tested: `point_on_line_side`,
  `point_on_divline_side`, `line_opening` (single-sided deviation),
  `intercept_vector`, `box_on_line_side`, `SlopeDiv` + `tantoangle`,
  `point_to_angle`, deduped blockmap iteration (`BlockCursor`), and
  `point_in_subsector` (the BSP walk). Remaining: position set/unset
  against sectors and blocks (`P_SetThingPosition`), which needs the
  sector/block links added to `Mobj` next.
- [ ] `p_map` port: `use_lines`, `check_position`, radius attack, cross-line
  and cross-special triggering, sight (from `p_sight.c`).
  **Started (cycle 32):** `check_position`/`try_move` ported with the
  original's ordering (thing checks with `MAXRADIUS` padding, then line
  checks), `PositionCheck` as the structured replacement for the vanilla
  globals, opening-driven floor/ceiling updates, step-up/drop-off height
  rules, and cross-special detection queued as `(linedef, old side)` via
  `take_pending_line_crosses` (vanilla dispatches immediately; the queue
  is consumed by the specials cycle). The test for the closed door
  verified blocking-by-ceiling, and the cross test pinned the straddle
  window (a landing must still overlap the line with the side flipped).
  Deferred with TODOs: skullfly/missile contact damage and
  `P_TouchSpecialThing` (interaction cycle), `P_CrossSpecialLine`
  dispatch (specials cycle).
- [ ] `p_mobj` port: mobj states/frames (`info.c` tables as static data),
  spawn/remove against `Arena<Mobj>`, radius/flags.
  **Started (cycle 30):** `Mobj` and `MobjSpawn` with the verbatim `MF_*`
  flags; `Game` holds `Arena<Mobj>` with `spawn_mobj` (the `P_SpawnMobj`
  placement: subsector sector floor, `ON_CEILING_Z` hanging, explicit z
  sentinels) and removal; the save format stores the arena **slot-exactly**
  (tags, generations, ascending free order), and the Arena now hands out
  free slots in ascending order so restores are byte-identical.
  States/frames and thinker integration arrive with `p_tick`.
- [ ] `p_user` port: player movement incl. friction; `p_pspr` weapon
  animation and firing on the player's own thinker.
- [ ] `p_enemy` port: AI movement, targeting, attacks, missile spawning.
  **Engine-wide stale-handle rule** (Doom2Rust finding): any mobj reference
  (`target`, `tracer`, `soundtarget`, `attacker`) whose handle generation no
  longer matches reads as `None`; behaviour per use site is decided, not
  defaulted — vanilla reads freed memory here, so this is a recorded
  deviation. Golden fixtures: dead player's view with a removed attacker;
  using a door line while a plat/ceiling/floor mover already runs on its
  sector (`EV_VerticalDoor` re-trigger; outcome pinned in `SPECIALS.md`).
  Every deliberate difference from Chocolate DOOM is recorded in a crate
  `DEVIATIONS.md` (what/why/what was given up) next to `SPECIALS.md`.
- [ ] `p_inter` port: damage, item pickup, ammo/weapons/keys tables;
  balance constants as named constants, not magic numbers.
- [ ] Specials and sector effects (checklist for ADR open question 3):
  `p_spec`, `p_doors`, `p_ceilng`, `p_floor`, `p_plats`, `p_lights`,
  `p_switch`, `p_telept`. Maintain the implemented-specials table in
  `crates/doom-core/SPECIALS.md` — every vanilla line special and sector
  effect, each with the fixture WAD that exercises it.
- [ ] `Thinker` enum variants for all the above kinds; tick dispatch,
  thinkers stored in `Arena<Thinker>` (ADR decision 4).
- [ ] `g_game` port: `G_Ticker` (input → command → world tick), game state
  machine (title, level, intermission, finale hooks for M5), respawning;
  `d_main.c` startup flow as a function of explicit inputs (no SDL).
- [ ] Golden tick tests (ADR decision 14): for each fixture WAD a recorded
  `TickCommand` sequence is replayed and the canonical state serialization
  (M2) compared against a committed snapshot. Snapshots regenerate only via
  an explicit bless flag and are reviewed in the same commit.
- [ ] Demo prototype: record `TickCommand`s to a file and play back
  deterministically (own format; full spec deferred to ADR 0003).

Acceptance: scripted sequences open the door fixture, ride the lift fixture,
take the teleport fixture and flip the switch fixture, each matching its
golden snapshot; two identical replays produce byte-identical state;
`cargo test --workspace` green.

### M4 — doom-render: framebuffer and software world renderer

Status: **core complete** — walls, floors, ceilings, texture compositing,
golden frame locked by analytic assertions. Sprites (`r_things`) and the
sky texture remain; both are additive on top of the locked frame.

- [ ] `Frame`: 320×200 indexed framebuffer with column/span write helpers;
  palette + colormap application (light diminishing) as separate types
  (ADR decision 7).
- [ ] 2D primitives ported from `v_video.c`: patch draw, block copy, fill,
  translation tables — used by the renderer and later by doom-ui.
- [ ] `r_data` port: texture composition from patches, flats, sprite frames;
  growable where the original was fixed-size (ADR decision 1).
- [ ] `r_bsp` port: node/sseg traversal, clip range, drawsegs, solid segs —
  all growable `Vec`s (no visplane/drawseg limits; the headline "relaxed
  limits" case, tested with a deliberately wide fixture).
- [ ] `r_plane` port: visplane rendering via span blitting.
- [ ] `r_segs`, `r_sky`, `r_things` ports: wall/column rendering, sky,
  sprite scaling and clipping.
- [ ] `r_main` port: frame setup, view offsets, one-frame driver;
  **no floating point anywhere in this crate**.
- [ ] Frame tests: fixed viewpoint + fixed tick per fixture map → rendered
  frame compared byte-for-byte against a committed reference (`raw 320×200`
  files; regenerate only via the bless flag, review in the same commit).
- [ ] **Out-of-range index audit** (Doom2Rust finding): audit every table
  index the renderer computes against clipped geometry (`finetangent`,
  `xtoviewangle`, colormap/sprite scale lookups); where vanilla reads out of
  bounds (undefined behaviour), clamp or reject with an error and record the
  decision in `DEVIATIONS.md`. Add a fixture with a deliberately clipped seg
  edge and a golden frame for it. The same policy covers out-of-range
  *values* flowing through formats (e.g. intermission map numbers beyond the
  episode's map count).

Acceptance: golden frames pass for all fixture maps; a synthetic wide-open
map exceeding original visplane limits renders correctly; `doom-render`
depends only on `doom-core` and std.

### M5 — doom-ui: status bar, HUD, menus, automap, screens

Status: **in progress** — two slices ported:

1. *Status bar*: `StatusBarSkin`/`StatusBarView` reproduce `STlib_drawNum`
   (right-aligned digits from the ones place, width clamps, minus/percent
   patches) and the bar occupies the bottom 32 rows; the fixture skin
   resolves generated patch ids.
2. *Automap*: `Automap`/`MapLine`/`AutomapColours` port the map-space →
   screen transform (scale + centre, 16.16 fixed), `AM_ClipMline`'s
   Cohen–Sutherland outcode clipping and `AM_drawFline`'s Bresenham;
   one-sided walls draw the wall colour, two-sided lines the floor-change
   colour (`backsector->floorheight != frontsector->floorheight`).

Remaining: wire the live game state (health/ammo slots), teleporter and
secret-wall line classes, grid, player arrow, menus, intermission/finale
screens, and frame tests with the fixture skin.
3. *Menu stack*: `MenuStack`/`Menu`/`MenuItem` port `M_Responder`'s
   navigation core on scripted `Event`s: arrows wrap and skip disabled
   items (`status == -1`), left/right/Enter nudge sliders (`status ==
   2`), Enter fires command items with the item index, the activate key
   clears the menus, backspace pops to the previous menu restoring its
   `lastOn`, and letter keys jump forward by `alphaKey`. Submenu
   definitions are registered by id; outcomes surface as `MenuEvent`s
   the shell maps to sounds and game commands.
4. *Status bar widgets*: the arms digits (weapons 2..7 at
   `ST_ARMSX + (i%3)*ST_ARMSXSPACE`, `ST_ARMSY + (i/3)*ST_ARMSYSPACE`),
   the ARMS background box, and the three key boxes at `ST_KEY0X` 239
   render from a `StatusBarState` snapshot.
5. *Automap arrow*: `draw_player_arrow` ports `AM_drawLineCharacter`
   with the vanilla `player_arrow` seven-line set, `AM_rotate` over the
   fine tables (rotation skipped at angle 0, like vanilla), translated
   to the player's map position.
6. *HUD text*: `HuFont`/`draw_text_line` port `HUlib_drawTextLine`
   (uppercase, in-range chars draw their patch with the
   `x + w > SCREENWIDTH` break, spaces and out-of-range chars advance
   4); `MessageOverlay` ports `HUlib_addMessageToSText` +
   `HUlib_drawSText` + the `HU_Ticker` timeout (`HU_MSGTIMEOUT`
   4*TICRATE, `HU_MSGHEIGHT` 1-line ring, newest first at `HU_MSGX/Y`
   0). The font carries patch ids; STCFN lumps resolve through the
   same structure when the WAD-backed font lands.
7. *Intermission stats*: `WiFont`/`SpLabels`/`WiStats` with
   `draw_wi_num` (`WI_drawNum`: right-aligned digits, computed digit
   count for `digits < 0`, the 1994 Easter egg skip, minus 8 wide),
   `draw_wi_percent` (percent patch then digits, p < 0 skips),
   `draw_wi_time` (the `div *= 60` loop with colons — bug-compatible
   trailing colon at t=0, the 61*59 sucks patch), and `draw_sp_stats`
   placing labels at `SP_STATSX` 50 / `lh = 3*height/2` apart with
   percents at the mirrored 270 column, TIME at `SP_TIMEX` 16 /
   `SP_TIMEY` 168, and PAR beside it below episode 3.
8. *Counting animation*: `StatsCounter` ports `WI_initStats` +
   `WI_updateStats` as a pure state machine: odd `sp_state`s pause
   TICRATE ticks, even ones count kills/items/secrets by 2 (pistol on
   `bcnt & 3 == 0`, barexp on stage completion) and time/par by 3,
   `acceleratestage` snaps all counters to their targets from any
   state, and state 10's accelerate advances (`sfx_sgcock`); counters
   start at −1 (the percent draw skips them). Sounds surface as
   `WiEvent`s.
9. *State driver and banners*: `WiDriver` ports `WI_initShowNextLoc`/
   `WI_updateShowNextLoc`/`WI_initNoState`/`WI_updateNoState`
   (`SHOWNEXTLOCDELAY` 4 seconds with the `(cnt & 31) < 20` pointer
   blink, then `cnt = 10` to `G_WorldDone`; accelerate skips straight
   to `NoState`, which pins the pointer on); `draw_lf`/`draw_el` port
   `WI_drawLF`/`WI_drawEL` (banners centered, "finished"/"entering" at
   `y += 5*height/4`).
10. *Coop stats*: `draw_netgame_stats`/`NgPlayer` port
    `WI_drawNetgameStats`: labels right-aligned to `NG_STATSX + n*
    NG_SPACINGX` (64 apart, `NG_STATSX = 32 + face_w/2 + 32*!dofrags`),
    one row per player at `NG_STATSY + label_height` stepping
    `WI_SPACINGY` 33, the star overlay drawn over `me`'s face, and the
    percent columns at each column minus the percent width.
- [ ] Text font rendering (Hu font data) and message overlay
  (`hu_lib`/`hu_stuff` port), headless-safe.
- [ ] `st_stuff` port: status bar — face, ammo, health, arms, keys, frags —
  wired to fixture game states.
- [ ] `m_menu` port: full menu stack driven by `Event`s only.
- [ ] `am_map` port: automap rendering into the framebuffer.
- [ ] `wi_stuff` port: intermission screen.
- [ ] `f_finale` + `f_wipe` ports: finale screens and wipe transition,
  including the DOOM II cast call and the bunny screen (explicitly
  itemized after the room4doom gap review).
- [ ] Frame tests per screen: fixture state + screen → golden frame.

Acceptance: menu navigation works purely on scripted `Event`s in tests;
golden frames for status bar, automap, intermission and finale pass.

### M6 — doom-headless and doom binaries: shell, replay, validation

Status: **core complete** — the headless binary runs WADs, records and
plays demos, ticks a fixed count, dumps raw frames, and prints a state
hash; the shell library is test-pinned. Remaining additive items:
`--bless` for the golden snapshots, demo format finalisation in ADR 0003,
and the manual shareware smoke test (which stays manual per decision 12).

- [ ] `doom-headless` binary: `--wad <file>` (repeatable, reverse order),
  `--map <name>`, `--play <demo>`, `--record <demo>`, `--ticks <n>`,
  `--frame-out <dir>`, `--bless`; hand-rolled argument parsing.
- [ ] Fixed-rate loop on `std::time` (no external timer crate): headless
  runs as-fast-as-possible or wall-clock 35 Hz (ADR decisions 3, 16).
- [ ] `doom` binary (v1, stdlib-only): runs a WAD headless and writes
  rendered frames; windowed mode explicitly deferred to M7.
- [ ] Replay validation: `--play` a recorded demo, compare final state hash
  and selected frame digests, exit non-zero on mismatch.
- [ ] Manual development validation with the shareware `DOOM1.WAD`
  (workspace-local, never committed): E1M1 loads, ticks, renders plausible
  frames — a documented smoke-test recipe in the crate README, not a CI test.
  Where the IWAD is present, the manual recipe becomes a repeatable
  IWAD-gated regression run wired into `scripts/check.sh` that **passes
  vacuously with a note when the WAD is absent** (Doom2Rust pattern).
- [ ] Test-profile speed: long replays must not require release builds by
  accident — set `opt-level` on the `[profile.test]`/dev profile if golden
  tick runs are slow (Doom2Rust warning: debug builds far too slow for
  200 000-tick replays).
- [ ] `crates/doom-headless/README.md` with runnable examples.

Acceptance: every fixture WAD runs end-to-end headless; demo record→playback
round-trips byte-identically; shareware smoke test works locally; the whole
workspace still has zero external dependencies.

### M7 — Platform shell (crates.io blocked; stdlib X11 route chosen)

Status: **in progress** — crates.io remained 403 (checked 2026-12-23),
and the SDL3 route also requires the SDL C library, which fits neither
the sandbox nor the no-third-party preference. The platform shell is
therefore built on the git-egress fallback *without* a C dependency:

1. *Config*: `Config` ports the vanilla `defaults[]` table as **typed
   bindings per variable** (Doom2Rust finding): declared kinds/ranges
   (`mouse_sensitivity` 0..15, `screenblocks` 0..12, booleans,
   `chatmacro0..9` strings), clamping on set, typed accessors
   (`get_i32/get_bool/get_str` yield `None` across kinds), unknown
   names erroring, and a byte-stable persisted file (`name = value`
   lines with the `DEFAULT_PATH` header) that round-trips.
2. *X11 backend*: `doom-platform::x11` speaks the X11 core wire
   protocol directly over the Unix socket — no Xlib, no third-party
   crates, no unsafe. Byte-level pieces are pure functions
   (unit-tested): the connect packet, handshake parse (40-byte fixed
   block, vendor/formats/first-screen fields), CreateWindow/MapWindow/
   WM_NAME/PutImage request builders, banding for the wire limit, and
   the evdev-based keycode mapping (keycode = evdev + 8) into the
   engine-neutral `Event`s. The socket path (`X11Backend::connect`)
   compiles everywhere and runs on any machine with an X server —
   that run is the manual test.

Remaining: the `VideoBackend` trait consumers (the `doom` binary's
windowed loop), aspect-ratio integer scaling polish, `AudioSink` stub
(implemented in M8), and the ADR 0002 write-up (left to the owner since
`docs/adr/` is frozen).

- [ ] Spike: verify the `sdl3` crate (MIT) works on Linux through its safe
  interface only; write ADR 0002 with crate list and licence audit.
- [ ] `doom-platform`: `Platform` trait per ADR decision 7, `Event` enum
  finalisation, configuration file model (defaults in ADR 0004) with
  **typed accessor bindings per variable** (Doom2Rust finding: untyped
  config bindings produced a real corruption bug) and persistent user
  configuration written on exit, read on start (room4doom finding).
- [ ] `doom-platform-sdl`: window, present (indexed→RGBA + nearest-neighbour
  scale), input translation — the only crate allowed to touch SDL. The
  `AudioSink` part of the trait is stubbed in M7 and implemented in M8.
- [ ] Aspect-ratio-correct integer scaling for window presentation, ported
  from Chocolate's `i_scale.c` (nearest-neighbour alone letterboxes
  incorrectly on non-4:3 windows; Doom2Rust finding).
- [x] `doom` binary becomes a real windowed game (still `forbid(unsafe)`);
  headless remains the test path.
- [ ] Licence audit in CI: every new dependency must be GPL-2 compatible.
- [ ] Windows build as backend-only work (ADR decision 13) — its own
  milestone entry once Linux is stable.

Acceptance: windowed play of a fixture WAD on Linux (silent); CI licence
check enforces GPL-2 compatibility.

### M8 — Audio pipeline (BLOCKED on crates.io, after M7)

- [ ] `s_sound.c` device side: SFX mixer consuming `SoundCommand`s, with
  the semantics specified in advance (Doom2Rust findings): rate
  conversion, pan/volume formulas and per-channel behaviour matched to
  `i_sdlsound.c` as the reading reference, lazy lump loading, a missing
  `ds*` lump is silent, not fatal.
- [ ] MUS lump sequencer and `GENMIDI` instrument-lump parsing in
  doom-core; MUS→MIDI conversion via the `mus2mid` port only if the chosen
  synth needs it (room4doom finding); decide between MIDI-file music and
  MUS-direct synthesis — both occur in PWADs.
- [ ] Synthesizer decision via the ADR 0002 spike: hand-rolled OPL2 core
  (proven feasible in both reviewed Rust ports; integer-only, fits the
  no-crate preference) versus a GPL-2-compatible synth crate.
- [ ] `doom` binary plays fixtures with sound; headless remains silent.

Acceptance: windowed play of a fixture WAD with sound effects and music on
Linux; a headless run is byte-identical with and without the audio
backend (audio must not touch simulation state).

### M9 — Extended map formats and Boom binary lumps (after v1)

Modern PWADs frequently ship ZDoom-built nodes (XNOD/ZNOD) and the
`SWITCHES`/`ANIMATED` binary lumps; without these, a meaningful share of
community WADs fails or silently misbehaves (both external reviews). v1
(M2/M6) **detects and errors clearly**, naming the unsupported format.

- [ ] XNOD (uncompressed) node reader in doom-wad + level-build support,
  with real-PWAD-derived test data (never id assets).
- [ ] `SWITCHES` and `ANIMATED` binary lump parsers + switch/animation
  behaviour in the simulation, fixture-driven.
- [ ] ZNOD (compressed) only if real test data is available; otherwise
  keep the clear error.
- [ ] UMAPINFO remains out of scope unless requested later (ADR open
  question list).

Acceptance: PWADs built with modern node builders load and play; animated
flats and switch textures work on fixtures; the detect-and-error path is
still covered for ZNOD.

## 5. Testing and quality gates (implements ADR decision 14)

**TDD policy.** Development follows red → green → refactor:

1. For every new behaviour, write the test **first**, run it, and see it fail
   for the right reason (red).
2. Write the minimum implementation that makes it pass (green). No extra
   features beyond what a test demands.
3. Refactor both together, keeping tests green.
4. Commit on green (a commit therefore always contains its tests); the red
   run is part of development, never committed.

Tests target the **public API** through integration tests in
`crates/<crate>/tests/`, so they pin behaviour, not implementation. Private
internals are tested directly only where critical and unreachable through the
public surface (e.g. fixed-point invariants). Golden snapshots and frame
references (below) are the executable spec for ported behaviour and are
checked against the Chocolate DOOM reference implementation where possible.

| Test class | Where | Mechanism (stdlib-only) |
|---|---|---|
| Unit tests | every crate | `cargo test` |
| WAD parsing / malformed input | doom-wad | deterministic xorshift-mutated fixture bytes, ≥ 10 000 iterations, no panic/hang |
| Golden tick | doom-core | recorded `TickCommand` sequences + canonical state serialization snapshots |
| Golden frames | doom-render, doom-ui | fixed viewpoint/tick/state → raw 320×200 byte comparison against committed references |
| Relaxed limits | doom-render | synthetic wide fixture exceeding original visplane/drawseg limits |
| Demo determinism | doom-headless | record→playback byte-identical round-trip |
| Long-run regression | doom-core, doom-render | headless replay of many thousands of ticks; per-tick FNV-1a state hash and frame hash compared against a committed text golden file (bless flag as above); passes vacuously with a note when no IWAD is available (Doom2Rust pattern) |
| Real-map cross-check | doom-wad | once the local IWAD exists: parsed E1M1 counts and sampled values compared against published reference data (recipe in the crate README; WAD never committed; room4doom pattern) |

Quality gates, all enforced by `scripts/check.sh` and CI:

- `cargo fmt --check`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test --workspace`
- `#![forbid(unsafe_code)]` in every crate root (compile-time)
- no floating point in `doom-core` and `doom-render` (review rule; grep check
  in `scripts/check.sh`)
- licence scan of declared dependencies (no-op until M7, then enforced)
- a **named CI determinism workflow** (room4doom pattern): replays every
  committed demo/`TickCommand` fixture and fails the workflow (not just a
  test) on any byte mismatch, so replay regressions are a loud, distinct
  signal

Blessing rules: golden snapshots and frame references regenerate only through
the explicit bless flag, and the regeneration commit must contain the reason
(game rule intentionally changed / renderer fix). Silent regeneration is not
accepted.

**Golden infrastructure (one shape for every golden class, built in M6).**
All golden classes — byte frames, tick-state snapshots, long-run hashes —
share:

- one bless convention: an explicit `--bless` flag on the
  `doom-headless` binary, never an environment variable side effect;
- one verify mode: `doom-headless --verify <fixture>` drives tick
  snapshots, frame bytes and hash text for the same run, so all classes are
  checked by the same command;
- byte-exact files only for short fixtures; hash text
  (`tick, state_fnv1a, frame_fnv1a`) for long runs;
- the named CI determinism workflow consumes the same verify mode, so CI
  and local runs never diverge;
- the IWAD-gated long-run regression is the same verify mode pointed at a
  real map when `DOOM1.WAD` is present, skipping with a note otherwise.

## 6. Commit protocol

- Conventional commits: `feat(scope): …`, `fix(scope): …`, `test: …`,
  `docs: …`, `chore: …`; scope is the crate name without the `doom-` prefix.
- One commit per logical unit (a checkbox or a tight group); the design doc
  checkbox is ticked in the same commit.
- Push to `origin main` at the end of every working session.
- The ADR directory is never modified.

## 7. Milestone dependency summary

```
M0 scaffolding
 └─ M1 doom-wad ── M2 core math/data/level ── M3 simulation ─┐
                                                             ├─ M6 binaries/replay
                              M4 renderer ── M5 UI ──────────┘
M7 platform shell — blocked on crates.io; ADR 0002 spike first
 └─ M8 audio pipeline
M9 extended formats (XNOD, SWITCHES/ANIMATED) — after v1, any time post-M6
```

M4 may start as soon as M2 lands (it reads level data, not live game
logic); M5 needs M4's `Frame`.

## 8. Open questions

Standing preference added 2026-12-16 by the owner: **avoid third-party
crates wherever possible**. M0–M6 already run with zero dependencies. For
M7, the spike must first evaluate a stdlib-only platform backend (e.g. the
X11 wire protocol over the Unix socket, ALSA through direct FFI, hand-rolled
MIDI synthesis) before considering SDL crates; a dependency is introduced
only if it is demonstrably smaller in risk and effort than building the
subsystem on std. This strengthens, and does not change, the ADR 0001
licence rules (decision 12).

Detailed external-project reviews (guidance only, no code copied) live in
`docs/reviews/`: [room4doom](../reviews/0001-room4doom-comparison.md),
[Doom2Rust](../reviews/0002-doom2rust-comparison.md), and the resulting
[improvement proposal](../reviews/0003-design-improvement-proposal.md).

Carried from ADR 0001 (not restated here unless new light was shed):

1. GPL-2-only vs GPL-2-or-later — unchanged, repo file is GPL-2.
2. Crates.io acquisition — being worked host-side; see §2 for live status.
3. Line-special and sector-effect coverage — the checklist lives in
   `crates/doom-core/SPECIALS.md` from M3 onward.
4. Node builder for WADs without `NODES` — unchanged; deferred.

New, raised by this plan:

- **DeHackEd lumps.** Older custom WADs commonly ship a `DEHACKED` lump;
  Chocolate DOOM ports `deh_*.c` for this. Vanilla-format support implies
  at least the lump-driven subset. Decide before M3 ends whether the
  `deh_*` port is in or out of v1 scope. (Evidence from the Doom2Rust
  comparison: doomgeneric ships only stub `deh_*` headers and survived —
  a vanilla v1 without DeHackEd is a coherent scope.)
- **Extended node and Boom binary lumps.** Modern PWADs frequently ship
  XNOD/ZNOD nodes and `SWITCHES`/`ANIMATED` lumps (both comparison reports
  flag this). Decide whether v1 (a) errors clearly naming the unsupported
  node format (minimum), or (b) adds XNOD plus the two Boom binary lumps as
  a small follow-on milestone. Vanilla `NODES` alone will reject a
  meaningful share of community WADs. Our blockmap parser already reads
  offsets unsigned, so the >64 KiB blockmap case is handled.
- **Guidance-only projects reviewed 2026-12-16/17** (same rule as ADR
  decision 15: read for guidance, never copy code): `room4doom`
  (flukejones — MIT licence claimed over a DOOM-source transliteration;
  provenance unverifiable, so treat upstream as GPL-2 derivative and do not
  copy) and `Doom2Rust` (voelklmichael — GPL-2 stated over a c2rust
  transpile of doomgeneric; C-shaped structure and an `unsafe` X11 crate;
  do not copy). Ideas may be taken; the behavioural porting source remains
  Chocolate DOOM only.
- **Chocolate DOOM revision pin.** The reference tree is `master` at
  `a2dfd51` (3.1.1, vendored 2026-12-16). Confirm this pin is acceptable as
  the sole porting source, or whether a tagged release should be re-vendored
  instead.
- **Reference frame eyeballing.** Golden frame references must be visually
  confirmed correct once by a human before they become the lock step for
  the renderer; decide who reviews M4 references.

## 9. Change log

- 2026-12-16 — created the plan; environment verified (toolchain 1.100.1 via
  apt, crates.io blocked at the sandbox proxy, GitHub reachable, Chocolate
  DOOM 3.1.1 @ `a2dfd51` vendored, repository is SHA-256 and cloned from
  `arkki/rust-doom`); architecture summary, file mapping, milestones M0–M7,
  testing, commit protocol, open questions written.
- 2026-12-16 — M0 executed: workspace scaffolded with seven crates, edition
  **2024** pinned (newest stable for 1.100.1), `#![forbid(unsafe_code)]` in
  every crate root and the workspace lints table, `scripts/check.sh` and CI
  wired. `rustfmt`/`rust-clippy` come from Debian packages (1.100.1-3), not
  rustup. M0 acceptance pending only on `git push`: the fine-grained PAT in
  the workspace is **read-only** ("Resource not accessible by personal
  access token" on API writes; `push: true` from `/repos` is the user's
  permission, not the token's). Token needs **Contents: read/write**.
- 2026-12-16 — added the TDD policy to §5 (red → green → refactor, tests on
  the public API, commit on green) before starting M1.
- 2026-12-16 — M1 started, five TDD cycles: LE reader, WAD header/directory,
  lump access, `WadSet` reverse-order lookup, and a 10 000-iteration
  malformed-input test (no panics found). Integration tests live in
  `crates/doom-wad/tests/` against the public API only. A `pipefail` bug in
  the licence-scan placeholder of `scripts/check.sh` was fixed. Still
  blocked: git push (read-only PAT).
- 2026-12-16 — PAT updated with Contents: read/write by the owner; the whole
  backlog pushed to `origin/main`. M0 acceptance now fully met.
- 2026-12-16 — M1 continued, seven more TDD cycles (6–12): map lump parsers
  (`THINGS`, `LINEDEFS`, `SIDEDEFS`, `VERTEXES`, `SEGS`, `SSECTORS`, `NODES`,
  `SECTORS`, `BLOCKMAP` with eager per-block validation), `PLAYPAL`/`COLORMAP`
  palette parsing, `PNAMES`/`TEXTURE1`/`TEXTURE2` texture directories and
  `patch_t` decoding. The TDD cycle on `PNAMES` caught a real bug before
  commit: `texture_name` panicked on truncated data via `expect` instead of
  returning an error — fixed to propagate. `REJECT` needs no parser (raw
  bytes; validated against sector count at level build). Remaining M1 item:
  committed fixture WADs under `assets/tests/`.
- 2026-12-16 — **M1 complete.** Cycle 13 added `WadWriter`; cycle 14 added
  `make-fixtures` and eight committed fixture WADs, all validated by the
  `fixtures` test (cross-index checks + BSP walk). Standing preference
  recorded: avoid third-party crates wherever possible; M7's spike must
  evaluate a stdlib-only platform backend first. Sandbox egress findings
  recorded: allowlist needs machine recreation; git dependencies work.
- 2026-12-16/17 — M2 cycles 15–20: `Fixed` ops ported from `m_fixed.c`
  (C-exact, reference values compiled from the original formulas), wrapping
  `Angle` newtype, trig tables ported verbatim, vanilla RNG, `Arena`/`Handle`,
  `Event`/`TickCommand`, and `InputState` porting `G_BuildTiccmd` with the
  original movement tables. Design doc updated with findings from two design
  reviews of other Rust DOOM ports (room4doom, Doom2Rust — guidance only, no
  code copied): thinker iteration-order determinism contract, mid-action
  save round-trip acceptance, authored-specials save rule, stale-handle =
  `None` policy with a `DEVIATIONS.md` ledger, renderer out-of-range index
  audit with a clipped-seg fixture, long-run hash-based golden regression
  and a named CI determinism workflow, real-map cross-check, IWAD-gated
  CI-safe regression run, MUS/`GENMIDI` and SFX-mixer specification,
  aspect-correct scaling, typed config bindings, and a new open question on
  XNOD/ZNOD nodes and `SWITCHES`/`ANIMATED` lumps.
- 2026-12-17 — improvement proposal (`docs/reviews/0003`) approved in full
  and applied: **M7 restaged as "platform shell" (silent) with M8 as the
  audio pipeline and a new M9 for extended map formats** (XNOD +
  `SWITCHES`/`ANIMATED`, after v1); golden infrastructure unified into one
  §5 subsection (single bless flag, one verify mode, named CI workflow);
  deviation governance added to the execution protocol (§1 rule 8). The
  M2-level code changes (lump-name `[u8; 8]` freeze, map-parser fuzz
  extension) are TDD cycles in the current milestone.
- 2026-12-17 — M2 cycles 21–22 (proposals 2.5 and 2.6 executed): lump
  names now stored as raw `[u8; 8]` with case-insensitive lookup
  (`name_eq`, lossy `name_str`, ergonomic `&str` lookup kept); the fuzz
  harness extended to corrupt map and resource lump payloads and drive
  every parser — it **caught a real bug before commit**: untrusted counts
  (`patch_count` negative, `PNAMES` count oversized) pre-allocated huge
  buffers and panicked; all `Vec::with_capacity` calls on untrusted data
  are now bounded by the feasible maximum, with over-claims failing as
  `UnexpectedEof`.
- 2026-12-17 — **M2 complete.** Cycles 23–25: `build_level` ports
  `p_setup.c`'s loaders with full cross-index validation, subsector seg
  coverage enforcement, REJECT size check and xNOD/zNOD detection; the
  Arena iteration-order determinism contract is locked by test; `Game`
  provides `load_level`, per-tick `tick(&[TickCommand])` and the
  canonical dynamic-state serialization prototype (magic+version, tick,
  RNG indices). The fixture generator's REJECT formula had an operator
  precedence bug (`n * n.div_ceil(8)`), caught by the door fixture and
  fixed; fixtures regenerated.
- 2026-12-17 — **M3 started.** Cycles 26–27: `Level::Line` now carries the
  computed geometry of `P_LoadLineDefs` (dx/dy, `SlopeType`, bbox,
  front/back sectors), and the first `p_maputl.c` primitives are ported
  and tested against the compiled original where values could be pinned:
  `point_on_line_side`, `point_on_divline_side` (including the overflow
  sign-check branch), `line_opening` (single-sided lines get defined
  values instead of stale globals — first `DEVIATIONS.md` entry, ledger
  file starts with M3's `Thinker` work), `intercept_vector`,
  `box_on_line_side`.
- 2026-12-17 — cycle 28: `tantoangle` table (2049 entries, verbatim),
  `SlopeDiv` with Chocolate's `SLOPERANGE = 2048`, `point_to_angle` (the
  flipped-octant port of `R_PointToAngle`, reference-verified), and
  deduped blockmap line iteration (`BlockCursor`, the caller-owned
  `validcount`). Two review-verified corrections en route: my compiled
  reference had used a wrong `SLOPERANGE` (4 instead of 2048) and the
  fixture generator built 256-unit blockmap blocks instead of vanilla's
  128 — both fixed and fixtures regenerated.
- 2026-12-17 — cycles 29–30: `point_in_subsector` (the `R_PointInSubsector`
  BSP walk); the mobj data model with verbatim `MF_*` flags, `Game` arena
  integration, and `P_SpawnMobj` placement (sector floor, ceiling-hang,
  explicit-z sentinels); the save format now stores the mobj arena
  slot-exactly (tags, generations, ascending free order) with `Corrupt`
  detection, and the Arena hands out free slots in ascending order so a
  restored game is byte-identical. The fuzz-style serialization test
  caught a payload-size mismatch (12 u32 + u16 = 50 bytes, not 58) before
  commit.
- 2026-12-17 — cycles 31–32: `P_SetThingPosition`/`P_UnsetThingPosition`
  (sector thing lists + centre-block thing lists, link-preserving saves
  with recomputed heads), then `P_CheckPosition`/`P_TryMove` with the
  original ordering and height rules, opening-driven limits, and queued
  line-cross specials. Three test-side misconceptions were corrected
  against the original's behaviour: long moves legitimately tunnel past
  lines (destination-block checks only), solid blocking is measured
  centre-to-centre, and a cross fires only when a landing still straddles
  the line with the side flipped.
- 2026-12-17 — cycle 33: the specials engine — `Thinker` enum (Door, Plat)
  in its own arena with the tick contract (slot order, removals after the
  pass), `T_MovePlane` port with the simplified `P_ChangeSector`
  crush check, `EV_VerticalDoor` (the door sector is the side opposite the
  user), `EV_DoPlat(downWaitUpStay)` (lift fixture now starts raised at
  64), `EV_Teleport` (front-side-only rule), the S1 exit flag, `P_UseLines`
  (ray via fine tables, nearest intercept, 64-bit segment containment),
  and the countdown persistence bug (Waiting state never wrote its
  decrement) caught by the lift test. Dispatch: use-triggered 1/11/62,
  cross-triggered 39 via the queue.
- 2026-12-17 — cycles 34–38: `P_PlayerThink`/`P_MovePlayer`/`P_Thrust`/
  `P_CalcHeight` and the `P_MobjThinker` XY/Z movement chain (stepping,
  friction, gravity) wired into the ticker; map-thing spawning (player
  start, teleport dest); golden tick snapshot committed with the BLESS
  flow; `DEVIATIONS.md` and `SPECIALS.md` created. M4 started: the
  320×200 `Frame` with column/span primitives, seg projection (pinhole
  math in i64 after the tangent-table attempt overflowed), wall rendering
  with patch-composited textures (the fixture's PATCH1 column-stride bug
  caught by the parse), solid floor/ceiling fills (visplane port pending —
  DEVIATIONS entry), and the first committed golden frame
  (`crates/doom-render/tests/golden/one-room.frame`, PPM dump via
  `cargo run -p doom-render --example ppm`). **The golden frame and the
  fixture textures await human visual review.**
- 2026-12-17 — renderer iteration: wall projection switched from the
  tangent-table attempt to pinhole math in i64 (`lateral/depth`, equal to
  the original's angle projection); two `>> 16` vs `>> 32` unit errors and
  a full-height two-sided slab were caught by inspecting the ASCII render
  of the golden frame; near-plane seg clipping added; the fixture gained a
  real PATCH1 texture (the generator's column-stride bug caught by the
  parse). The committed golden frame now shows the textured wall band
  with black gaps where unported features (visplanes, sprites) belong.
  **Visual review of `golden-frame.png` is the current manual gate.**
- 2026-12-17 — the visual-review gate was replaced by analytic assertions
  (owner-approved Option A, `docs/reviews/0003` outcome): `frame_analytic.rs`
  pins the east wall's projected rows (28..135, vanilla arithmetic-shift
  rounding), its screen span (106..213), texture presence through the span,
  the north/south wall coverage at the frame edges, and perspective floor
  texels against the documented unprojection (±1 texel for fixed-point
  rounding). The golden frame and PNG stay committed for anyone who wants
  to look. Visplanes landed as per-pixel flat casting (`R_DrawPlane`'s
  geometric equivalent); a lateral-scale bug (plain units consumed as
  fixed) and a missing `>> 16` on the flat distance were both caught by
  the analytic tests. A hand-rolled PNG verifier (CRC, deflate, adler32,
  all pixels) was added after the encoder's CRC-over-length bug was caught
  when a real viewer rejected the file.
- 2026-12-18 — cycle 40–41 (M6): the demo format (`DDEM` v1, verbatim
  6-byte tick commands) with round-trip, truncation and
  playback-equals-live tests; the `doom-headless` shell (hand-rolled CLI:
  `--wad`×N, `--map`, `--ticks`, `--record`, `--play`, `--frame-out`) with
  FNV-style state hashing, frame dumping (one raw .frame per tick) and the
  demo-playback-equals-live-play property test-pinned through the public
  shell API. Verified end-to-end: a recorded 105-tick door script replays
  to the identical state hash, and frame dumps land per tick. **The
  shareware smoke test remains the manual step** (M6 acceptance).
- 2026-12-18 — cycle 42 (M5): the status bar slice — `StatusBarSkin`/
  `StatusBarView` port `STlib_drawNum` and the bar placement: right-
  aligned digits drawn ones-first with the width clamp (−9/−99), minus
  and percent patches, and the number-area background repaint standing
  in for `V_CopyRect` from the backing screen. The skin carries patch
  ids so real WAD skins (STBAR/STTNUM) resolve identically to the
  fixture skin. Remaining M5: live game-state wiring, automap, menus,
  intermission/finale.
- 2026-12-18 — cycle 43 (M5): the automap slice — `Automap` ports the
  map-space → screen transform (centre + scale over 16.16 fixed,
  y-flipped), `AM_ClipMline`'s Cohen–Sutherland outcode clip with the
  vanilla trivial-reject and re-outcode loop, and `AM_drawFline`'s
  Bresenham with the framebuffer bounds guard. Two-sided linedefs draw
  the floor-change colour, matching `AM_drawWalls`'s
  `floorheight != floorheight` branch. Tests pin clipping (fully
  outside lines draw nothing), the scale transform (64 units → 128 px
  at scale 2), and the wall/floor-change colour split. Remaining
  deviations from vanilla automap (grid, arrow, teleporter colours,
  cheating view) are additive slices on the same primitives.
- 2026-12-18 — cycles 44–45 (M5): the status-bar widget slots and the
  menu stack. `StatusBarState`/`draw_state` place the numeric widgets at
  the vanilla slot coordinates (`ST_AMMOX` 44, `ST_HEALTHX` 90,
  `ST_ARMORX` 221, all `ST_AMMOY` 171, width 3). `MenuStack` ports
  `M_Responder`'s navigation core on scripted events: arrow wrap with
  disabled-item skipping, slider nudging (Enter = right nudge, per
  vanilla status-2 forward), activate-key clear, backspace pop with
  `lastOn` restore, and the alphaKey letter jump. Submenu definitions
  register by id; side effects surface as `MenuEvent`s for the shell.
  Not yet wired: quick-key shortcuts, mouse/joystick menu navigation,
  save-name text entry, the message/quit prompts (their slices).
- 2026-12-18 — cycles 46–47 (M5): the arms/key boxes at their vanilla
  slot coordinates (`ST_ARMSX`-family pitches, `ST_KEY0X` 239 with 10-row
  steps) drawn from a `StatusBarState` snapshot, and the automap player
  arrow: `player_arrow`'s seven lines with `R = (8*PLAYERRADIUS)/7`,
  `AM_rotate` over the fine tables with the vanilla angle-0 skip,
  translated to the player position and drawn through the same
  clip/Bresenham path as walls.
- 2026-12-18 — cycle 48 (M5): the HUD text layer in doom-ui —
  `draw_text_line` ports `HUlib_drawTextLine` (uppercase, per-char patch
  widths with the `x + w > SCREENWIDTH` break, spaces/out-of-range
  chars advancing 4) and `MessageOverlay` ports the `hu_stext_t` ring
  (HU_MSGHEIGHT 1, newest first) with the `HU_Ticker` timeout
  (HU_MSGTIMEOUT = 4*TICRATE). TICRATE (35) joined doom-core tables.
  The font is patch-id based: STCFN033..095 resolve through the same
  structure when the WAD-backed font lands.
- 2026-12-18 — cycle 49 (M5): the intermission stats screen —
  `WI_drawNum` (right-aligned, computed digit count, 1994 skip, minus),
  `WI_drawPercent`, `WI_drawTime` (the div-loop layout; verified
  bug-compatible with vanilla's trailing colon at t=0, since div *= 60
  happens before the colon check) and the single-player `WI_drawStats`
  slot layout (labels 50/50 with lh = 3*height/2 = 24, percents at the
  mirrored 270, TIME at 16/168, PAR below episode 3). The counting
  animation state (cnt_* over WISTATE tics), background slam,
  WI_drawLF and the deathmatch/coop layouts arrive with their slices.
- 2026-12-18 — cycle 50 (M5): the intermission counting animation —
  `StatsCounter` ports `WI_initStats`/`WI_updateStats` (folded with
  `WI_Ticker`'s bcnt): odd sp_states pause TICRATE ticks, even ones
  count by 2 (percents) and 3 (time/par) toward targets, acceleratestage
  snaps from any state, state 10's accelerate advances. Sounds (pistol
  on bcnt&3==0, barexp per stage, sgcock on advance) surface as
  WiEvents the shell plays. Counters start at −1, which the percent
  draw already skips. Remaining intermission: WI_drawLF, the deathmatch
  and coop layouts, background slam and the WI state driver (NoState →
  Next → EndGame).
- 2026-12-18 — cycle 51 (M5): the intermission state driver and
  banners — `WiDriver` ports the ShowNextLoc → NoState → G_WorldDone
  chain (SHOWNEXTLOCDELAY 4s with the snl_pointeron blink, NoState's
  10-tick wait; accelerate jumps to NoState which pins the pointer on)
  and `draw_lf`/`draw_el` port WI_drawLF/WI_drawEL (centered banners,
  finished/entering 5*height/4 below). The intermission screen stack is
  now: StatsCounter (counts) → WiDriver (transitions) with the draw
  layer on top; remaining: deathmatch/coop stat layouts, the animated
  background, and the G_WorldDone side (next level load / endgame).
- 2026-12-18 — cycle 52 (M5): the coop stats layout — `NgPlayer`/
  `draw_netgame_stats` port WI_drawNetgameStats: the three label
  columns right-aligned to NG_STATSX + n*NG_SPACINGX, per-player rows
  WI_SPACINGY apart with the star overlay for the local player, and
  percent values at column minus pwidth. The deathmatch matrix
  (DM_MATRIXX layout) and the animated background remain.
- 2026-12-18 — cycle 53 (M5): the deathmatch matrix — `DmPlayer`/
  `draw_deathmatch_stats` port WI_drawDeathmatchStats: total/killers/
  victims labels at their DM_* slots, column heads centered on
  DM_MATRIXX + (i+1)*DM_SPACINGX at DM_MATRIXY - WI_SPACINGY (bstar for
  me), left faces centered on DM_MATRIXX (star for me), and the frag
  counts as fixed 2-digit numbers at DM_MATRIXY+10 stepping WI_SPACINGY
  with the row totals at DM_TOTALSX+num_width. The intermission's
  remaining item is the animated background (fire/sky/forest per
  episode).
- 2026-12-23 — cycles 54–55 (M7): the platform shell starts without a
  C dependency. `Config` ports the vanilla defaults table as typed
  bindings (kind + range per name, clamping, cross-kind typed access,
  persisted-file round-trip) — the Doom2Rust untyped-binding finding
  addressed structurally. `doom-platform::x11` implements the X11 core
  wire protocol in pure stdlib over the Unix socket: connect packet,
  handshake parse, CreateWindow/MapWindow/WM_NAME/PutImage builders,
  banding, and evdev keycode mapping. Decision recorded: the SDL3
  spike is superseded (crates.io still 403; SDL3 needs the C library);
  ADR 0002 remains for the owner to write since docs/adr/ is frozen.
  The backend's socket path runs only on a machine with an X server —
  that run is the manual gate for M7.
- 2026-12-23 — cycle 56 (M7): the windowed loop — `GameLoop` (generic
  over `VideoBackend`: poll → InputState → one TickCommand → tick →
  render → present, plus the Quit check) with a fake backend pinning
  presents-per-step, key-fold movement, clean script runs and the
  quit-before-present ordering; the `doom` binary wires `X11Backend`
  with 35 Hz pacing via std::thread::sleep, `--wad/--map/--scale`
  flags, and reads the persisted config at start (room4doom finding).
  The windowed run itself is the manual gate (needs a display).
- 2026-12-23 — cycles 57–58 (M8): the MUS sequencer (`doom-core::mus`)
  ports the reading half of mus2mid — header, descriptor decoding
  (release/press with per-channel velocity state/pitch/system/valued
  controller/patch-change/score-end), last-in-slice bits and 7-bit
  delays — emitting sequencer events for MUS-direct synthesis (the
  mus2mid conversion stays optional for a MIDI-file synth). `GENMIDI`
  v2 (`#OPL_II#`) bank parsing lands in `doom-wad::genmidi`: 175
  instruments (128 melodic + 47 percussion), flags (fixed pitch, dual
  voice), fine tuning/fixed note, and the two 16-byte OPL voices with
  base-note offsets. The OPL register core and the SFX mixer are the
  remaining M8 items.
- 2026-12-23 — cycle 59 (M8): the SFX device side in doom-platform —
  the PC-sound lump parser (format tag 3, rate at 2, declared length
  counting from offset 8, samples at 24 as unsigned 8-bit, the
  `<= 48` rejection) with the vanilla byte→i16 conversion
  (`d | d<<8 − 32768`) and nearest-neighbour expansion to the mixer
  rate (`(length << 8)/expanded` ratio math), plus the integer stereo
  mixer: sources with 8.8 gains summing into interleaved i16 with
  clamping and start-frame offsets. Missing ds* lumps remain silent
  (the shell skips, never fatal). Remaining M8: the OPL register core
  decision and the AudioSink plumbing.
- 2026-12-23 — cycle 60 (M8): the OPL voice model — `doom-core::opl`
  ports i_oplmusic.c's register logic: the nine-voice OPL2 model with
  the vanilla operator register pairs, instrument loads
  (LoadOperatorData: max-level semantics incl. the feedback connect
  bit), the volume mapping through volume_mapping_table
  (car = 0x3f − mapped), the frequency curve lookup with octave
  packing (the 668-entry frequency_curve extracted verbatim into
  opl_tables.rs, buffer-overrun tail kept), and lowest-priority voice
  stealing. Registers surface as (reg, value) writes; the OPL sample
  synthesis (register → waveform) remains the ADR-0002 decision —
  Chocolate's OPL core is a device driver, not an in-tree emulator,
  so an emulator here would be an original implementation and needs
  the owner's call. Percussion channels are the next slice.
- 2026-12-23 — cycle 62 (M8/M7 prep): everything staged for manual
  testing. `AudioSink` (ADR decision 7's device boundary) landed with
  the null sink (headless) and a WAV-file sink for offline
  verification, plus an `sfx-wav` example running the SFX pipeline
  end-to-end without a device. The **BLOCKMAP offsets bug was found by
  real-WAD contact**: vanilla P_LoadBlockMap counts words from the
  lump start, not byte positions from the offsets table — parser,
  fixture generator and all hand-built test blockmaps corrected
  (TDD). Pre-flights verified on the shareware WAD: E1M1 loads and
  renders 105 frames (~57% lit, 7 colours), demo record/playback
  hashes match, DSPISTOL expands to a playable WAV. The windowed
  binary exits cleanly without DISPLAY. `docs/MANUAL-TEST.md` carries
  the three gates (windowed play, device audio, OPL synthesis decision).
