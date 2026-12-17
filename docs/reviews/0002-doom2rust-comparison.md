# Review: Doom2Rust (voelklmichael) compared against this project

- **Date of review:** 2026-12-17
- **Reviewed repository:** https://github.com/voelklmichael/Doom2Rust
- **Relates to:** [Design doc 0001](../design/0001-implementation-plan.md),
  [ADR 0001](../adr/0001-cross-platform-doom-engine-in-rust.md),
  [room4doom review](0001-room4doom-comparison.md)
- **Rule applied (ADR decision 15, same for every external project):** read
  for guidance only; **no code is copied, ported or adapted**. The
  behavioural porting source for this project remains Chocolate DOOM alone.

## 1. What Doom2Rust is

Doom2Rust is a complete, playable Rust DOOM that targets three platforms:
Linux X11, the browser (WebAssembly), and an M5Stack CoreS3 Lite (ESP32-S3,
320×240 LCD). It is a port of **doomgeneric** (ozkl/doomgeneric) — itself a
stripped, platform-independent build of the **original DOOM source release**
(not Chocolate DOOM) — and it began as a **mechanical `c2rust` transpile**
that was then hand-refactored into safe, idiomatic Rust across documented
"tracks" (`docs/track16-gamestate-plan.md`,
`track17-arena-indices-idea.md`, `track18-c-char-elimination-plan.md`, plus
Python migration tools in `tools/`). Its own README says the code is
"no unsafe (`deny(unsafe_code)`)" and `#![no_std]` + `alloc` in the engine
crate — the `unsafe` lives only in the X11 front end (libc/Xlib FFI),
outside that policy. **Licence:** there is no top-level LICENSE file; the
README states "GNU General Public License v2, like the DOOM source it
derives from. See doomgeneric/LICENSE" — i.e. the GPL-2 text sits at
`doomgeneric/LICENSE`, covering the C reference tree, with the Rust code
stated as GPL v2. **Activity:** very active — 949 commits, most recent
2026-12-03 (a conference talk deck), PRs up to #571. **Completeness:**
essentially a finished DOOM: full IWAD gameplay (shareware tested,
commercial fits except on the 8 MB microcontroller partition), menus,
automap, status bar, intermission, finale, save/load in a
vanilla-`.dsg`-shaped format, vanilla demo playback, sound effects via a
hand-written mixer, and music via an emulated OPL2 driven from the
`GENMIDI` lump. Known gap: WASM mouse/touch input. The engine crate is
~100 modules / ~1.3 MB of Rust (`info.rs` and `tables.rs` alone are 145 KB
each); our workspace was ~2,800 lines at review time.

## 2. Architecture comparison

