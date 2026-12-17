//! Behavioural tests for the trigonometry lookup tables.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! Sampled values are taken verbatim from the Chocolate DOOM `tables.c`
//! arrays, which the WAD geometry was built against.

use doom_core::tables::{ANG45, ANG90, Angle, angle_to_fine, finecosine, finesine, finetangent};
use std::ops::Add;

#[test]
fn finesine_matches_reference_samples() {
    assert_eq!(finesine().len(), 10240);
    assert_eq!(finesine()[0], 25);
    assert_eq!(finesine()[1], 75);
    assert_eq!(finesine()[2], 125);
    assert_eq!(finesine()[1023], 46_323);
    assert_eq!(finesine()[2047], 65_535); // sine peaks just under 1.0
    assert_eq!(finesine()[2048], 65_535);
    assert_eq!(finesine()[2559], 60_556);
    assert_eq!(finesine()[4095], 25); // sine of 180 degrees
    assert_eq!(finesine()[5118], -46_287);
    assert_eq!(finesine()[5119], -46_323);
    assert_eq!(finesine()[10239], 65_535);
}

#[test]
fn finecosine_is_finesine_quarter_turn_earlier() {
    // finecosine[i] == finesine[i + FINEANGLES/4]
    assert_eq!(finecosine()[0], finesine()[2048]);
    assert_eq!(finecosine()[1024], finesine()[3072]);
}

#[test]
fn finetangent_matches_reference_samples() {
    assert_eq!(finetangent().len(), 4096);
    assert_eq!(finetangent()[0], -170_910_304);
    assert_eq!(finetangent()[1], -56_965_752);
    assert_eq!(finetangent()[2], -34_178_904);
    assert_eq!(finetangent()[2047], -25);
    assert_eq!(finetangent()[2048], 25);
    assert_eq!(finetangent()[4095], 170_910_304);
}

#[test]
fn angle_to_fine_uses_the_reference_shift() {
    // ANGLETOFINESHIFT is 19: angle >> 19 indexes the fine tables.
    // ANG90 = 0x40000000 >> 19 = 2048 = quarter turn in fine units.
    assert_eq!(angle_to_fine(ANG90), 2048);
    assert_eq!(angle_to_fine(ANG45), 1024);
    assert_eq!(angle_to_fine(Angle(0)), 0);
}

#[test]
fn angles_wrap_at_a_full_turn() {
    let mut full_turn = ANG45;
    for _ in 0..7 {
        full_turn = full_turn.add(ANG45);
    }
    assert_eq!(full_turn, Angle(0)); // 8 * 45 degrees == one full turn
}

#[test]
fn sine_of_quarter_turn_is_one() {
    // The sine table peaks at exactly FRACUNIT - 1 at the quarter turn,
    // exactly as the original table.
    assert_eq!(finesine()[angle_to_fine(ANG90)], 65_535);
}
