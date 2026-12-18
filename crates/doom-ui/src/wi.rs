//! The intermission stats screen: `wi_stuff.c`'s `WI_drawNum`,
//! `WI_drawPercent`, `WI_drawTime` and the single-player `WI_drawStats`
//! slot layout. Patches are ids the caller resolves (the fixture skin
//! band; real WAD lumps resolve through the same structure).

use doom_core::tables::TICRATE;
use doom_render::Frame;
use doom_render::frame::{HEIGHT, WIDTH};

/// `SP_STATSX`/`SP_STATSY` from `wi_stuff.c`.
pub const SP_STATSX: i32 = 50;
pub const SP_STATSY: i32 = 50;
/// `SP_TIMEX`/`SP_TIMEY`.
pub const SP_TIMEX: i32 = 16;
pub const SP_TIMEY: i32 = 200 - 32;
/// `WI_TITLEY`.
pub const WI_TITLEY: i32 = 2;

/// The intermission big font: digit patch ids (`num[0..9]`), the
/// percent/colon/minus/sucks patches, and the fixture patch box sizes
/// (real WAD patches carry their own widths).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WiFont {
    /// Patch id of digit 0 (`num[0]`); 1..9 follow.
    pub num_base: u8,
    pub percent: u8,
    pub colon: u8,
    pub minus: u8,
    /// The "sucks" patch for times beyond 61*59.
    pub sucks: u8,
    pub num_width: i32,
    pub num_height: i32,
}

/// The label patch ids of the single-player stats screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpLabels {
    pub kills: u8,
    pub items: u8,
    pub secret: u8,
    pub timepatch: u8,
    pub par: u8,
    pub label_width: i32,
    pub label_height: i64,
}

/// One player's final stats for the screen (`wbs` counts).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WiStats {
    /// Episode number (par shows below episode 3).
    pub epsd: u32,
    pub kills: i32,
    pub items: i32,
    pub secrets: i32,
    /// Total time in seconds (`cnt_time`).
    pub time: i32,
    /// The par time in seconds, if the episode has one.
    pub par: Option<i32>,
}

/// The single-player counting state machine (`WI_initStats` +
/// `WI_updateStats`): odd `sp_state`s pause TICRATE ticks, even ones
/// count kills/items/secrets by 2 and time/par by 3 toward their
/// targets, `accelerate` snaps everything to the targets, and state 10
/// waits for the accelerate key to advance. Sounds surface as
/// `WiEvent`s (the shell plays them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WiEvent {
    /// `sfx_pistol` on `!(bcnt & 3)` during counting.
    Pistol,
    /// `sfx_barexp` when a stage completes or accelerate snaps.
    Barexp,
    /// `sfx_sgcock` + advance from state 10.
    Advance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatsCounter {
    /// Achieved kills and the level's kill total (`skills`/`maxkills`).
    kills: i32,
    max_kills: i32,
    items: i32,
    max_items: i32,
    secrets: i32,
    max_secrets: i32,
    /// Total time and par time in tics.
    stime: i32,
    partime: Option<i32>,
    sp_state: u32,
    cnt_kills: i32,
    cnt_items: i32,
    cnt_secret: i32,
    cnt_time: i32,
    cnt_par: i32,
    cnt_pause: i32,
    bcnt: i32,
    /// Vanilla `acceleratestage`.
    accelerate_stage: bool,
}

impl StatsCounter {
    /// Port of `WI_initStats` with the `wbs`/`plrs` values folded in as
    /// parameters. Times are in tics (`stime/TICRATE` shows).
    #[allow(clippy::too_many_arguments)]
    pub fn init(
        kills: i32,
        max_kills: i32,
        items: i32,
        max_items: i32,
        secrets: i32,
        max_secrets: i32,
        stime: i32,
        partime: Option<i32>,
    ) -> StatsCounter {
        StatsCounter {
            kills,
            max_kills,
            items,
            max_items,
            secrets,
            max_secrets,
            stime,
            partime,
            sp_state: 1,
            cnt_kills: -1,
            cnt_items: -1,
            cnt_secret: -1,
            cnt_time: -1,
            cnt_par: -1,
            cnt_pause: TICRATE,
            bcnt: 0,
            accelerate_stage: false,
        }
    }

