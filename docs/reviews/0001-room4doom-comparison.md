# Review: room4doom (flukejones) compared against this project

- **Date of review:** 2026-12-17
- **Reviewed repository:** https://github.com/flukejones/room4doom ("ROOM — Rusted Doom")
- **Relates to:** [Design doc 0001](../design/0001-implementation-plan.md),
  [ADR 0001](../adr/0001-cross-platform-doom-engine-in-rust.md)
- **Rule applied (ADR decision 15, same for every external project):** read
  for guidance only; **no code is copied, ported or adapted**. Ideas,
  behaviour and architecture are facts and may inform our fresh
  implementation. The behavioural porting source for this project remains
  Chocolate DOOM alone.

## 1. What room4doom is

`room4doom` is a personal Rust rewrite of DOOM by Luke Jones, started in
November 2020, transliterated as closely as possible from the original C
rather than written from specs (the author followed the DIYDoom blog
series). Its primary reference is the **3DO port source dump by Burger
Becky**, with the original linux-doom source used only where the 3DO source
was insufficient; the README explicitly invokes the DOOM Licence's
"educational use" clause (clause 2) to justify this. The repo carries an
**MIT `LICENSE`** (since a recorded "license change"), but because the code
is a transliteration of the DOOM C source — whose linux-doom lineage has
been GPL-2 since id's 1999 relicensing — that MIT claim is legally
contestable; the code is in practice a DOOM-source derivative. It is active
and substantial: 34 commits on `main`, last push October 2026, 44 stars,
~33 workspace crates (game + renderer + a full GPUI-based map editor, BSP
node builder `tools/rbsp`, voxel support, VR, wgpu renderers). It is a
fully playable game: classic 2.5D software renderer plus an experimental
full-3D renderer, original-demo-compatible gameplay, OPL2 FM music
emulation, Boom/UMAPINFO/MAPINFO/XNOD support, and a separate line of
tooling.

## 2. Architecture comparison

| Dimension | room4doom | Our design (ADR 0001 / plan 0001) |
|---|---|---|
| **Crate layout** | 33 crates, feature-gated (`gameplay`, `gamestate`, `level`, `math`, `wad`, `render/{backend,common,software25d,software3d,wgpu3d,VR}`, `sound/*`, `input`, tools). Heavy dep list: wgpu, winit, sdl2, glam, serde, rodio/cpal, gpui | 7 crates, strict one-way graph (`doom-wad → core → render/ui → platform → backends`), zero external deps through M6 |
| **Simulation/rendering separation** | Present but porous: `gameplay` (P_* logic) is a library, but the winit game loop in `game-exe` reaches directly into game state, UI subsystems and input in one file; subsystems (statusbar/intermission/menus) live in `game-ui` and are mutated by the loop | Strict: `doom-core` never sees window/input/clock; render/UI take `&` state; platform drains events and presents `Frame` |
| **Data model** | Raw pointers everywhere: intrusive circular linked list of `Thinker` (`prev/next: *mut Thinker`), hand-rolled `ThinkerAlloc` pool over `alloc()`, `MapPtr<T>` reference wrappers, player↔mobj and sector→specialdata raw-pointer links; extensive documented `unsafe` | `Handle<T>` (index+generation) into `Arena<T>`; thinkers as a `Thinker` enum; no `unsafe` anywhere (`#![forbid(unsafe_code)]`) |
| **Math** | `FixedT(Inner)` newtype, generic over backend width: 16.16 (i32, default), 48.16 or 32.32 (i64, feature flags); `fixed_mul`/`fixed_div` via wide intermediate; original finesine/finecosine tables; started all-`f32`, reverted in 2026-03 to fixed-point for demo compatibility. Some float remains (angles stored as radians `f32` in mobj, save format writes f32) | `Fixed(i32)` 16.16 wrapping newtype + `Angle(u32)` BAM; trig tables ported from `tables.c`; grep-enforced no-float rule in core/render |
| **Game loop** | winit `ApplicationHandler` + accumulator `TimeStep` (28.571 ms ≈ 35 Hz), then render, with optional sub-tic `frac()` frame interpolation; separate SDL2 loop | Platform decides tick due; 35 Hz fixed; render draws last completed tick, no interpolation |
| **WAD loading** | Reads whole file, caches **every lump's bytes** into owned `Vec<u8>`; reverse-order lookup; map lumps by marker-index arithmetic; blockmap offsets read as **u16** to survive >64 KiB blockmaps; `panic`-ing convenience APIs alongside fallible ones; index-out-of-range reads would panic, not error | Bounded LE reader, every malformed read an `Err` naming the lump; header/directory sanity checks; `WadSet` reverse lookup; eager blockmap validation (our parser already reads offsets as u16 — matches their lesson) |
| **Renderer** | Three paths: classic software25d (**visplanes deliberately removed** for speed), full-3D software with depth buffer, and wgpu GPU paths; backends: pixels, softbuffer, SDL2, wgpu; hi-res/widescreen | One path: classic 320×200 indexed software renderer faithful to `r_*.c`, growable visplanes/drawsegs instead of removing them |
| **Input** | `input` crate with winit/SDL2 backends, `InputState` key set, menu consumes events first (same shape as ours) | Platform `Event` queue → menu first → game; one `TickCommand` per player per tick |
| **Audio** | Commands over an mpsc channel (`SoundAction`) to a sound thread; `sound-common` (MUS→MIDI, spatial), own **OPL2/OPL3 FM emulator** crate, rodio/cpal output, optional GUS SoundFont | `SoundCommand` (play/stop/change-pitch) emitted by core; device + MIDI synth in M7, synth choice by ADR 0002 spike |
| **Unsafe** | Pervasive but disciplined: documented `SAFETY:` comments, clippy `undocumented_unsafe_blocks`, custom allocator, `get_unchecked` in hot paths | Forbidden compile-time |
| **Deps/licence hygiene** | `deny.toml` (cargo-deny), CI demo-regression workflow; shareware `doom1.wad` and a 3.2 MB SoundFont committed into the repo | Zero deps M0–M6, licence scan in CI, shareware WAD never committed (ADR decision 12) |

