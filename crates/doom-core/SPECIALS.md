# SPECIALS — line special and sector effect coverage

Checklist for ADR 0001 open question 3: every vanilla line special and
sector effect, with the fixture WAD that exercises it (or "none yet" until
one exists). Cross-reference `DEVIATIONS.md`.

## Use-triggered (P_UseSpecialLine)

| # | Name | Status | Fixture |
|---|---|---|---|
| 1 | DR Door (open wait close) | ✅ ported | door.wad |
| 11 | S1 Exit (switch) | ✅ ported (exit flag; `P_ChangeSwitchTexture` with M5) | switch.wad |
| 62 | SR Lift (down wait up stay) | ✅ ported | lift.wad |
| 63 | SR Door (open wait close, retriggerable) | ⬜ scheduled (shares `EV_DoDoor`) | — |
| 32/33/34 | Manual locked door open | ⬜ scheduled (keys arrive with p_inter) | — |
| 26/27/28 | DR locked door | ⬜ scheduled (keys arrive with p_inter) | — |
| 31 | Manual door open stay | ⬜ scheduled (`DoorKind::Open` exists) | — |
| 117/118 | Blazing door raise/open | ⬜ scheduled (speed×4 variant) | — |
| 2/3/7/... | remaining S1/S2 set | ⬜ scheduled with their behaviours | — |

## Cross-triggered (P_CrossSpecialLine)

| # | Name | Status | Fixture |
|---|---|---|---|
| 39 | W1 Teleport | ✅ ported (front side only, dest by sector tag) | teleport.wad |
| 97 | WR Teleport | ⬜ scheduled (same code, no special reset) | — |
| 4 | W1 Raise Door | ⬜ scheduled (`EV_DoDoor` tag path) | — |
| 10/88 | Plat down-wait-up-stay | ⬜ scheduled (shares the plat thinker) | — |
| 52 | W1 Exit | ⬜ scheduled (same exit flag) | — |
| rest of W1/WR set | | ⬜ scheduled with their behaviours | — |

## Sector effects

| Effect | Status | Fixture |
|---|---|---|
| — | none ported yet | — |

## Notes

- The `spechit` array is growable (DEVIATIONS #2).
- Retrigger behaviour for DR/SR is the vanilla one: closing → reopen;
  players only.
- Teleport: front side only; dest searched by sector tag; `z` snaps to the
  floor.