    /// The kill/items/secret percents and the time/par seconds.
    pub fn counters(&self) -> (i32, i32, i32, i32, i32) {
        (
            self.cnt_kills,
            self.cnt_items,
            self.cnt_secret,
            self.cnt_time,
            self.cnt_par,
        )
    }

    pub fn sp_state(&self) -> u32 {
        self.sp_state
    }

    /// Vanilla `acceleratestage = 1`.
    pub fn accelerate(&mut self) {
        self.accelerate_stage = true;
    }

    /// Port of `WI_updateStats` (with `WI_Ticker`'s `bcnt++` folded
    /// in). Returns the events the shell must sound.
    pub fn tick(&mut self) -> Vec<WiEvent> {
        let mut events = Vec::new();
        self.bcnt += 1;
        if self.accelerate_stage && self.sp_state != 10 {
            // Vanilla acceleratestage handling: snap everything.
            self.snap_to_targets();
            events.push(WiEvent::Barexp);
            self.sp_state = 10;
            self.accelerate_stage = false;
            return events;
        }
        if self.accelerate_stage && self.sp_state == 10 {
            // State 10: sfx_sgcock and the advance.
            events.push(WiEvent::Advance);
            self.sp_state = 11;
            self.accelerate_stage = false;
            return events;
        }
        if self.sp_state == 2 {
            self.cnt_kills += 2;
            if self.bcnt & 3 == 0 {
                events.push(WiEvent::Pistol);
            }
            if self.cnt_kills >= self.kills * 100 / self.max_kills {
                self.cnt_kills = self.kills * 100 / self.max_kills;
                events.push(WiEvent::Barexp);
                self.sp_state = 3;
                self.cnt_pause = TICRATE;
            }
        } else if self.sp_state == 4 {
            self.cnt_items += 2;
            if self.bcnt & 3 == 0 {
                events.push(WiEvent::Pistol);
            }
            if self.cnt_items >= self.items * 100 / self.max_items {
                self.cnt_items = self.items * 100 / self.max_items;
                events.push(WiEvent::Barexp);
                self.sp_state = 5;
                self.cnt_pause = TICRATE;
            }
        } else if self.sp_state == 6 {
            self.cnt_secret += 2;
            if self.bcnt & 3 == 0 {
                events.push(WiEvent::Pistol);
            }
            if self.cnt_secret >= self.secrets * 100 / self.max_secrets {
                self.cnt_secret = self.secrets * 100 / self.max_secrets;
                events.push(WiEvent::Barexp);
                self.sp_state = 7;
                self.cnt_pause = TICRATE;
            }
        } else if self.sp_state == 8 {
            if self.bcnt & 3 == 0 {
                events.push(WiEvent::Pistol);
            }
            self.cnt_time += 3;
            if self.cnt_time >= self.stime / TICRATE {
                self.cnt_time = self.stime / TICRATE;
            }
            let time_clamped = self.cnt_time >= self.stime / TICRATE;
            if let Some(partime) = self.partime {
                self.cnt_par += 3;
                if self.cnt_par >= partime / TICRATE {
                    self.cnt_par = partime / TICRATE;
                    if time_clamped {
                        events.push(WiEvent::Barexp);
                        self.sp_state = 9;
                        self.cnt_pause = TICRATE;
                    }
                }
            } else if time_clamped {
                events.push(WiEvent::Barexp);
                self.sp_state = 9;
                self.cnt_pause = TICRATE;
            }
        } else if self.sp_state % 2 == 1 {
            self.cnt_pause -= 1;
            if self.cnt_pause == 0 {
                self.sp_state += 1;
                self.cnt_pause = TICRATE;
            }
        }
        events
    }

