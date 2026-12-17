# DEVIATIONS — deliberate differences from Chocolate DOOM

Every entry states what changed, why, and what was given up. A code change
that differs behaviourally from Chocolate DOOM without an entry here is
rejected in review (design doc §1 rule 8).

| # | Site | Deviation | Why | Given up |
|---|---|---|---|---|
| 1 | `line_opening` | Single-sided lines return defined values (`open_top`/`open_bottom` from the front sector, `open_range = 0`) instead of leaving the original's globals stale | The original leaves `opentop/openbottom/lowfloor` from the previous call; undefined in Rust terms and unusable | Nothing observable: callers gate on `open_range == 0` |
| 2 | `check_position` `special_hits` | The `spechit` array grows dynamically instead of overflowing after 8 entries (`MAXSPECIALCROSS_ORIGINAL`) | Relaxed limits (ADR decision 1); the original's overrun is undefined behaviour | The vanilla overrun side effects (engine-state corruption) — intentionally |
| 3 | `think_mobj_xy` blocked steps | `P_SlideMove` is not yet ported: a blocked player step zeroes momentum instead of sliding along the wall | Slide projection is a follow-up port; stopping is safe and deterministic | Wall-sliding feel in tight corridors |
| 4 | `use_lines` | Linear scan over all lines with parametric segment containment instead of `P_PathTraverse`'s blockmap walk | Same nearest-intercept result for current map scales; simpler and deterministic | Large-map performance (irrelevant at fixture scale; revisit with real IWADs) |
| 5 | `move_plane`'s blocked check | `P_ChangeSector` simplified: any solid mobj in the sector whose body would intersect the moved plane blocks, regardless of `crush` nuance per floor/ceiling case | Full crush semantics arrive with the crushing specials | Exact vanilla crush behaviour for `crush=true` movers (no fixture exercises it yet) |
| 6 | Door/Plat state writes | Thinker state is written back through the arena (structured) instead of mutating in place through pointers | Rust ownership; the tick contract (clone → think → write) is deterministic | None |
| 7 | `doom-wad` lump names | Stored as raw `[u8; 8]` with case-insensitive lookup, not the original's `char[8]` toupper-compare | Same semantics, typed | None |
| 8 | Timers | No wall-clock or timer code in the simulation; ticks advance only via `Game::tick` | ADR decision 2 (no clock in core) | None (the platform layer owns pacing) |
| 9 | `flat_pixel_at` | Floor/ceiling flats are rendered per pixel via inverse projection instead of vanilla's visplane span system | Simpler deterministic formulation of the same geometry; visplane bookkeeping (spans, portals) not needed for the fixture scale | Vanilla's span-based flat rendering (identical texel output, different iteration order) |