| Aspect | Doom2Rust | Our design (ADR 0001 + plan 0001) |
|---|---|---|
| **Origin** | c2rust transpile of doomgeneric → 18 hand-refactor tracks → idiomatic Rust | Port of Chocolate DOOM 3.1.1 behaviour, written fresh as idiomatic Rust (ADR decision 16); c2rust path explicitly rejected |
| **Crate/module layout** | One monolithic `engine` crate (~100 modules mirroring C files 1:1: `p_map.rs`, `r_bsp.rs`, …), plus `fs`, `cmdline`, `x11`, `wasm`, `core_s3*` front-end crates | Seven layered crates with one-way deps (`doom-wad` → `doom-core` → `doom-render`/`doom-ui` → `doom-platform` → backends) |
| **Sim/render separation** | Not a boundary: sim and renderer are modules of the same crate reading one shared `GameState`; separation exists only between `engine` and front ends | Hard crate boundary: `doom-core` depends only on `doom-wad`+std; `doom-render`/`doom-ui` read core state, never mutate |
| **Data model** | Started as raw `*mut` everywhere; converging to per-type arenas with generation-checked newtype ids (`MobjId`, `DoorId`, `CeilingId`, `PlatId`, …). Track 17 surveyed it; `p_tick.rs` now implements a thinker list of nodes whose payload is `ThinkerPayload` — an enum of per-kind typed ids. Residuals: `GameState` is leaked as a `&'static mut` global; `sector_t.specialdata` became `Option<SectorSpecial>` | `Handle<T>` (index+generation) + `Arena<T>` from day one (ADR decision 4); `Thinker` enum with owned state; no globals, `World` passed by `&mut` |
| **Math** | `Fixed(i32)` newtype with full operator impls; mul = i64 product shifted right (rounds toward −∞), div saturates like `FixedDiv`; plain `+`/`*` **not** wrapping — debug builds panic on the overflows real DOOM math produces, README demands `--release` | `Fixed(i32)` with explicit wrapping semantics everywhere (ADR decision 5); same 64-bit mul/div semantics, verified against C-compiled reference values; float banned in core+render by grep check |
| **Zone allocator** | Kept `z_zone.rs` API shape, gutted internals (`std::alloc` per allocation), then progressively deleted: lump cache → `Option<Box<[u8]>>`, texture composite → `Vec`, purge logic removed as inert | Never ported (ADR decision 4); bounded readers + ordinary ownership |
| **WAD loading** | `w_wad.rs` in engine, `mmap` fast path, `FixedCStr<8>` for 8-byte lump names (accepts arbitrary bytes, case-insensitive compare) | `doom-wad` crate, bounds-checked readers, `Result` per failure; names currently validated as ≤8 printable bytes and stored as `String` — may be stricter than the real WAD ecosystem (open decision) |
| **Renderer** | Vanilla software renderer, faithful; hit real UB in C reproduced as panics: `finetangent[4096]` OOB at clipped seg edges, now clamped like PrBoom | Same renderer approach, growable visplanes/drawsegs, golden frames per fixture; out-of-range index audit + clipped-seg fixture added to M4 after this review |
| **Game loop / ticks** | Chocolate-style `d_loop.rs` with `LoopInterface` callbacks preserved; `doomgeneric_tick` entry point; front ends call per frame | Own loop: platform decides tick due; `G_Ticker` consumes `TickCommand`s; headless as-fast-as-possible |
| **Thinker lifecycle** | Linked list of `ThinkerNode {prev, next: Option<ThinkerId>, payload, kind}`; kind recorded **explicitly at add time** after they crashed inferring it from a late-assigned/uninitialized `.function` (their comment documents the UB) | `Arena<Thinker>` enum dispatch; add/remove handled by arena; the enum makes wrong-type reads inexpressible |
| **Input** | Platform trait `DoomPlatform` (X11/WASM/serial-S3 front ends); events → `d_event` ring buffer → menus first | Same shape: `Event` queue drained per tick, menu first (ADR decision 8) |
| **Audio** | Own SFX mixer following `i_sdlsound.c` semantics (nearest-neighbour resample, `left = (254-sep)*vol/127`, saturating mix); lazy lump loading; missing `ds*` lump = silent, not fatal. Music: MUS played directly on emulated OPL2 from `GENMIDI` (integer-only, `no_std`, third-party `oplon` crate vendored) | `SoundCommand` emission in core, device side in M7 behind `AudioSink`; mixer semantics, MUS/`GENMIDI` handling and synth choice now specified in the design doc after this review |
| **unsafe** | Engine: none (`deny(unsafe_code)`), verified over time (sha1 replaced by `sha1_smol`, `mem_compat` deleted). X11 crate: libc/Xlib FFI, unsafe, excluded from the policy | `#![forbid(unsafe_code)]` in every crate root, compile-time + workspace lints |
| **Third-party deps** | `bitflags 2`, `sha1_smol`, `oplon` (vendored local copy), `wasm-bindgen` (wasm), `libc` (x11). X11 windowing hand-rolled over libc, sound via `aplay`/`paplay` pipes | Zero dependencies M0–M6 by standing preference; M7 spike must evaluate stdlib-only backend (X11 wire protocol, ALSA) before any crate |
| **Testing** | Golden regression tests running the **real engine** against `doom1.wad`: per-tick FNV-1a hashes of simulation state and rendered frames recorded in `golden/regression.txt` (42 KB), `UPDATE_GOLDEN=1` to bless, **pass vacuously** when no IWAD; a `NullPlatform` with a virtual clock (1 ms per query) makes runs deterministic; `cargo test --release` | Golden tick (canonical serialization snapshots) + golden frames (raw 320×200 byte files), bless flag with reviewed commits; fuzzed WAD inputs; hash-based long-run golden class + IWAD-gated CI-safe regression added after this review |
| **Save/demo** | Vanilla `.dsg` save compat maintained (pointer words → 0/1 presence flags to make saves reproducible); vanilla demos; 48 KB `p_saveg.rs` | Own formats (ADR 0003), explicitly no vanilla compat — avoids that complexity by decision |

## 3. Lessons for our M2–M4

**Validate our choices (with their scars as evidence):**

- Their Track 17 doc is essentially a plan for the data model we already
  decided (ADR decision 4) — and their migration cost (raw pointers in 273
  places for `mobj_t` alone, callback hubs locked to `*mut mobj_t`) is the
  price we avoid by starting with handles. Strong confirmation, not new
  work.
- Their `z_zone` history confirms the zone allocator is dead weight: purge
  logic was inert before deletion. Our "not ported" line needs no revision.