    fn snap_to_targets(&mut self) {
        self.cnt_kills = self.kills * 100 / self.max_kills;
        self.cnt_items = self.items * 100 / self.max_items;
        self.cnt_secret = self.secrets * 100 / self.max_secrets;
        self.cnt_time = self.stime / TICRATE;
        if let Some(partime) = self.partime {
            self.cnt_par = partime / TICRATE;
        }
    }
}

/// `SHOWNEXTLOCDELAY`.
pub const SHOWNEXTLOCDELAY: i32 = 4;

/// The post-stats states (`ShowNextLoc` → `NoState` → done).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriverState {
    ShowNextLoc,
    NoState,
}

/// A banner patch: id plus the fixture box (real `patch_t` widths come
/// from the WAD).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Banner {
    pub id: u8,
    pub width: i32,
    pub height: i64,
}

/// Port of the post-stats driver: `WI_initShowNextLoc` /
/// `WI_updateShowNextLoc` / `WI_initNoState` / `WI_updateNoState`.
/// `tick` returns true when the intermission finishes
/// (`G_WorldDone`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WiDriver {
    state: DriverState,
    cnt: i32,
    accelerate_stage: bool,
    pointer_on: bool,
}

impl WiDriver {
    /// Port of `WI_initShowNextLoc`.
    pub fn show_next_loc() -> WiDriver {
        WiDriver {
            state: DriverState::ShowNextLoc,
            cnt: SHOWNEXTLOCDELAY * TICRATE,
            accelerate_stage: false,
            pointer_on: true,
        }
    }

    /// Port of `WI_initNoState`.
    pub fn no_state() -> WiDriver {
        WiDriver {
            state: DriverState::NoState,
            cnt: 10,
            accelerate_stage: false,
            pointer_on: true,
        }
    }

    pub fn state(&self) -> DriverState {
        self.state
    }

    /// The remaining delay ticks.
    pub fn cnt(&self) -> i32 {
        self.cnt
    }

    /// `snl_pointeron` (pinned true in `WI_drawNoState`).
    pub fn pointer_on(&self) -> bool {
        self.pointer_on
    }

    /// Vanilla `acceleratestage = 1`.
    pub fn accelerate(&mut self) {
        self.accelerate_stage = true;
    }

    /// Advances the state machine; true when the world is done.
    pub fn tick(&mut self) -> bool {
        match self.state {
            DriverState::ShowNextLoc => {
                self.cnt -= 1;
                if self.cnt == 0 || self.accelerate_stage {
                    *self = WiDriver::no_state();
                } else {
                    self.pointer_on = self.cnt & 31 < 20;
                }
                false
            }
            DriverState::NoState => {
                self.cnt -= 1;
                self.cnt == 0
            }
        }
    }
}

/// Port of `WI_drawLF`: the finished level's name centered at
/// `WI_TITLEY`, "finished" below at `y += 5*height/4`.
pub fn draw_lf(frame: &mut Frame, name: &Banner, finished: Option<&Banner>) {
    let mut y = WI_TITLEY;
    let x = (WIDTH as i32 - name.width) / 2;
    draw_box(frame, name.id, x, y, name.width, name.height);
    y += ((5 * name.height) / 4) as i32;
    if let Some(finished) = finished {
        let x = (WIDTH as i32 - finished.width) / 2;
        draw_box(frame, finished.id, x, y, finished.width, finished.height);
    }
}

/// Port of `WI_drawEL`: "entering" centered at `WI_TITLEY`, then the
/// next level's name below at the same spacing.
pub fn draw_el(frame: &mut Frame, entering: &Banner, next: &Banner) {
    let mut y = WI_TITLEY;
    let x = (WIDTH as i32 - entering.width) / 2;
    draw_box(frame, entering.id, x, y, entering.width, entering.height);
    y += ((5 * next.height) / 4) as i32;
    let x = (WIDTH as i32 - next.width) / 2;
    draw_box(frame, next.id, x, y, next.width, next.height);
}