## 3. Lessons for our M2–M6

### Worth adopting (as ideas only)

1. **The demo-regression CI gate.** room4doom's `.github/workflows/demo-regression.yml`
   plays demos headless in CI and compares a per-tic gameplay fingerprint
   against committed golden hashes, specifically to catch
   "gameplay/physics/RNG changes that break demo determinism". Our M3
   golden-tick snapshots do this per fixture WAD; the lesson is to make the
   **determinism check a named CI workflow**, not just a test inside
   `cargo test`, so regressions in replay byte-equality are a distinct,
   loud signal.
2. **Demo compatibility as the forcing function for fixed-point.** Their
   README history is the single most relevant validation of our ADR
   decision 5: they ran gameplay in `f32` for two years, it broke original
   demo playback, and they "totally reversed course", ripped floats out of
   gameplay, and restored 16.16 (now default) with 48.16/32.32 as
   *optional* features. Our `Fixed(i32)` wrapping design is confirmed by
   someone who paid the cost of not having it.
3. **Thinker iteration order is a determinism surface.** Their `Thinker`
   doc comment records why they rejected a growable-`Vec`-with-removal
   scheme: dead slots change iteration order and "then recorded demo
   playback may be quite different to OG Doom". Our `Arena<Thinker>` must
   specify and test that tick iteration is in a stable, deterministic order
   (stable index order, removals applied after the pass) — recorded in the
   design doc as an explicit M2/M3 acceptance criterion and test.
4. **Savegame round-trip test on a mid-flight mover.** Their
   `gameplay/src/save.rs` ends with a test that starts E1M1's
   walk-triggered lift, runs 16 ticks, saves, runs 229 ticks uninterrupted,
   reloads the save into a fresh level, runs the same 229 ticks, and
   asserts identical sector heights. Our M2 serialization checkbox and M3
   golden-tick tests include exactly this shape: *save mid-action, reload,
   continue, compare against the uninterrupted run*. Also useful: their
   save format stores **authored line-special numbers, not rewritten ones**
   ("a line special is only ever consumed, never rewritten") — a
   compact-serialization insight our own format reuses.
5. **MUS→MIDI conversion before the synth.** Their `sound/common/src/mus2midi.rs`
   reminds us that DOOM music lumps are MUS, not MIDI; any M7 synthesizer
   needs a MUS→MIDI converter first (Chocolate ships `mus2mid.c`, a clean
   port from our existing reference). Their pure-Rust OPL2 emulator is also
   proof that authentic FM music is achievable with no external synth
   dependency — a strong candidate for the stdlib-only branch of the
   ADR 0002 spike.
6. **Cross-reference tests against an external decoder.** Their
   `data/test_files/` contains JSON dumps of E1M1's things/linedefs/sectors
   (generated from omgifol) and asserts their parser reproduces them. We do
   this in spirit with fixture WADs; adding one real-map cross-check
   (shareware E1M1 parsed locally, counts and spot values compared against
   published reference data, never committing the WAD) hardens our parsers
   against real-world quirks beyond our tiny fixtures.

### Worth avoiding (given our goals)

- **Raw pointers, custom allocators, intrusive lists.** Their
  `ThinkerAlloc` is hundreds of lines of documented `unsafe`, a
  stable-address pool, `from_erased` casts, and pointer-comparison logic in
  the save code; their own doc comment admits Doom's zone allocator
  "introduces a lot of overhead and makes things harder to prove correct".
  Our Handle+Arena design exists precisely to avoid this; the report
  confirms that cost in detail.