- Their fixed-point findings match our M2 spec: mul through 64-bit then
  shift, division saturating to `MAX`/`MIN` exactly like `FixedDiv`, `>>`
  flooring on negatives. One important divergence: they use non-wrapping
  ops and hit **real overflow panics in debug builds** — evidence that
  wrapping semantics must be explicit and consistently chosen (ours: always
  wrap), and that any signed-shift or saturating-div nuance must be locked
  down by unit tests (ours are, against C-compiled references).
- The `no_std`-friendly, integer-only OPL2 music synth and a hand-rolled
  X11/audio-pipe front end are existence proofs that our §8 preference
  (stdlib-only platform backend before considering SDL crates) is viable.

**Ideas to adopt (read, then write fresh):**

- An **intentional-deviations ledger** like their `docs/known-deviations.md`:
  every place our behaviour deliberately differs from Chocolate DOOM
  (stale-target reads, out-of-range index clamps, save-format choices) gets
  an entry stating what changed, why, what was given up. Adopted: M3 now
  mandates a crate-level `DEVIATIONS.md` next to `SPECIALS.md`.
- Their **golden-test mechanics**: state + frame **hashes** (FNV-1a) per
  tick in a committed text file is far cheaper to store/diff than raw frame
  dumps for long runs. Adopted: keep our byte-exact frame files for short
  fixtures and add the hash-based long-run regression class.
- Their **vacuous-pass pattern** (IWAD-gated tests skip when the IWAD is
  absent) lets real-game regressions run in CI whenever the environment has
  the WAD, instead of manual-only. Adopted into M6.
- **`FixedCStr<8>`-style raw-byte lump names** with case-insensitive
  8-byte comparison — see gap item below; our `String` + "printable bytes
  only" validation in `doom-wad/src/lib.rs` may be stricter than the real
  WAD ecosystem. Open decision recorded in the M2 level-build item.
- Their **`.idx()` trait** (integer→index conversion with a debug assert
  naming the value) is a small, useful idiom for our i32-coordinate,
  no-float code.
- Their **thinker-reaper pattern**: record the thinker kind explicitly at
  spawn time (we get this free from the enum), and centralize removal so
  each kind's payload is released from its owning arena — worth mirroring
  as a single `tick`/`reap` pass in `Arena<Thinker>`.
- **Read-validation policy for saves**: unknown enum values read as a
  defined "still/neutral" variant rather than garbage; size/limit checks
  performed **before** writing anything; serialize fully in memory, write
  once. Directly applicable to our own save format (ADR 0003).

**Licence verdict:**

- Doom2Rust's Rust code is GPL-2, the same licence family as our GPL-2-only
  project, so textual reuse would be legally permissible with attribution —
  but it should still be avoided in practice: (a) its code is a c2rust
  translation whose lineage is doomgeneric/original DOOM, while our
  behavioural reference is Chocolate DOOM — mixing upstreams would muddy
  our golden-test ground truth; (b) it carries C-shaped structure contrary
  to ADR decision 16; (c) its X11 crate contains `unsafe`, which our
  `forbid(unsafe_code)` cannot accept. Treat it exactly as ADR decision 15
  treats `cristicbz/rust-doom`: **guidance only, no code copied**. When
  ADR 0001 is next touched, add it to the guidance-only list.
- `doomgeneric/` inside their repo is the GPL-2 C source of a *different*
  upstream than our vendored Chocolate DOOM 3.1.1 — do not fold it into
  `reference/` as a second porting source without an explicit plan decision
  (§3.3 pins one reference).
- `third_party/oplon` is a vendored copy of a third-party crate with its
  own `LICENSE` (not verified in this review). Under our "avoid third-party
  crates wherever possible" standing preference, do **not** vendor it; if
  M7 ever needs an OPL2 core, audit its licence (GPL-2 compatibility + the
  no-crate preference) in the ADR 0002 spike rather than copying.

**What to avoid given our goals:** the transpile-then-refactor path itself
(18 tracks, ~950 commits to reach the design we start with); the leaked
`&'static mut GameState` global; preserving vanilla save/demo formats
(their `p_saveg.rs` is 48 KB precisely because of that — we opted out);
inferring thinker kinds from late-initialized data (their UB crash —
impossible with our enum, but the *lesson* generalizes: never read a field
before the variant that owns it is constructed); and their "release-only"
overflow stance, which conflicts with deterministic headless runs unless
wrapping is explicit as ours is.

## 4. Gap list and difficulty warnings

Subsystems Doom2Rust solves that our plan had not scheduled, plus
milestones where its experience warns of hidden difficulty:

- **Music pipeline (M7 gap, now scheduled):** `mus.rs` (MUS sequencer) and
  `GENMIDI`-driven synthesis were scheduled nowhere in our doc; our §3.3
  mapped only `s_sound.c` and M7 said "MIDI playback through a synthesizer"
  without scheduling MUS lump parsing or the OPL2-vs-MIDI decision. Note
  their finding: PWADs with **MIDI-format** music stay silent in their
  build — our design must decide the MIDI-file path too, not just MUS.