/// `WI_SPACINGY` from `wi_stuff.c`.
pub const WI_SPACINGY: i32 = 33;
/// `NG_STATSY`/`NG_SPACINGX`.
pub const NG_STATSY: i32 = 50;
pub const NG_SPACINGX: i32 = 64;

/// One row of the coop stats screen (`WI_drawNetgameStats`'s per-player
/// column values).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NgPlayer {
    /// The face patch id (`p[i]`).
    pub face: u8,
    /// The star overlay id, drawn over the face when `i == me`
    /// (`STFST01`); `None` for other players.
    pub star: Option<u8>,
    pub is_me: bool,
    pub kills: i32,
    pub items: i32,
    pub secrets: i32,
}

/// Port of `WI_drawNetgameStats`: labels right-aligned to
/// `NG_STATSX + n*NG_SPACINGX`, then one row per in-game player —
/// face (star overlay for `me`), percents at the column minus the
/// percent width, rows `WI_SPACINGY` apart. `NG_STATSX = 32 +
/// face_width/2 + 32*!dofrags`; the frags column arrives with its
/// slice.
pub fn draw_netgame_stats(
    frame: &mut Frame,
    font: &WiFont,
    labels: &SpLabels,
    face_width: i32,
    dofrags: bool,
    players: &[NgPlayer],
) {
    let ng_statsx = 32 + face_width / 2 + if dofrags { 0 } else { 32 };
    draw_box(
        frame,
        labels.kills,
        ng_statsx + NG_SPACINGX - labels.label_width,
        NG_STATSY,
        labels.label_width,
        labels.label_height,
    );
    draw_box(
        frame,
        labels.items,
        ng_statsx + 2 * NG_SPACINGX - labels.label_width,
        NG_STATSY,
        labels.label_width,
        labels.label_height,
    );
    draw_box(
        frame,
        labels.secret,
        ng_statsx + 3 * NG_SPACINGX - labels.label_width,
        NG_STATSY,
        labels.label_width,
        labels.label_height,
    );
    let mut y = NG_STATSY + labels.label_height as i32;
    for player in players {
        let mut x = ng_statsx;
        draw_box(frame, player.face, x - face_width, y, face_width, 7);
        if player.is_me
            && let Some(star) = player.star
        {
            draw_box(frame, star, x - face_width, y, face_width, 7);
        }
        x += NG_SPACINGX;
        draw_wi_percent(frame, font, x - 10, y + 10, player.kills);
        x += NG_SPACINGX;
        draw_wi_percent(frame, font, x - 10, y + 10, player.items);
        x += NG_SPACINGX;
        draw_wi_percent(frame, font, x - 10, y + 10, player.secrets);
        y += WI_SPACINGY;
    }
}

/// `DM_MATRIXX`/`DM_MATRIXY`/`DM_SPACINGX`/`DM_TOTALSX` and the label
/// slots from `wi_stuff.c`.
pub const DM_MATRIXX: i32 = 42;
pub const DM_MATRIXY: i32 = 68;
pub const DM_SPACINGX: i32 = 40;
pub const DM_TOTALSX: i32 = 269;
pub const DM_KILLERSX: i32 = 10;
pub const DM_KILLERSY: i32 = 100;
pub const DM_VICTIMSX: i32 = 5;
pub const DM_VICTIMSY: i32 = 50;

/// One row of the deathmatch matrix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DmPlayer {
    /// The face patch id (`p[i]`).
    pub face: u8,
    /// The star overlay for `me` (left column) — `STFST01`.
    pub star: Option<u8>,
    /// The bstar overlay for `me` (column head) — `STFSTAR`... the
    /// vanilla `bstar` (`STFST11`).
    pub bstar: Option<u8>,
    pub is_me: bool,
    /// `dm_frags[i][j]`: frags against each player, indexed by column.
    pub frags: Vec<i32>,
    /// `dm_totals[i]`.
    pub total: i32,
}

