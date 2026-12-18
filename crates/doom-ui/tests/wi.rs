//! Behavioural tests for the intermission stats screen (wi_stuff port).
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! `WI_drawNum` right-aligns digits ending at x (computing the digit
//! count when `digits < 0`, skipping 1994), `WI_drawPercent` draws the
//! percent patch then the number (p < 0 draws nothing), `WI_drawTime`
//! lays out m:ss going leftward with the div loop, and `WI_drawStats`
//! places labels and values at the vanilla slots.

use doom_render::Frame;
use doom_ui::wi::{
    SpLabels, WiFont, WiStats, draw_sp_stats, draw_wi_num, draw_wi_percent, draw_wi_time,
};

fn font() -> WiFont {
    WiFont {
        num_base: 40,
        percent: 50,
        colon: 51,
        minus: 52,
        sucks: 53,
        num_width: 10,
        num_height: 16,
    }
}

fn digit(n: u8) -> u8 {
    40 + n
}

fn labels() -> SpLabels {
    SpLabels {
        kills: 60,
        items: 61,
        secret: 62,
        timepatch: 63,
        par: 64,
        label_width: 14,
        label_height: 7,
    }
}

#[test]
fn wi_num_right_aligns_computed_digits() {
    let mut frame = Frame::new();
    // 80 with digits<0: two digits ending at x=100: ones at 90..100,
    // tens at 80..90.
    let end = draw_wi_num(&mut frame, &font(), 100, 0, 80, -1);
    assert_eq!(end, 80, "the returned x is the left edge");
    assert_eq!(frame.pixel(95, 0), digit(0), "the ones digit");
    assert_eq!(frame.pixel(85, 0), digit(8), "the tens digit");
    assert_eq!(frame.pixel(75, 0), 0, "no leading zero");
}

#[test]
fn wi_num_fixed_digit_count_pads_with_zeroes() {
    let mut frame = Frame::new();
    // 5 with digits=2: "05" ending at 100.
    draw_wi_num(&mut frame, &font(), 100, 0, 5, 2);
    assert_eq!(frame.pixel(95, 0), digit(5));
    assert_eq!(frame.pixel(85, 0), digit(0), "the zero pad");
}

#[test]
fn wi_num_skips_1994_and_draws_minus() {
    // The 1994 Easter egg: nothing draws.
    let mut frame = Frame::new();
    draw_wi_num(&mut frame, &font(), 100, 0, 1994, -1);
    assert_eq!(frame.pixel(95, 0), 0, "1994 skips");
    // Negative: digits of |n| then the minus patch 8 wide.
    let mut frame = Frame::new();
    let end = draw_wi_num(&mut frame, &font(), 100, 0, -5, 1);
    assert_eq!(end, 82, "minus at 82..90");
    assert_eq!(frame.pixel(95, 0), digit(5));
    assert_eq!(frame.pixel(85, 0), font().minus, "the minus patch");
}

#[test]
fn wi_percent_draws_percent_then_digits_and_skips_negative() {
    let mut frame = Frame::new();
    draw_wi_percent(&mut frame, &font(), 270, 0, 80);
    // The percent patch at 270..280, digits ending at 270.
    assert_eq!(frame.pixel(275, 0), font().percent, "the percent patch");
    assert_eq!(frame.pixel(265, 0), digit(0), "the ones digit");
    assert_eq!(frame.pixel(255, 0), digit(8), "the tens digit");
    // p < 0: nothing at all.
    let mut frame = Frame::new();
    draw_wi_percent(&mut frame, &font(), 270, 0, -1);
    assert_eq!(frame.pixel(275, 0), 0, "negative percents skip");
}

#[test]
fn wi_time_lays_out_colons_leftward() {
    let mut frame = Frame::new();
    // 65 seconds = 01:05 ending at x=144.
    draw_wi_time(&mut frame, &font(), 144, 0, 65);
    assert_eq!(frame.pixel(139, 0), digit(5), "the seconds ones");
    assert_eq!(frame.pixel(129, 0), digit(0), "the seconds tens");
    assert_eq!(frame.pixel(120, 0), font().colon, "the colon");
    assert_eq!(frame.pixel(109, 0), digit(1), "the minutes ones");
    assert_eq!(frame.pixel(99, 0), digit(0), "the minutes tens");
    // 0 seconds: "00" then a colon — vanilla multiplies div by 60
    // *before* the colon check, so even t=0 gets one (bug-compatible).
    let mut frame = Frame::new();
    draw_wi_time(&mut frame, &font(), 144, 0, 0);
    assert_eq!(frame.pixel(139, 0), digit(0));
    assert_eq!(frame.pixel(120, 0), font().colon, "the first colon draws");
    assert_eq!(frame.pixel(89, 0), 0, "and no second group follows");
    // Over the 61*59 limit: the sucks patch ends at x.
    let mut frame = Frame::new();
    draw_wi_time(&mut frame, &font(), 144, 0, 61 * 59 + 1);
    assert_eq!(frame.pixel(140, 0), font().sucks, "sucks patch at x-4? no:");
    // (sucks box: 144-10 .. 144 given sucks_width default 10.)
}

#[test]
fn sp_stats_screen_uses_the_vanilla_slots() {
    let mut frame = Frame::new();
    let stats = WiStats {
        epsd: 1,
        kills: 80,
        items: 55,
        secrets: 40,
        time: 65,
        par: Some(30),
    };
    draw_sp_stats(&mut frame, &font(), &labels(), &stats);
    let lh = 24; // 3*num_height/2
    // Labels at SP_STATSX 50, SP_STATSY 50, and lh steps.
    assert_eq!(frame.pixel(50, 50), labels().kills, "KILLS label");
    assert_eq!(frame.pixel(50, 50 + lh), labels().items, "ITEMS label");
    assert_eq!(
        frame.pixel(50, 50 + 2 * lh),
        labels().secret,
        "SECRET label"
    );
    // Percents at SCREENWIDTH - SP_STATSX = 270.
    assert_eq!(frame.pixel(275, 50), font().percent, "kills percent");
    assert_eq!(frame.pixel(265, 50), digit(0), "kills ones");
    assert_eq!(frame.pixel(265, 50 + lh), digit(5), "items ones");
    assert_eq!(frame.pixel(265, 50 + 2 * lh), digit(0), "secret ones");
    // Time label at SP_TIMEX 16, SP_TIMEY 168; value ends at 144.
    assert_eq!(frame.pixel(16, 168), labels().timepatch, "TIME label");
    assert_eq!(frame.pixel(120, 168), font().colon, "the 01:05 colon");
    // Par: label at SCREENWIDTH/2 + SP_TIMEX = 176, value ends at 304.
    assert_eq!(frame.pixel(176, 168), labels().par, "PAR label");
    assert_eq!(frame.pixel(299, 168), digit(0), "par ones");
    assert_eq!(frame.pixel(289, 168), digit(3), "par tens");
}

#[test]
fn sp_stats_omits_par_from_episode_three_on() {
    let mut frame = Frame::new();
    let stats = WiStats {
        epsd: 3,
        kills: 80,
        items: 55,
        secrets: 40,
        time: 65,
        par: Some(30),
    };
    draw_sp_stats(&mut frame, &font(), &labels(), &stats);
    assert_eq!(frame.pixel(176, 168), 0, "no PAR label at epsd 3");
    assert_eq!(frame.pixel(299, 168), 0, "no par value");
}

use doom_core::tables::TICRATE;
use doom_ui::wi::{StatsCounter, WiEvent};

fn counter() -> StatsCounter {
    // 6/8 kills → 75, 3/5 items → 60, 1/2 secrets → 50, 105 secs time
    // (3s), 65 secs par.
    StatsCounter::init(6, 8, 3, 5, 1, 2, 105, Some(65))
}

#[test]
fn counting_starts_after_a_one_second_pause() {
    let mut counter = counter();
    assert_eq!(counter.sp_state(), 1, "the initial pause state");
    assert_eq!(counter.counters().0, -1, "counters draw nothing while -1");
    for _ in 0..TICRATE {
        counter.tick();
    }
    assert_eq!(counter.sp_state(), 2, "kills counting begins");
    assert_eq!(counter.counters().0, -1, "still -1 at the pause boundary");
    counter.tick();
    assert_eq!(counter.counters().0, 1, "+2 on the first counting tick");
}

#[test]
fn kills_count_up_to_the_target_then_pause() {
    let mut counter = counter();
    for _ in 0..TICRATE {
        counter.tick();
    }
    // Target 75: 37 ticks of +2 reach 73, then the 38th clamps.
    for tick in 0..40 {
        counter.tick();
        if counter.sp_state() == 3 {
            assert_eq!(counter.counters().0, 75, "clamped to the target");
            assert!(tick < 39);
            break;
        }
    }
    // The pause state runs TICRATE ticks, then items counting begins
    // (the +2 lands on the next tick, like kills).
    for _ in 0..TICRATE {
        counter.tick();
    }
    assert_eq!(counter.sp_state(), 4, "items counting begins");
    assert_eq!(counter.counters().1, -1);
    counter.tick();
    assert_eq!(counter.counters().1, 1);
}

#[test]
fn pistol_beats_every_fourth_tick_and_barexp_on_stage_done() {
    let mut counter = counter();
    for _ in 0..TICRATE {
        counter.tick();
    }
    // Tick 1 (bcnt TICRATE+1 = 36): 36&3 == 0 → pistol.
    assert_eq!(counter.tick(), vec![WiEvent::Pistol], "36&3==0");
    // Tick 2 (bcnt 37): no sound.
    assert!(counter.tick().is_empty());
    // Jump to the clamp: accelerate snaps and fires barexp.
    counter.accelerate();
    let events = counter.tick();
    assert_eq!(*events.last().expect("barexp"), WiEvent::Barexp);
    assert_eq!(counter.sp_state(), 10);
    assert_eq!(
        counter.counters(),
        (75, 60, 50, 3, 1),
        "all snapped (par = 65/35)"
    );
}

#[test]
fn time_and_par_count_by_three_and_clamp() {
    let mut counter = counter();
    // Pause(1s) → kills(38) → pause(1s) → items(30) → pause → secrets(25)
    // → pause → time/par: 3s → one +3 tick; par 65/35 = 1s → one tick.
    loop {
        counter.tick();
        if counter.sp_state() == 10 {
            break;
        }
        assert!(counter.sp_state() < 10, "reached 10 without help");
    }
    assert_eq!(
        counter.counters(),
        (75, 60, 50, 3, 1),
        "time clamps at its target, par at its own"
    );
}

#[test]
fn advance_fires_from_state_ten() {
    let mut counter = counter();
    counter.accelerate();
    counter.tick();
    counter.accelerate();
    assert_eq!(counter.tick(), vec![WiEvent::Advance], "sgcock/advance");
}

use doom_ui::wi::{Banner, WiDriver, draw_el, draw_lf};

#[test]
fn show_next_loc_blinks_the_pointer_then_goes_no_state() {
    let mut driver = WiDriver::show_next_loc();
    assert_eq!(driver.cnt(), 4 * TICRATE, "SHOWNEXTLOCDELAY");
    // The vanilla pointer blink: on while (cnt & 31) < 20.
    assert!(driver.pointer_on(), "140 & 31 = 12 < 20");
    // 20 ticks later cnt = 120: 120 & 31 = 24 → off.
    for _ in 0..20 {
        driver.tick();
    }
    assert!(!driver.pointer_on(), "120 & 31 = 24 ≥ 20");
    // The delay has 140 ticks total: 120 more reach the NoState
    // transition (cnt zeroed by the 140th delay tick overall).
    for _ in 0..119 {
        assert!(!driver.tick(), "not done yet");
    }
    // The 140th delay tick transitions to NoState with cnt 10.
    assert!(!driver.tick());
    assert_eq!(driver.state(), doom_ui::wi::DriverState::NoState);
    assert_eq!(driver.cnt(), 10);
    // Ten more ticks finish the intermission; the last returns true.
    for _ in 0..9 {
        assert!(!driver.tick());
    }
    assert!(driver.tick(), "G_WorldDone fires");
}

#[test]
fn accelerate_skips_straight_to_no_state() {
    let mut driver = WiDriver::show_next_loc();
    driver.accelerate();
    driver.tick();
    assert_eq!(driver.state(), doom_ui::wi::DriverState::NoState);
    assert!(driver.pointer_on(), "WI_drawNoState pins it on");
    driver.accelerate();
    driver.tick();
    assert_eq!(
        driver.state(),
        doom_ui::wi::DriverState::NoState,
        "no-state ignores accelerate"
    );
}

#[test]
fn banners_center_with_the_vanilla_vertical_spacing() {
    let mut frame = Frame::new();
    let name = Banner {
        id: 70,
        width: 100,
        height: 7,
    };
    let finished = Banner {
        id: 71,
        width: 80,
        height: 7,
    };
    draw_lf(&mut frame, &name, Some(&finished));
    // The name centers: (320-100)/2 = 110.
    assert_eq!(frame.pixel(110, 2), 70, "the level name left edge");
    assert_eq!(frame.pixel(209, 2), 70, "the right edge");
    // "finished" at y = 2 + 5*7/4 = 10, centered at (320-80)/2 = 120.
    assert_eq!(frame.pixel(120, 10), 71, "finished below the name");
    assert_eq!(frame.pixel(199, 10), 71);
    assert_eq!(frame.pixel(119, 10), 0, "the gap before it");
}

#[test]
fn entering_banner_shows_the_next_level() {
    let mut frame = Frame::new();
    let entering = Banner {
        id: 72,
        width: 60,
        height: 7,
    };
    let next = Banner {
        id: 73,
        width: 100,
        height: 7,
    };
    draw_el(&mut frame, &entering, &next);
    // "entering" first at WI_TITLEY 2, then the next level at
    // y = 2 + 5*7/4 = 10, both centered.
    assert_eq!(frame.pixel(130, 2), 72, "entering centered");
    assert_eq!(frame.pixel(110, 10), 73, "the next level name");
    assert_eq!(frame.pixel(110, 2), 0, "entering is narrower");
}

use doom_ui::wi::{NgPlayer, draw_netgame_stats};

fn coop_players() -> Vec<NgPlayer> {
    vec![
        NgPlayer {
            face: 80,
            star: Some(81),
            is_me: true,
            kills: 80,
            items: 60,
            secrets: 50,
        },
        NgPlayer {
            face: 82,
            star: None,
            is_me: false,
            kills: 40,
            items: 20,
            secrets: 0,
        },
    ]
}

#[test]
fn coop_rows_show_face_then_percent_columns() {
    let mut frame = Frame::new();
    // dofrags false, face width 10: NG_STATSX = 32 + 5 + 32 = 69.
    draw_netgame_stats(&mut frame, &font(), &labels(), 10, false, &coop_players());
    // Labels right-aligned to NG_STATSX + n*NG_SPACINGX (64 apart).
    assert_eq!(frame.pixel(69 + 64 - 14, 50), labels().kills);
    assert_eq!(frame.pixel(69 + 128 - 14, 50), labels().items);
    assert_eq!(frame.pixel(69 + 192 - 14, 50), labels().secret);
    // Row 0 at NG_STATSY + label height = 57: the star overlays the
    // face box (drawn after, i == me).
    assert_eq!(frame.pixel(60, 57), 81, "the star over the face");
    // Percent column 1 (NG_STATSX + 64 = 133): patch at 123..133,
    // digits ending at 123.
    assert_eq!(frame.pixel(128, 67), font().percent, "kills percent");
    assert_eq!(frame.pixel(118, 67), digit(0), "kills ones");
    assert_eq!(frame.pixel(108, 67), digit(8), "kills tens");
    // Column 2 (items, NG_STATSX + 2*64 = 197): patch at 187..197,
    // digits ending at 187.
    assert_eq!(frame.pixel(192, 67), font().percent);
    assert_eq!(frame.pixel(182, 67), digit(0));
    // Row 1 at y + WI_SPACINGY 33 = 90: the plain face, no star.
    assert_eq!(frame.pixel(60, 90), 82, "the second face");
    assert_eq!(frame.pixel(118, 100), digit(0), "kills 40 ones");
    assert_eq!(frame.pixel(108, 100), digit(4), "kills 40 tens");
}

use doom_ui::wi::{DmPlayer, draw_deathmatch_stats};

fn dm_players() -> Vec<DmPlayer> {
    vec![
        DmPlayer {
            face: 90,
            star: Some(91),
            bstar: Some(92),
            is_me: true,
            frags: vec![5, 3],
            total: 8,
        },
        DmPlayer {
            face: 93,
            star: None,
            bstar: None,
            is_me: false,
            frags: vec![-2, -1],
            total: -3,
        },
    ]
}

#[test]
fn deathmatch_matrix_draws_heads_and_counts() {
    let mut frame = Frame::new();
    let total = Banner {
        id: 94,
        width: 20,
        height: 7,
    };
    let killers = Banner {
        id: 95,
        width: 20,
        height: 7,
    };
    let victims = Banner {
        id: 96,
        width: 20,
        height: 7,
    };
    draw_deathmatch_stats(
        &mut frame,
        &font(),
        &total,
        &killers,
        &victims,
        10,
        &dm_players(),
    );
    // "total" centered on DM_TOTALSX 269 at y = 68-33+10 = 45.
    assert_eq!(frame.pixel(259, 45), 94, "the total label");
    // "killers" at (10,100), "victims" at (5,50).
    assert_eq!(frame.pixel(10, 100), 95);
    assert_eq!(frame.pixel(5, 50), 96);
    // Column heads centered on 42+40*(i+1), row DM_MATRIXY-33 = 35;
    // me gets the bstar overlay.
    assert_eq!(frame.pixel(77, 35), 92, "the bstar over face 0");
    assert_eq!(frame.pixel(117, 35), 93, "face 1 plain");
    // Left faces centered on DM_MATRIXX 42; me gets the star.
    assert_eq!(frame.pixel(37, 68), 91, "the star over face 0");
    assert_eq!(frame.pixel(37, 101), 93, "row 1 face");
    // Frag counts at y = 78: frags[0][0]=5 right-aligned 2 digits
    // ending at 42+40+10 = 92; frags[0][1]=3 ending at 132.
    assert_eq!(frame.pixel(87, 78), digit(5), "frags 00");
    assert_eq!(frame.pixel(127, 78), digit(3), "frags 01");
    // The row total at DM_TOTALSX+10 = 279 (digits end there).
    assert_eq!(frame.pixel(274, 78), digit(8), "total 8");
    // Row 1: frags[1][0] = -2: digits 02 then minus at x-8 = 64.
    assert_eq!(frame.pixel(87, 111), digit(2), "neg frags ones");
    assert_eq!(frame.pixel(65, 111), font().minus, "the minus patch");
    assert_eq!(frame.pixel(274, 111), digit(3), "total -3 ones");
}
