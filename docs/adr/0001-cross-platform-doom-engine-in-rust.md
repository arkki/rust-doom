# ADR 0001: A cross-platform DOOM engine in Rust that runs custom WAD files

- **Status:** Proposed
- **Date:** 2026-12-16

## Context

We want a DOOM engine that:

- runs on desktop platforms (and can later be extended to web),
- is written in Rust,
- loads arbitrary user-made `.wad` files, not only the retail IWADs,
- keeps the clean separation between simulation, rendering and platform code that the original engine has.

A Ghidra analysis of a statically linked Chocolate DOOM build (`DOOMW.EXE` from
`universal-doom`) showed how the original engine is divided. The same division is
the starting point for this design.

| Layer | Original module prefix | What it does |
|---|---|---|
| Core simulation | `P_*`, `G_*`, `D_*` (loop) | Advances the world one tick at a time from player commands. It has no calls into video, input or SDL code. |
| World renderer | `R_*` | Reads world state and writes pixels into a framebuffer. |
| 2D UI | `V_*`, `HU_*`, `ST_*`, `M_*`, `AM_*`, `WI_*`, `F_*` | Draws the status bar, HUD, menus, automap, intermission and finale into the framebuffer. |
| Platform layer | `I_*` | The only code that touches SDL: window setup, page flip, keyboard, mouse and joystick events, timers and sound. |

Two interfaces carry data across those boundaries:

- **Events.** Platform input is translated into engine-neutral events, queued, and
  passed to the menu first and then to the game.
- **Tick commands.** Player input becomes a per-tick command that the simulation
  consumes. The simulation never sees SDL or a keyboard.

Constraints that shape the decision:

- The WAD format, the binary map format and the game's 16.16 fixed-point
  arithmetic are fixed by the existing body of WAD files.
- The implementation may port Chocolate DOOM directly (GPL-2.0-or-later).
- rust-doom (`cristicbz/rust-doom`, Apache-2.0) is read for guidance only. No
  code is copied from it, so its licence does not apply to this project. See
  decisions 12 and 15.
- The project is developed in the private GitHub repository `arkki/rust-doom`,
  which carries a GPL version 2 licence file.
- The code contains no `unsafe`.
- The engine is open source. If the work is ever sold, the saleable part is a
  proprietary WAD, not the engine.
- DOS and other legacy platforms are out of scope. Linux is the first target
  and Windows follows.
- Rust 1.100.1 is the required toolchain. It is not installed yet, but it is
  available from the Debian package repository in the sandbox.

## Decision

### 1. Compatibility target: vanilla WAD format, relaxed limits, no vanilla demo sync

The engine reads and runs content in the classic DOOM and DOOM II binary formats
(maps, textures, flats, sprites, sounds, music). It does **not** promise to
reproduce the original executable tick for tick.

- **In scope for version 1:** classic binary map lumps (`THINGS`, `LINEDEFS`,
  `SIDEDEFS`, `VERTEXES`, `SEGS`, `SSECTORS`, `NODES`, `SECTORS`, `REJECT`,
  `BLOCKMAP`), `PNAMES`, `TEXTURE1`/`TEXTURE2`, palette and colormap lumps.
- **Relaxed limits:** the original engine's fixed-size arrays (visplanes,
  drawsegs, things per map and similar) become growable collections, so large
  custom maps run without engine edits.
- **Not targeted:** demo compatibility with the original executables, and
  savegame compatibility with them.
- **Deferred:** Boom, MBF and other source-port feature sets, UDMF maps, and
  archive-based WADs (`.pk3`, zipped WADs).

The engine ships its own demo and save formats so that tests and players can
rely on them. Both are recorded and played back by this engine only.

### 2. Four modules with a one-way dependency rule

```
core   (simulation)      depends on nothing else in the engine
render (world renderer)  depends on core (read-only) and on the framebuffer type
ui     (2D layer)        depends on core (read-only) and on the framebuffer type
platform                depends on all of the above; nothing depends on platform
```

- `core` has no window, no SDL and no clock. It advances only when told to.
- `render` and `ui` never mutate game state.
- `platform` owns the window, the event loop, the audio device and the
  compositor that calls into `render` and `ui` once per frame.