/// Port of `WI_drawDeathmatchStats`: the total/killers/victims labels,
/// column heads centered on `DM_MATRIXX + (i+1)*DM_SPACINGX` at
/// `DM_MATRIXY - WI_SPACINGY`, left faces centered on `DM_MATRIXX`,
/// and the frag counts (2 fixed digits each) at `y = DM_MATRIXY+10`
/// stepping `WI_SPACINGY`.
pub fn draw_deathmatch_stats(
    frame: &mut Frame,
    font: &WiFont,
    total: &Banner,
    killers: &Banner,
    victims: &Banner,
    face_width: i32,
    players: &[DmPlayer],
) {
    draw_box(
        frame,
        total.id,
        DM_TOTALSX - total.width / 2,
        DM_MATRIXY - WI_SPACINGY + 10,
        total.width,
        total.height,
    );
    draw_box(
        frame,
        killers.id,
        DM_KILLERSX,
        DM_KILLERSY,
        killers.width,
        killers.height,
    );
    draw_box(
        frame,
        victims.id,
        DM_VICTIMSX,
        DM_VICTIMSY,
        victims.width,
        victims.height,
    );
    let mut x = DM_MATRIXX + DM_SPACINGX;
    let mut y = DM_MATRIXY;
    for player in players {
        draw_box(
            frame,
            player.face,
            x - face_width / 2,
            DM_MATRIXY - WI_SPACINGY,
            face_width,
            7,
        );
        draw_box(
            frame,
            player.face,
            DM_MATRIXX - face_width / 2,
            y,
            face_width,
            7,
        );
        if player.is_me {
            if let Some(bstar) = player.bstar {
                draw_box(
                    frame,
                    bstar,
                    x - face_width / 2,
                    DM_MATRIXY - WI_SPACINGY,
                    face_width,
                    7,
                );
            }
            if let Some(star) = player.star {
                draw_box(frame, star, DM_MATRIXX - face_width / 2, y, face_width, 7);
            }
        }
        x += DM_SPACINGX;
        y += WI_SPACINGY;
    }
    let mut y = DM_MATRIXY + 10;
    for player in players {
        let mut x = DM_MATRIXX + DM_SPACINGX;
        for frag in &player.frags {
            draw_wi_num(frame, font, x + font.num_width, y, *frag, 2);
            x += DM_SPACINGX;
        }
        draw_wi_num(frame, font, DM_TOTALSX + font.num_width, y, player.total, 2);
        y += WI_SPACINGY;
    }
}

/// Draws a bounded patch box clipped to the frame.
fn draw_box(frame: &mut Frame, id: u8, x: i32, y: i32, w: i32, h: i64) {
    for dy in 0..h {
        let row = y as i64 + dy;
        if row < 0 || row >= HEIGHT as i64 || x < 0 || x >= WIDTH as i32 {
            continue;
        }
        let span = (w as i64).min(WIDTH as i64 - x as i64).max(0) as usize;
        frame.draw_span(row as usize, x as usize, id, span);
    }
}

/// Port of `WI_drawNum`: digits right-aligned ending at `x`, the digit
/// count computed from the value when `digits < 0`, the 1994 Easter
/// egg skipped, and the minus patch 8 wide for negatives. Returns the
/// final left edge.
pub fn draw_wi_num(
    frame: &mut Frame,
    font: &WiFont,
    mut x: i32,
    y: i32,
    n: i32,
    mut digits: i32,
) -> i32 {
    if digits < 0 {
        digits = if n == 0 {
            1
        } else {
            let mut temp = n;
            let mut count = 0;
            while temp != 0 {
                temp /= 10;
                count += 1;
            }
            count
        };
    }
    let neg = n < 0;
    let n = n.abs();
    if n == 1994 {
        return 0;
    }
    let mut n = n;
    while digits > 0 {
        digits -= 1;
        x -= font.num_width;
        draw_box(
            frame,
            font.num_base + (n % 10) as u8,
            x,
            y,
            font.num_width,
            font.num_height as i64,
        );
        n /= 10;
    }
    if neg {
        x -= 8;
        draw_box(frame, font.minus, x, y, 8, font.num_height as i64);
    }
    x
}

