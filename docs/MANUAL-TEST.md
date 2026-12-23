# Manual test guide

Three gates need a real machine; everything before them is automated
(294 tests, `scripts/check.sh`). The shareware WAD (`DOOM1.WAD`) is a
dev/manual-testing asset only — never commit it, never redistribute it
(ADR 0001, decision 12).

## Pre-flights (already verified in the sandbox)

These ran clean against the real shareware WAD; rerun them any time:

```bash
# Headless simulation + frame dump of E1M1 (105 ticks = 3 seconds).
cargo run -p doom-headless -- --wad universal-doom/DOOM1.WAD \
    --map E1M1 --ticks 105 --frame-out /tmp/e1m1-frames
#   → 105 .frame files; frame 0 is ~57% lit, 7 palette colours.

# Demo round-trip: the same state hash live and replayed.
cargo run -p doom-headless -- --wad universal-doom/DOOM1.WAD \
    --map E1M1 --ticks 105 --record /tmp/e1m1.dmd
cargo run -p doom-headless -- --wad universal-doom/DOOM1.WAD \
    --map E1M1 --play /tmp/e1m1.dmd
#   → both print the same state hash.

# SFX pipeline: extract a sound lump and write a WAV (44.1 kHz stereo).
cargo run -p doom-platform --example sfx-wav -- \
    universal-doom/DOOM1.WAD DSPISTOL /tmp/pistol.wav
```

## Gate 1 — the windowed binary (needs an X server)

```bash
DISPLAY=:0 cargo run -p doom -- --wad universal-doom/DOOM1.WAD \
    --map E1M1 --scale 3
```

Expected:
- A 960×600 window titled `DOOM`, the E1M1 start room rendered with
  integer scaling.
- Up/down arrows walk forward/back, left/right turn, Enter opens the
  door ahead (the S1 special), Escape quits.
- Without `DISPLAY`, it exits with `doom: video: DISPLAY is not set`
  (verified in the sandbox).

Known limitations while the UI milestone is open: no status bar, no
automap on screen, no menu — the window shows the 3-D view only. The
audio path is silent until gate 2's synthesis decision (below).

## Gate 2 — audio output (needs a sound device)

The SFX device side is done and verified through the WAV sink; a live
device sink is a small implementation on top of `AudioSink`
(`crates/doom-platform/src/audio.rs`):

- `NullAudioSink` — headless/CI (done).
- `FileAudioSink` — WAV dump for offline verification (done; used by
  the pre-flight above; `/tmp/pistol.wav` is playable in any player).
- A real device sink (ALSA/Pulse/SDL) — **needs the host machine**;
  the trait boundary is ready, the implementation is the manual item.

What cannot be verified before a machine: actually hearing SFX and
music during play. Music additionally needs the ADR-0002 decision
(gate 3), because the MUS sequencer + GENMIDI bank + OPL voice model
are done, but the register→waveform synthesis core is not.

## Gate 3 — the OPL synthesis decision (owner, ADR 0002)

Everything up to the OPL registers is ported and pinned (MUS
sequencer, GENMIDI bank, `i_oplmusic.c`'s voice model with the
verbatim frequency/volume tables). The last stage — OPL register
writes → audio samples — has no behavioural reference in Chocolate's
tree (its OPL core is a device driver). Options for ADR 0002:

1. **Hand-rolled OPL2 core** (integer-only, fits the no-crate
   preference; original code, not a port — the largest deviation so
   far, and needs its own reference validation).
2. **A GPL-2-compatible synth crate** via git dependency (matches the
   sanctioned fallback; requires crates.io to unblock or a GitHub
   host).
3. **Defer music; ship SFX** (PC-sound lumps are plain PCM and play
   correctly through the existing mixer).

The decision memo format lives with the other reviews
(`docs/reviews/`); `docs/adr/` stays untouched until the owner writes
the ADR.