- A headless binary (no window) is a supported build target from day one. It is
  used for tests and for servers.

Rule enforced in review: `core` must not depend on `render`, `ui` or `platform`,
and no module other than `platform` may depend on a windowing or graphics crate.

### 3. Fixed simulation rate, rendering decoupled

- The simulation runs at a fixed 35 Hz, the original game's tick rate.
- Rendering runs at whatever rate the display allows and interpolates nothing.
  It draws the most recent completed tick.
- Time enters the simulation only through the tick count. The platform layer
  decides when a tick is due.
- The random number generator is seeded and its state is part of the game state.

Consequences: replays and tests are reproducible, a fast machine cannot change
gameplay, and a headless run can simulate as fast as the CPU allows.

### 4. Indices instead of pointers

The original engine links map objects and thinkers with raw pointers into a
custom zone allocator. In Rust:

- Map objects, thinkers and particles are stored in typed arenas
  (`Vec<T>` plus a generation counter, or an equivalent slab).
- References between them are handles (index plus generation), never pointers.
- The zone allocator is not ported. Ordinary Rust ownership replaces it.
- Action-function pointers become an enum of thinker kinds with a `tick` method.

This removes a class of dangling-pointer bugs and makes savegames a matter of
serializing plain data.

### 5. Fixed-point arithmetic as a newtype

World coordinates and angles use the original 16.16 fixed-point format, wrapped
in a `Fixed(i32)` newtype.

- All arithmetic wraps explicitly (`wrapping_add`, `wrapping_mul`), matching the
  32-bit integer behaviour the existing WAD geometry was built for.
- Trigonometry uses the same lookup tables as the original game so that
  movement, line-of-sight and collision match the expected feel.
- Floating point is allowed only in platform-side code such as audio mixing
  or window sizing, never in the simulation.

### 6. WAD loading: any valid WAD, IWAD or PWAD

- The engine accepts one or more WAD files on the command line.
- Lumps are looked up in reverse load order, so later files override earlier
  ones, which is how custom content replaces stock content.
- A file is accepted as the base game if it supplies the lumps needed to start
  a game: at least one map, its textures and flats, and a palette. Retail IWAD
  names are not required.
- Missing lumps produce a clear error naming the lump, not a crash.
- Map lumps are parsed from little-endian bytes with bounds-checked readers.
  Structs are built field by field; no struct is transmuted from raw bytes.
- Maps must ship prebuilt nodes. A node builder is a possible later addition.

The shareware `DOOM1.WAD` already present in the workspace is used for
development and manual testing only. It is not bundled or redistributed, and
it is not a test fixture. See decision 12.

### 7. Software renderer into a framebuffer, presented by a swappable backend

- The world renderer and the UI draw into an engine-owned 320x200 8-bit indexed
  framebuffer, the same model as the original game. This keeps the renderer
  deterministic, testable without a GPU and close to the intended look.
- The platform layer converts the framebuffer to RGBA using the current palette
  and scales it to the window with nearest-neighbour sampling.
- The first backend uses SDL 3 through the `sdl3` crate (MIT licence) for the
  window, input, presentation and audio. It covers both Linux and Windows, and
  its licence is compatible with GPL version 2. `winit` is Apache-2.0 and is
  therefore excluded (decision 12).
- rust-doom's OpenGL renderer is a candidate for a later optional GPU renderer
  (decision 15). It is not the version 1 renderer: it renders floors and
  ceilings differently from the original game and does not reproduce its look.
- The backend sits behind a small trait, so a different backend can replace it
  without touching the engine:

```rust
pub trait Platform {
    fn poll_events(&mut self, out: &mut Vec<Event>);
    fn present(&mut self, frame: &Frame, palette: &Palette);
    fn audio(&mut self) -> &mut dyn AudioSink;
    fn quit_requested(&self) -> bool;
}
```

Exact crate choices are confirmed by a short spike before the renderer work
starts.

### 8. Input: translate at the edge

- Keyboard, mouse and joystick input is translated into `Event` values in the
  platform layer and pushed onto a queue.
- Events are drained once per tick and offered to the menu first. Only events
  the menu does not use reach the game.