- **Panic-based parsing paths.** `WadData::new` panics on failure,
  `read_header`/`read_dir_data` index unchecked (panic on truncated WADs).
  Our Result-everywhere, bounds-checked, fuzz-tested reader (M1, done) is
  strictly better for the "arbitrary user WADs" goal.
- **Committing shareware assets.** `data/doom1.wad` (shareware IWAD) and a
  SoundFont sit in their repo. Our ADR decision 12 forbids this; do not
  drift toward it even for convenience.
- **Semantics drift as "improvements" during the port.** BSP for
  collision/aiming/line-of-sight instead of blockmap, visplane removal,
  radian angles — fine for their goals, but each changes vanilla behaviour
  and they had to chase bugs (e.g. the blockmap i16 overflow they
  discovered as a consequence). Our vanilla-faithful, relaxed-limits stance
  should not absorb such substitutions before v1 behaviour is golden-locked.
- **Feature-flagged variable-width math.** `FixedT` supporting
  16.16/48.16/32.32 multiplies test surface; our single `Fixed(i32)`
  matches the format WADs were authored for.

## 4. Licence statement (exact)

The repo's `LICENSE` is **MIT** (Copyright 2020 Luke Jones). However, the
README documents that the code is a transliteration of the DOOM C source
(3DO dump + linux-doom), used under the DOOM Licence's educational-use
clause. Since linux-doom was relicensed **GPL-2** in 1999 and a
transliteration is a derivative work, the effective lineage is GPL-2, and
the MIT relabelling is doubtful; the 3DO dump's terms are murkier still
(non-commercial DOOM Licence terms, which is why the README leans on DSL
clause 2).

Practical rule for us: **ideas, behaviour and architecture may be freely
taken** (facts are not copyrightable), **code may not be copied from it** —
not because MIT would be incompatible with our GPL-2-only (MIT is
compatible in the abstract), but because its upstream provenance cannot be
cleanly verified. Our clean porting source remains Chocolate DOOM
(GPL-2-or-later, taken at v2), exactly as ADR decision 12 already
specifies. If we ever wanted to copy from room4doom, the safe path would
be: identify the upstream Chocolate/DOOM behaviour it implements, and port
*that* from Chocolate directly.

## 5. Gap list — subsystems room4doom solves that our plan had not scheduled

| Subsystem | room4doom | Our plan (status after review) |
|---|---|---|
| **Extended node formats (XNOD/ZNOD)** | Full support; a large share of modern PWADs ship ZDoom-built nodes instead of vanilla `NODES` | Vanilla lumps only. New open question: detect-and-error clearly is the minimum; XNOD (uncompressed) is a cheap extension |
| **Boom `SWITCHES` / `ANIMATED` binary lumps** | Parsed and tested against real WADs (SIGIL, Sunder, Eviternity) | New open question: without them, animated flats and switch textures silently break in many community WADs |
| **UMAPINFO / MAPINFO** | Full UMAPINFO parser; ZDoom MAPINFO partially | Not scheduled (Boom-adjacent; defensible for v1, but UMAPINFO is the community's standard for custom episodes) |
| **MUS→MIDI conversion** | Own `mus2midi.rs` | Now scheduled in M7: `mus2mid` port from Chocolate before the synth path |
| **Config persistence** | `~/.config/room4doom/user.toml`, CLI options saved/restored | Now an explicit M7 checkbox (with ADR 0004) |
| **OG-demo playback** | Complete original DOOM demo compatibility | Deliberately out of scope (own demo format); a decision, not a gap — but their data point that demo playback is their top regression guard is adopted |
| **Node builder** | `tools/rbsp` (full BSP builder) + 3D BSP | Deferred (ADR open question 4); confirmed as a big standalone effort |
| **Automap** | Missing (their TODO) | Scheduled (M5, `am_map`) — we are ahead here |
| **DOOM II cast call / bunny screens** | Missing | Now itemized explicitly in M5 (`f_finale`) |

## 6. Changes made to the design doc as a result

1. M2 acceptance: thinker iteration-order determinism contract + test.
2. M2 acceptance: mid-action save round-trip (fires when M3 movers exist).
3. M2 save prototype: stores authored line-special numbers, never
   runtime-rewritten ones.
4. M5: cast call and bunny screen itemized under `f_finale`.
5. M7: `mus2mid` port and persistent user configuration as checkboxes.
6. §5 testing: named CI determinism workflow as a quality gate; real-map
   cross-check test class (IWAD-gated, WAD never committed).
7. §8 open questions: extended node formats and Boom binary lumps.
8. §8: room4doom recorded on the guidance-only list with the licence caveat.
