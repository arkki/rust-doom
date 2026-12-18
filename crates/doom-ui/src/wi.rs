//! The intermission stats screen: `wi_stuff.c`'s `WI_drawNum`,
//! `WI_drawPercent`, `WI_drawTime` and the single-player `WI_drawStats`
//! slot layout. Patches are ids the caller resolves (the fixture skin
//! band; real WAD lumps resolve through the same structure).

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