- The game keeps a small input state (held keys, mouse deltas, controller axes)
  and builds one tick command per player from it.
- Key bindings, mouse sensitivity and controller mapping live in a
  platform-neutral configuration file.

### 9. Audio behind a sink

- Sound effects are the PCM lumps from the WAD. Music is MIDI data from the WAD
  played through a synthesizer chosen by the platform layer.
- `core` and the sound code in the engine only emit commands such as "play",
  "stop" and "set position". The platform layer turns them into device output.
- Exact audio crates are chosen by spike. The audio backend must work on both
  Linux and Windows.

### 10. Repository layout

```
crates/
  doom-core/       simulation: world, players, thinkers, game loop, save and demo
  doom-wad/        WAD reading, lump directory, map and texture parsing
  doom-render/     world renderer, framebuffer, palette, colormap
  doom-ui/         status bar, HUD, menus, automap, intermission, finale, text
  doom-platform/   Platform trait, event types, configuration
  doom-platform-sdl/    first backend (SDL 3)
  doom-headless/   no-window binary for tests and servers
  doom/            desktop executable and command line
assets/tests/      small fixture WADs made for this project
docs/adr/          architecture decision records
```

### 11. Unsafe policy: none

- The project contains no `unsafe` code. Every crate root carries
  `#![forbid(unsafe_code)]`, so the compiler rejects any attempt to add it.
- This includes the platform backend. It must be written with the safe
  interface of the windowing crate. If a needed operation is available only
  through `unsafe`, that is raised as a new decision instead of lifting the ban.
- WAD bytes are read through bounds-checked little-endian readers.
- Third-party crates may use `unsafe` internally. That is their responsibility;
  the licence and safety review of a crate covers it.

### 12. Licensing: GPL version 2 engine, proprietary WADs allowed

The engine is licensed under **GNU GPL version 2**, matching the `LICENSE`
file in `arkki/rust-doom`. Whether the notices say "version 2 only" or
"version 2 or later" is open question 1.

**Consequence for dependencies.** Apache-2.0 code cannot be combined with GPL
version 2 code in one work. That excludes `winit`, `cpal`, `rodio` and every
other crate that is offered under Apache-2.0 only. A crate offered under either
MIT or Apache-2.0 may be used under MIT. This is why the window backend is SDL 3
(decision 7).

Rules for the engine:

- Every dependency must be compatible with GPL version 2 (MIT, BSD, ISC, zlib
  and similar). A licence check runs in continuous integration.
- No code is copied, ported or adapted from an Apache-2.0 project.
- Ported Chocolate DOOM code keeps its copyright notices.

The porting sources from Chocolate DOOM are:

- `src/doom/` in the Chocolate DOOM repository, which holds the game code,
- the shared top-level files that the DOOM build uses (WAD, zone memory,
  video, sound, input, networking and setup).

Not ported: `src/heretic`, `src/hexen`, `src/strife`, the setup and screensaver
executables, and any DOS-specific code.

**Proprietary WADs.** The engine and a WAD are separate works. The engine is a
program; a WAD is data that is loaded at run time through a published file
format. WADs have been treated this way throughout the DOOM community since the
engine source was released. This lets the engine stay under the GPL while a WAD
is sold under its own terms. Buyers receive the engine under the GPL, with its
source, and the WAD under our own licence.

A WAD may be sold as proprietary only if:

- it contains only assets that we own or have a licence for,
- it does not contain, and does not require the buyer to supply, assets from an
  id Software IWAD. A map set that needs `DOOM1.WAD` to run is not standalone,
- it contains no engine code.

**Shareware WAD.** `DOOM1.WAD` is used for development and manual testing
only. Its terms allow free distribution but not selling it, and its artwork,
sounds and levels belong to its publisher. It is never bundled with the engine
or with a release. Tests use small WADs made for this project.

These licence statements are an engineering assessment, not legal advice. A
lawyer should review them before anything is sold.

### 13. Platform scope: Linux first, Windows next, no legacy platforms

- **Version 1:** Linux, x86-64, with a window and with a headless build.
- **Next:** Windows, x86-64. The code must not use Linux-only system calls
  outside the platform backend, so that adding Windows is backend work only.
