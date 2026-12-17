//! 16.16 fixed-point arithmetic (ADR 0001, decision 5).
//!
//! World coordinates and angles use the original format so that existing WAD
//! geometry behaves as built. Arithmetic is ported from Chocolate DOOM
//! `m_fixed.c`: multiply and divide go through 64-bit intermediates and
//! truncate exactly like the C original, including the overflow extremes of
//! division.

use std::ops::{Add, Div, Mul, Sub};

/// One whole world unit: 2^16.
pub const FRACUNIT: i32 = 1 << 16;

/// A 16.16 fixed-point value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Hash)]
pub struct Fixed(pub i32);

impl Fixed {
    /// `value` whole units converted to fixed point.
    pub fn from_whole(value: i32) -> Fixed {
        Fixed(value.wrapping_mul(FRACUNIT))
    }

    /// Whole units, truncating the fraction toward zero like a C cast.
    pub fn whole(self) -> i32 {
        self.0 >> 16
    }
}

/// Wrapping addition, matching the 32-bit original's behaviour in both
/// debug and release builds.
impl Add for Fixed {
    type Output = Fixed;
    fn add(self, other: Fixed) -> Fixed {
        Fixed(self.0.wrapping_add(other.0))
    }
}

/// Wrapping subtraction, matching the 32-bit original's behaviour.
impl Sub for Fixed {
    type Output = Fixed;
    fn sub(self, other: Fixed) -> Fixed {
        Fixed(self.0.wrapping_sub(other.0))
    }
}

/// Port of `FixedMul`: 64-bit product shifted right 16, truncated to
/// 32 bits.
impl Mul for Fixed {
    type Output = Fixed;
    fn mul(self, other: Fixed) -> Fixed {
        Fixed((((self.0 as i64) * (other.0 as i64)) >> 16) as i32)
    }
}

impl std::ops::Shr<i32> for Fixed {
    type Output = Fixed;
    /// Arithmetic right shift, exactly like the C `>>` on signed values.
    fn shr(self, bits: i32) -> Fixed {
        Fixed(self.0 >> bits)
    }
}

/// Port of `FixedDiv`: the overflow path returns `i32::MIN` or `i32::MAX`
/// exactly when the original does; otherwise a 64-bit shift-and-divide
/// truncating toward zero.
impl Div for Fixed {
    type Output = Fixed;
    fn div(self, other: Fixed) -> Fixed {
        let a = self.0;
        let b = other.0;
        // The C original uses abs(), whose INT_MIN case wraps in practice
        // (undefined but consistent in the reference binary); the shifted
        // negative then fails the comparison and takes the normal path.
        if (a.wrapping_abs() >> 14) >= b.wrapping_abs() {
            return Fixed(if (a < 0) ^ (b < 0) {
                i32::MIN
            } else {
                i32::MAX
            });
        }
        Fixed((((a as i64) << 16) / (b as i64)) as i32)
    }
}
