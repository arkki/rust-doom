//! Behavioural tests for 16.16 fixed-point arithmetic.
//!
//! Public API only (docs/design/0001-implementation-plan.md, section 5).
//! Expected values were computed with the original C formulas compiled
//! directly (FixedMul / FixedDiv from Chocolate DOOM `m_fixed.c`), so these
//! tests pin C-exact behaviour, including truncation and wrap.

use doom_core::fixed::{FRACUNIT, Fixed};

#[test]
fn fracunit_is_one_whole_unit() {
    assert_eq!(FRACUNIT, 1 << 16);
}

#[test]
fn mul_matches_c_semantics() {
    assert_eq!(Fixed(2 * FRACUNIT) * Fixed(3 * FRACUNIT), Fixed(393_216));
    // 0.5 * 0.25 = 0.125
    assert_eq!(Fixed(32_768) * Fixed(16_384), Fixed(8_192));
    // -2.5 * 4.0 = -10.0
    assert_eq!(Fixed((-5) << 15) * Fixed(4 * FRACUNIT), Fixed(-655_360));
    // Truncation of the fraction only: 0.49999 * 0.49999 -> 0.24998...
    assert_eq!(Fixed(32_767) * Fixed(32_767), Fixed(16_383));
}

#[test]
fn mul_wraps_like_the_32_bit_original() {
    // INT_MAX * INT_MAX: the 64-bit product shifts right and truncates to
    // i32, producing -1.0 in fixed units.
    assert_eq!(Fixed(i32::MAX) * Fixed(i32::MAX), Fixed(-65_536));
    // INT_MIN * INT_MIN truncates to zero.
    assert_eq!(Fixed(i32::MIN) * Fixed(i32::MIN), Fixed(0));
}

#[test]
fn div_matches_c_semantics() {
    assert_eq!(
        Fixed(10 * FRACUNIT) / Fixed(2 * FRACUNIT),
        Fixed(5 * FRACUNIT)
    );
    // C integer division truncates toward zero: -7 / 2 = -3.5.
    assert_eq!(Fixed(-7 * FRACUNIT) / Fixed(2 * FRACUNIT), Fixed(-229_376));
    // 3.0 / 0.5 = 6.0 (border case stays in the normal path).
    assert_eq!(Fixed(3 * FRACUNIT) / Fixed(1 << 15), Fixed(6 * FRACUNIT));
}

#[test]
fn div_returns_extremes_on_overflow_like_the_original() {
    // |a| >> 14 >= |b| means the quotient cannot be represented.
    assert_eq!(Fixed(1 << 30) / Fixed(1 << 16), Fixed(i32::MAX));
    assert_eq!(Fixed(i32::MIN) / Fixed(1 << 16), Fixed(i32::MIN));
    // Signs differ on the overflow path: INT_MIN.
    assert_eq!(
        Fixed(1 << 30) / Fixed(0xFFFF_0000u32 as i32),
        Fixed(i32::MIN)
    );
}

#[test]
fn add_and_sub_wrap_explicitly() {
    assert_eq!(Fixed(i32::MAX) + Fixed(1), Fixed(i32::MIN));
    assert_eq!(Fixed(i32::MIN) - Fixed(1), Fixed(i32::MAX));
    assert_eq!(Fixed(5) + Fixed(7), Fixed(12));
}

#[test]
fn whole_units_convert() {
    assert_eq!(Fixed::from_whole(3), Fixed(3 * FRACUNIT));
    assert_eq!(Fixed::from_whole(-2), Fixed(-2 * FRACUNIT));
    assert_eq!(Fixed(3 * FRACUNIT + 1).whole(), 3); // truncates toward zero
}