- **Not supported:** DOS, DOS extenders, 16-bit builds, classic Mac OS, OS X
  on PowerPC, and any other platform the original engines targeted.
- **Out of scope unless requested later:** web and mobile.

File-system paths, config file locations and default directories are decided
by the platform layer. The engine receives already-resolved paths.

### 14. Testing

- **Unit tests** for WAD parsing, fixed-point math and lookup tables.
- **Fixture WADs:** small hand-built WADs in `assets/tests`, each exercising one
  feature (one map with a door, one with a lift, a texture override, a malformed
  lump).
- **Golden tick tests:** load a fixture, feed a recorded command sequence,
  compare the resulting game state against a stored snapshot.
- **Frame tests:** the headless build renders a known map and tick to a
  framebuffer, which is compared against a stored image.
- **Malformed-input tests:** fuzzed WAD files must never panic or hang.

### 15. rust-doom: guidance only

rust-doom (`cristicbz/rust-doom`) was assessed on 2026-12-16.

| Property | Finding |
|---|---|
| Licence | Apache-2.0 |
| Last commit | 2021-10-25 |
| Size | About 11,200 lines of Rust in four crates: `wad` 3,800, `engine` 4,200, `game` 2,750, `math` 360 |
| Kind of project | A renderer and level viewer. It has no monsters, weapons, items, game rules or game loop. |
| Origin | Written from the published format specifications and the Doom Wiki, not from the C source |
| Mathematics | Floating point (`f32`, `cgmath`) |
| Renderer | OpenGL 3, hardware accelerated |
| Code style | Edition 2018. Depends on `failure` and `structopt`, which are no longer maintained |

How it is used:

- **Guidance only.** No code is copied, ported or adapted from it. Nothing in
  this project is a derivative of rust-doom, so its Apache-2.0 licence does not
  apply here.
- It may be read to see how WAD parsing, BSP traversal and renderer structure
  can be expressed in idiomatic Rust.
- Whatever is learned from it is written fresh for this project, following the
  decisions here: fixed-point math (decision 5), arenas with handles
  (decision 4) and no `unsafe` (decision 11).
- Its floating-point math and its OpenGL renderer do not fit the version 1
  design.
- Gameplay is ported from Chocolate DOOM.

**Project repository.** The project lives in the private GitHub repository
`arkki/rust-doom`. It is a new repository, not a fork of `cristicbz/rust-doom`.
On 2026-12-16 it held a GPL version 2 licence file, a README and a `.gitignore`,
and no code. Access is through a personal access token that is stored outside
the repository and is never committed.

### 16. Toolchain and code style

- The toolchain is Rust **1.100.1**, pinned in `rust-toolchain.toml`. In the
  sandbox it is installed from the Debian packages `rustc` and `cargo`, both at
  version 1.100.1.
- The crates use the newest stable language edition that 1.100.1 supports.
  `rustfmt` formats the code and `clippy` runs with warnings treated as errors.
- **The port copies behaviour, not C structure.** The game rules come from
  Chocolate DOOM, but the code is written as current Rust: no global mutable
  state, no ported zone allocator (decision 4), newtypes such as `Fixed`,
  enums instead of integer constants and function pointers, and `Result` for
  every failure. A one-to-one translation of C statements is not accepted.
- **Network limit in the sandbox.** crates.io access was reported as enabled on
  2026-12-16, but the sandbox proxy still rejected `crates.io`,
  `index.crates.io`, `static.crates.io` and the Rust download host when tested
  that day. Until downloads succeed, work proceeds on the parts that need only
  the standard library: the WAD reader, the simulation, the software renderer,
  the UI and the headless build. The SDL backend starts when crate downloads
  work.

## Consequences

Positive:

- Porting an existing, well-tested implementation avoids re-deriving game
  behaviour from specifications.
- DOS and other legacy platforms add no code and no constraints.
- The simulation is pure Rust data with no platform dependencies, which makes it
  testable headless and portable to any platform the backend supports.
- Custom WADs of any size run, because the original fixed limits are gone.
- Replays and tests are deterministic.
- Renderer, audio backend and window system can each be replaced without
  touching the simulation.