- **SFX mixer semantics (M7 gap, now scheduled):** resampling, pan/volume
  formulas, lazy lump loading, and missing-lump behaviour are now specified
  in M7 (matched to `i_sdlsound.c` as the reading reference).
- **Renderer edge case (M4, hidden difficulty they hit in normal play):**
  `R_RenderSegLoop`'s `finetangent` index can go out of range at clipped
  seg edges — vanilla reads out of bounds (undefined behaviour), their Rust
  panicked on `DOOM.WAD`, and the fix is to clamp like PrBoom. Our
  golden-frame plan would have hidden this on fixture maps; M4 now has an
  explicit out-of-range index audit, a clipped-seg fixture and a
  `DEVIATIONS.md` entry.
- **Null-sector sentinel (M2, map-format quirk):** vanilla handles
  sidedefs/segs referencing a missing sector via a `get_sector_at_null_address`
  sentinel sector built from saved memory values. Our level build now
  defines this as an error (`LevelBuildError`, fits our `Result` policy)
  rather than silently inventing a sector — a decided case, not an accident.
- **Stale-reference policy (M3):** their `P_DeathThink` crash on a removed
  attacker (`-timedemo demo3` died on `main`) is exactly the
  Handle-generation question. M3 now mandates an engine-wide rule — stale
  handle reads as `None`, everywhere (`target`, `tracer`, `soundtarget`,
  `attacker`) — recorded as a deviation from vanilla, since vanilla reads
  freed memory.
- **Door-retrigger semantics (M3):** `EV_VerticalDoor`'s C type-pun through
  `specialdata` when a *plat/ceiling/floor* mover is already running on the
  sector: vanilla's outcome depended on struct-layout coincidence, already
  broken by their id shrink. Our typed enum makes the wrong-type read
  inexpressible, but the *behaviour* we choose for "re-trigger while
  another mover runs" must be pinned in `SPECIALS.md` and covered by a
  fixture (added to M3).
- **Vanilla-limit relics beyond visplanes:** their intermission fix for map
  numbers beyond `NUMCMAPS` (vanilla drew an all-zero fake patch = UB) is
  another example that "relaxed limits" isn't only about array capacities;
  out-of-range *values* flow through formats too. Covered by the M4
  out-of-range-values policy.
- **Performance (M6 warning):** their debug builds are "far too slow" —
  golden tick tests replaying hundreds of thousands of ticks
  (`MAX_TICK_CALLS = 200_000` in their suite) need `opt-level` on the test
  profile or release-mode test runs. Added to M6.
- **Scaling (M7 minor gap):** Chocolate's aspect-ratio-correct integer
  scaling (`i_scale.c`) was absent from our M7 checklist; nearest-neighbour
  alone will letterbox incorrectly on non-4:3 windows. Added.
- **Config model (M7 minor):** their history records a real bug from
  untyped config bindings (a `&'static str` written as 8 bytes); their fix
  — typed accessor closures per variable — is the pattern to prefer in
  `doom-platform`'s configuration model. Added to M7.
- **DeHackEd (evidence for §8):** doomgeneric ships only stub `deh_*.h`
  headers — i.e. a DOOM derivative shipped without DeHackEd support and
  survived. Useful data for our "decide before M3 ends" open question;
  vanilla-format v1 without `deh_*` is a coherent scope.

## 5. Changes made to the design doc as a result

1. §5 testing: new test classes — hash-based long-run golden regression
   (FNV-1a state + frame hashes, committed text golden, vacuous pass
   without an IWAD) and the real-map parser cross-check.
2. M6: IWAD-gated regression run wired into `scripts/check.sh` (replaces
   part of the manual smoke test), plus a test-profile `opt-level` item.
3. M4: out-of-range index audit (`finetangent`, `xtoviewangle`, colormap /
   sprite scale lookups), a deliberately clipped-seg fixture with a golden
   frame, and the out-of-range-values policy.
4. M3: engine-wide stale-handle = `None` rule with golden fixtures (removed
   attacker; door-line re-trigger during another mover), and the
   `DEVIATIONS.md` ledger next to `SPECIALS.md`.
5. M2: null-sector case defined as `LevelBuildError`; lump-name
   representation decision (raw `[u8; 8]`, case-insensitive) recorded
   before the doom-wad API freezes.
6. M7: MUS sequencer + `GENMIDI` parsing scheduled in doom-core; SFX mixer
   spec matched to `i_sdlsound.c`; aspect-ratio-correct integer scaling;
   typed config bindings + persistent user configuration.
7. §8: DeHackEd evidence (doomgeneric survived without it) and Doom2Rust
   recorded on the guidance-only list with the licence verdict.
