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
