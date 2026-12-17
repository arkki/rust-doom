# Proposal: improving the design doc with the external-review findings

- **Date:** 2026-12-17
- **Relates to:** [Design doc 0001](../design/0001-implementation-plan.md),
  [room4doom review](0001-room4doom-comparison.md),
  [Doom2Rust review](0002-doom2rust-comparison.md)
- **Status:** proposal — items marked ✅ are already applied; the rest await
  a go/no-go per item.

Both reviews found our core decisions sound (fixed-point math, Handle/Arena
over pointers, no zone allocator, stdlib-only, no-unsafe, own save/demo
formats — each validated by a project that paid the cost of the
alternative). The findings cluster into two kinds: **doc edits** (already
folded in) and **structural changes** (proposed below). This document
covers the structural ones; none change the ADR.

## 1. Already applied (summary) ✅

- M2: thinker iteration-order determinism contract; mid-action save
  round-trip acceptance; authored-specials save rule; null-sector =
  `LevelBuildError`; lump-name decision recorded.
- M3: stale-handle = `None` policy; `DEVIATIONS.md` ledger; door-retrigger
  fixture.
- M4: out-of-range index audit; clipped-seg fixture; out-of-range values
  policy.
- M5: DOOM II cast call and bunny screen itemized.
- M6: IWAD-gated vacuous-pass regression run; test-profile `opt-level`.
- M7: MUS sequencer + `GENMIDI`, SFX mixer spec, aspect-correct scaling,
  typed config bindings, config persistence.
- §5: hash-based long-run goldens; real-map cross-check; named CI
  determinism workflow.
- §8: XNOD/Boom-lumps open question; DeHackEd evidence; both projects on
  the guidance-only list.

## 2. Proposed structural changes

### 2.1 Split M7 into platform and audio milestones (medium effort)

**Problem.** The reviews showed audio is a subsystem of its own: MUS
sequencer, `GENMIDI` instruments, OPL2-vs-MIDI decision, SFX mixer
semantics. Squeezing it into "M7: SDL backend" makes the milestone
unbounded and couples it to the window backend's crate choices.

**Proposal.** Restage as:

- **M7 — platform shell**: `Platform` trait, SDL backend spike, window +
  present + input, aspect-correct scaling, config model (ADR 0002).
- **M8 — audio pipeline**: `SoundCommand` consumption, SFX mixer per
  `i_sdlsound.c`, MUS sequencer + `GENMIDI` parsing in doom-core, synth
  decision (hand-rolled OPL2 is proven feasible in both Rust ports),
  config persistence (ADR 0002/0004).

v1-playable then means M0–M7 with silent audio; M8 follows immediately.
Everything M8 needs from the simulation (SoundCommand emission) is already
scheduled in M3, so nothing moves backward.

### 2.2 Add a scheduled M9 "extended formats" milestone instead of an open question (small effort)

**Problem.** XNOD/ZNOD nodes and `SWITCHES`/`ANIMATED` lumps are currently
an open question; both ports support them and both report modern PWADs
rely on them. Leaving it open risks a rushed, untested addition later.

**Proposal.** Decide now: **v1 detects and errors clearly** (naming the
unsupported node format); **M9 adds XNOD + the two Boom binary lumps** as
a small, testable milestone after v1, with real-PWAD test data. UMAPINFO
stays out unless requested. This turns an open question into a scheduled,
estimated item and keeps the v1 scope honest.

### 2.3 Make golden-test infrastructure one section with one tool (small effort)

**Problem.** Findings added three golden classes (byte frames, tick
snapshots, long-run hashes) plus an IWAD-gated run and a CI determinism
workflow. Without a unifying shape this becomes five half-built mechanisms.

**Proposal.** Add a §5 subsection "Golden infrastructure": one bless flag
convention, one `doom-headless` verify mode driving all three classes, a
hash-text format (`tick, state_fnv1a, frame_fnv1a`) for long runs, byte
files only for short fixtures, and the named CI workflow consuming the
same verify mode. Write it once, in M6, when the headless binary exists.

### 2.4 Promote the deviation governance to a first-class process (small effort)

**Problem.** `DEVIATIONS.md` and `SPECIALS.md` are mentioned as M3 items,
but the reviews show drift control is what keeps a port honest
(room4doom's semantics drift; Doom2Rust's `known-deviations.md`).

**Proposal.** Add to the execution protocol (§1): any behavioural
difference from Chocolate DOOM requires a `DEVIATIONS.md` entry in the
same commit; a deviation without a cited reason is rejected in review.
The design doc links both files as canonical references in §5's testing
table (fixtures ↔ specials ↔ deviations).

### 2.5 Freeze the doom-wad name API behind the level-build decision (small, do it in M2)

**Problem.** Both reviews found real PWADs use arbitrary bytes in 8-byte
names; our printable-`String` validation may reject valid WADs. The API
freezes the moment level build consumes it.

**Proposal.** In the next M2 cycle: change `LumpInfo.name` to `[u8; 8]`
with a case-insensitive `name_eq` helper (and lossy display impl), and
port the `doom-wad` tests. This is the one finding that should change
**code** now, before M2's level build builds on top of it.

### 2.6 Extend the fuzz harness to map parsers (small effort, M2)

**Problem.** The no-panic fuzz test currently mutates only the WAD
container path; the map/resource parsers (cycles 6–12) are fuzzed only
indirectly. A truncated `TEXTURE1` or `BLOCKMAP` inside an otherwise
valid WAD is exactly the malformed case users will produce.

**Proposal.** Extend the mutation test to build valid WADs from fixture
lumps, then corrupt individual lump payloads (map lumps, `TEXTURE1`,
`BLOCKMAP`, `PLAYPAL`) and run every parser per iteration. Small addition
to `malformed_input.rs`, big confidence gain.

## 3. Recommended order

| # | Item | When | Effort |
|---|---|---|---|
| 2.5 | Lump-name `[u8; 8]` change | now, in M2 | small |
| 2.6 | Map-parser fuzz extension | now, in M2 | small |
| 2.4 | Deviation governance protocol | M3 start | small |
| 2.1 | M7/M8 restage | next doc edit | medium |
| 2.3 | Golden infrastructure section | M6 start | small |
| 2.2 | M9 extended formats | next doc edit | small |

Items 2.1, 2.2 and the 2.3 subsection are doc-only and can land in one
commit once approved; 2.5 and 2.6 are TDD cycles in the current milestone.

## 4. Not adopted, deliberately

- Vanilla demo/save compatibility (both ports carry heavy code for it;
  our own formats are a decided ADR-level choice).
- OPL2 synth via a vendored third-party crate (`oplon`); if M8 wants an
  OPL2 core, it gets a licence + preference audit in the ADR 0002 spike.
- Any second porting source in `reference/` (doomgeneric or room4doom
  trees); Chocolate DOOM stays the single behavioural reference.
- Variable-width math backends, GPU renderers, netplay: unchanged from
  ADR 0001's alternatives table.

## Outcome (2026-12-17)

Option A was chosen and implemented: `crates/doom-render/tests/frame_analytic.rs`
asserts the golden frame against values derived from the fixture's known
geometry — the east wall's screen span (columns 106–213), its bottom edge
(row 134, the vanilla projection of the 41-unit eye height), the ceiling
edge (row 28), texture presence inside the span, the north wall's coverage
of the left edge, and the floor fill below the wall. The design doc's
visual-review gate is satisfied by these assertions; the PNG stays
committed for anyone who wants to look.