- The engine can stay open source while a game built on it is sold through its
  WAD.
- rust-doom gives a working example of how this problem looks in idiomatic
  Rust, without imposing its licence.
- No `unsafe` code means the compiler enforces memory safety in every line of
  the project.

Negative:

- The engine will not play original demos in sync and cannot load original
  savegames.
- A software renderer will not use modern GPU effects. Enhanced rendering can be
  added later as an alternative renderer behind the same interface.
- The index-plus-generation data model is more verbose than the original
  pointer-based one.
- UDMF, Boom features and archive WADs are not supported in version 1.
- The engine must be distributed under GPL version 2, including its source.
  Anyone may reuse the engine with their own content.
- A proprietary WAD must be built entirely from assets we own or licence, which
  rules out reusing the shareware artwork.
- Crates offered only under Apache-2.0 cannot be used. That rules out `winit`
  and the common Rust audio crates.
- The window and audio backend cannot be started in the sandbox until crates
  can be downloaded.
- Windows is not available until the second platform milestone.

## Alternatives considered

| Alternative | Why not chosen |
|---|---|
| Bit-exact port of the original executable (demo and save compatible) | Most of the effort goes into reproducing undefined behaviour and original bugs. It is not needed to run custom WADs. Can be pursued later. |
| Hardware-accelerated renderer from the start | Adds GPU-specific failure modes, makes frame tests harder and is not required for the classic look. Left as a later alternative renderer. |
| Raw pointers and a ported zone allocator inside `unsafe` | Closer to the original code, but gives up the main safety benefit of using Rust. |
| Floating-point world coordinates | Simpler arithmetic, but changes collision and movement results for existing maps and breaks the lookup-table match. |
| Use the Chocolate DOOM binary through FFI instead of rewriting | Runs existing content, but is not a Rust engine, keeps the C platform layer and does not give the requested architecture. |
| `winit` with `wgpu` as the first backend | `winit` is Apache-2.0, which is incompatible with GPL version 2. SDL 3 is used instead. |
| Allow `unsafe` in the platform backend | Not wanted. The backend is expected to be possible with the safe interface of the SDL 3 crate, which the spike confirms. |
| Keep the Chocolate DOOM source layout and port every game it contains | More work and more code to maintain, for games that are not part of this project's goal. Only the DOOM game code is ported. |
| Publish under GPL version 3 | Version 3 would allow Apache-2.0 crates such as `winit`. Not chosen: the project's licence is GPL version 2. |
| Copy or adapt code from rust-doom | It is Apache-2.0, which cannot be combined with GPL version 2 code. It is used as guidance only (decision 15). |
| Use rust-doom's OpenGL renderer as the version 1 renderer | It does not reproduce the original game's rendering and needs a GPU, which makes frame tests harder. Its code also cannot be copied (licence). A GPU renderer may be written fresh later. |
| Ship the shareware `DOOM1.WAD` with a release | Its terms do not allow selling it and its assets are not ours. It is used for development and manual testing only. |
| Write the port as a line-by-line translation of the C code | Faster at first, but it would carry global state, raw pointers and the C control flow into Rust and defeat the purpose of using Rust. |

## Follow-up ADRs

- 0002: Crate selection for windowing, presentation and audio (after the spike),
  including how crates are obtained while crates.io is unreachable
- 0003: Savegame and demo file formats
- 0004: Configuration file format and default bindings
- 0005: Network play, if it is wanted

## Open questions

1. **GPL version 2 only, or version 2 or later?** The repository's licence
   file is GPL version 2 and this ADR follows it. Apache-2.0 crates are
   excluded unless the licence changes.
2. **How do we obtain third-party crates?** crates.io is still rejected by the
   sandbox proxy as of 2026-12-16. The SDL backend cannot start until downloads
   work or the crates are vendored.
3. **Which DOOM IWAD levels of features matter?** For example, should the
   engine run DOOM II maps that rely on larger line and thing counts? Relaxed
   limits cover this, but special line types and sector effects need a
   checklist.
4. **Should a map node builder be included** so that WADs without `NODES` can
   run?