/// Port of `WI_drawPercent`: the percent patch at x, then the number
/// right-aligned at x. Negative percents draw nothing.
pub fn draw_wi_percent(frame: &mut Frame, font: &WiFont, x: i32, y: i32, p: i32) {
    if p < 0 {
        return;
    }
    draw_box(frame, font.percent, x, y, 10, font.num_height as i64);
    draw_wi_num(frame, font, x, y, p, -1);
}

/// Port of `WI_drawTime`: m:ss (or h:mm:ss) laid out leftward from x,
/// colons between groups, via the `div *= 60` loop. Negative times
/// skip; times beyond 61*59 draw the sucks patch ending at x.
pub fn draw_wi_time(frame: &mut Frame, font: &WiFont, mut x: i32, y: i32, t: i32) {
    if t < 0 {
        return;
    }
    if t <= 61 * 59 {
        let mut div = 1;
        loop {
            let n = (t / div) % 60;
            x = draw_wi_num(frame, font, x, y, n, 2) - 10;
            div *= 60;
            if div == 60 || t / div != 0 {
                draw_box(frame, font.colon, x, y, 10, font.num_height as i64);
            }
            if t / div == 0 {
                break;
            }
        }
    } else {
        draw_box(frame, font.sucks, x - 10, y, 10, font.num_height as i64);
    }
}

/// Port of the single-player `WI_drawStats` slot layout: KILLS/ITEMS/
/// SECRET labels at SP_STATSX with percents at the mirrored column,
/// lh = 3*num_height/2 apart; TIME at SP_TIMEX/SP_TIMEY with the value
/// ending at SCREENWIDTH/2 - SP_TIMEX; PAR beside it below episode 3.
/// (The background slam and animated states arrive with their slices.)
pub fn draw_sp_stats(frame: &mut Frame, font: &WiFont, labels: &SpLabels, stats: &WiStats) {
    let lh = (3 * font.num_height) / 2;
    draw_box(
        frame,
        labels.kills,
        SP_STATSX,
        SP_STATSY,
        labels.label_width,
        labels.label_height,
    );
    draw_wi_percent(
        frame,
        font,
        WIDTH as i32 - SP_STATSX,
        SP_STATSY,
        stats.kills,
    );
    draw_box(
        frame,
        labels.items,
        SP_STATSX,
        SP_STATSY + lh,
        labels.label_width,
        labels.label_height,
    );
    draw_wi_percent(
        frame,
        font,
        WIDTH as i32 - SP_STATSX,
        SP_STATSY + lh,
        stats.items,
    );
    draw_box(
        frame,
        labels.secret,
        SP_STATSX,
        SP_STATSY + 2 * lh,
        labels.label_width,
        labels.label_height,
    );
    draw_wi_percent(
        frame,
        font,
        WIDTH as i32 - SP_STATSX,
        SP_STATSY + 2 * lh,
        stats.secrets,
    );
    draw_box(
        frame,
        labels.timepatch,
        SP_TIMEX,
        SP_TIMEY,
        labels.label_width,
        labels.label_height,
    );
    draw_wi_time(
        frame,
        font,
        WIDTH as i32 / 2 - SP_TIMEX,
        SP_TIMEY,
        stats.time,
    );
    if stats.epsd < 3
        && let Some(par) = stats.par
    {
        draw_box(
            frame,
            labels.par,
            WIDTH as i32 / 2 + SP_TIMEX,
            SP_TIMEY,
            labels.label_width,
            labels.label_height,
        );
        draw_wi_time(frame, font, WIDTH as i32 - SP_TIMEX, SP_TIMEY, par);
    }
}
