# doom-headless

No-window binary for tests and servers (ADR 0001, decision 2).

## Usage

```text
doom-headless --wad <file> [--wad <file> ...] [--map <name>]
              [--ticks <n>] [--record <demo>] [--play <demo>]
              [--frame-out <dir>]
```

- WADs load in the given order; later files override earlier lumps.
- `--play` ticks the demo's own length (35 by default when no demo).
- `--record` writes the demo format: magic `DDEM`, version 1, then 6-byte
  `TickCommand`s.
- `--frame-out` writes one raw 320×200 indexed `.frame` file per tick.

## Library use

`doom_headless::{Args, run, Summary}` is the same shell without `main`, so
tests can drive it directly (see `tests/shell.rs`).

## Smoke test with the shareware IWAD

```bash
cargo run -p doom-headless -- --wad /path/to/DOOM1.WAD --map E1M1 --ticks 105
```

Manual only: the shareware WAD is used for development and manual testing
only and is never committed or redistributed (ADR 0001, decision 12).
