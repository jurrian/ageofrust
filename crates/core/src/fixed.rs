//! Fixed-point numbers for all simulation quantities.

use std::fmt;
use std::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Neg, Sub, SubAssign};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// A signed fixed-point number with 16 fractional bits (Q47.16), stored in an `i64`.
///
/// Used for every simulation quantity (positions, speeds, hit points, timers)
/// because integer arithmetic gives identical results on every platform.
/// Multiplication and division round toward negative infinity.
/// Any overflow or division by zero panics.
///
/// In data files it is written as a plain number (`0.8`), read exactly and rounded down.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Fixed(i64);

impl Fixed {
    /// Number of fractional bits.
    pub const FRAC_BITS: u32 = 16;
    /// Zero.
    pub const ZERO: Fixed = Fixed(0);
    /// One.
    pub const ONE: Fixed = Fixed(1 << Self::FRAC_BITS);

    /// Creates a number from its raw representation (`value * 2^16`).
    pub const fn from_raw(raw: i64) -> Fixed {
        Fixed(raw)
    }

    /// Returns the raw representation (`value * 2^16`).
    pub const fn raw(self) -> i64 {
        self.0
    }

    /// Creates a number from an integer.
    pub const fn from_int(v: i32) -> Fixed {
        Fixed((v as i64) << Self::FRAC_BITS)
    }

    /// Creates `num / den`, rounded toward negative infinity.
    ///
    /// # Panics
    /// If `den` is zero or the result overflows.
    pub fn from_ratio(num: i64, den: i64) -> Fixed {
        let scaled = i128::from(num) << Self::FRAC_BITS;
        Fixed::from_wide(floor_div(scaled, i128::from(den)))
    }

    /// Converts to `f32` for presentation only; never feed the result back into the simulation.
    #[allow(
        clippy::float_arithmetic,
        clippy::cast_precision_loss,
        reason = "the one conversion to floats, for presentation"
    )]
    pub fn to_f32(self) -> f32 {
        (self.0 as f64 / f64::from(1u32 << Self::FRAC_BITS)) as f32
    }

    /// Square root, rounded down.
    ///
    /// # Panics
    /// If the number is negative.
    pub fn sqrt(self) -> Fixed {
        assert!(self.0 >= 0, "square root of negative number {self}");
        // sqrt(raw / 2^16) * 2^16 == sqrt(raw * 2^16)
        let root = ((self.0 as u128) << Self::FRAC_BITS).isqrt();
        Fixed::from_wide(root as i128)
    }

    /// Converts an IEEE 754 double, given as its bits, exactly and rounded down.
    ///
    /// Integer-only, so the result is identical on every platform.
    ///
    /// # Panics
    /// If the value is not finite or does not fit.
    pub fn from_f64_bits(bits: u64) -> Fixed {
        Fixed::try_from_f64_bits(bits).expect("f64 value does not fit Fixed")
    }

    fn try_from_f64_bits(bits: u64) -> Option<Fixed> {
        let negative = bits >> 63 == 1;
        let exp = i32::try_from((bits >> 52) & 0x7ff).ok()?;
        let frac = bits & ((1 << 52) - 1);
        if exp == 0x7ff {
            return None;
        }

        // value = mantissa * 2^(exp - 1075), so raw = mantissa * 2^(exp - 1075 + 16).
        let (mantissa, shift) = if exp == 0 {
            (frac, -1074 + 16)
        } else {
            (frac | (1 << 52), exp - 1075 + 16)
        };
        let mantissa = i128::from(mantissa);
        let raw = if shift >= 0 {
            let magnitude = mantissa.checked_shl(u32::try_from(shift).ok()?)?;
            if magnitude >> shift != mantissa {
                return None;
            }
            if negative { -magnitude } else { magnitude }
        } else {
            let k = shift.unsigned_abs();
            let floor = if k >= 127 { 0 } else { mantissa >> k };
            let exact = mantissa == 0 || (k < 127 && floor << k == mantissa);
            match (negative, exact) {
                (false, _) => floor,
                (true, true) => -floor,
                (true, false) => -floor - 1,
            }
        };
        i64::try_from(raw).ok().map(Fixed)
    }

    fn from_wide(v: i128) -> Fixed {
        Fixed(i64::try_from(v).expect("Fixed overflow"))
    }
}

/// Integer division rounding toward negative infinity.
fn floor_div(num: i128, den: i128) -> i128 {
    let q = num / den;
    if (num % den != 0) && ((num < 0) != (den < 0)) {
        q - 1
    } else {
        q
    }
}

impl Add for Fixed {
    type Output = Fixed;

    fn add(self, rhs: Fixed) -> Fixed {
        Fixed(self.0.checked_add(rhs.0).expect("Fixed overflow"))
    }
}

impl Sub for Fixed {
    type Output = Fixed;

    fn sub(self, rhs: Fixed) -> Fixed {
        Fixed(self.0.checked_sub(rhs.0).expect("Fixed overflow"))
    }
}

impl Neg for Fixed {
    type Output = Fixed;

    fn neg(self) -> Fixed {
        Fixed(self.0.checked_neg().expect("Fixed overflow"))
    }
}

impl Mul for Fixed {
    type Output = Fixed;

    fn mul(self, rhs: Fixed) -> Fixed {
        // An arithmetic right shift rounds toward negative infinity.
        Fixed::from_wide((i128::from(self.0) * i128::from(rhs.0)) >> Fixed::FRAC_BITS)
    }
}

impl Div for Fixed {
    type Output = Fixed;

    fn div(self, rhs: Fixed) -> Fixed {
        assert!(rhs.0 != 0, "Fixed division by zero");
        Fixed::from_wide(floor_div(
            i128::from(self.0) << Fixed::FRAC_BITS,
            i128::from(rhs.0),
        ))
    }
}

impl AddAssign for Fixed {
    fn add_assign(&mut self, rhs: Fixed) {
        *self = *self + rhs;
    }
}

impl SubAssign for Fixed {
    fn sub_assign(&mut self, rhs: Fixed) {
        *self = *self - rhs;
    }
}

impl MulAssign for Fixed {
    fn mul_assign(&mut self, rhs: Fixed) {
        *self = *self * rhs;
    }
}

impl DivAssign for Fixed {
    fn div_assign(&mut self, rhs: Fixed) {
        *self = *self / rhs;
    }
}

impl Serialize for Fixed {
    #[allow(
        clippy::float_arithmetic,
        clippy::cast_precision_loss,
        reason = "exact: the value fits the f64 mantissa and the divisor is a power of two"
    )]
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.0.unsigned_abs() >= 1 << 53 {
            return Err(serde::ser::Error::custom(format!(
                "{self} cannot be written exactly"
            )));
        }
        s.serialize_f64(self.0 as f64 / f64::from(1u32 << Self::FRAC_BITS))
    }
}

impl<'de> Deserialize<'de> for Fixed {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Fixed, D::Error> {
        struct Visitor;

        impl de::Visitor<'_> for Visitor {
            type Value = Fixed;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a number")
            }

            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Fixed, E> {
                v.checked_mul(1 << Fixed::FRAC_BITS)
                    .map(Fixed)
                    .ok_or_else(|| E::custom(format!("{v} is out of range")))
            }

            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Fixed, E> {
                let v = i64::try_from(v).map_err(|_| E::custom(format!("{v} is out of range")))?;
                self.visit_i64(v)
            }

            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Fixed, E> {
                Fixed::try_from_f64_bits(v.to_bits())
                    .ok_or_else(|| E::custom(format!("{v} is out of range")))
            }
        }

        d.deserialize_any(Visitor)
    }
}

impl fmt::Display for Fixed {
    /// Exact decimal value, e.g. `-1.25`; for logs and debugging.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let raw = i128::from(self.0);
        let sign = if raw < 0 { "-" } else { "" };
        let abs = raw.abs();
        let int = abs >> Self::FRAC_BITS;
        let mut frac = abs & ((1 << Self::FRAC_BITS) - 1);
        write!(f, "{sign}{int}")?;
        if frac != 0 {
            f.write_str(".")?;
            // Every binary fraction has a finite decimal expansion.
            while frac != 0 {
                frac *= 10;
                write!(f, "{}", frac >> Self::FRAC_BITS)?;
                frac &= (1 << Self::FRAC_BITS) - 1;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Fixed;

    #[test]
    fn from_int_shifts_by_frac_bits() {
        assert_eq!(Fixed::from_int(3).raw(), 3 << 16);
        assert_eq!(Fixed::from_int(-2).raw(), -2 << 16);
    }

    #[test]
    fn from_ratio_rounds_toward_negative_infinity() {
        assert_eq!(Fixed::from_ratio(1, 3).raw(), 21845);
        assert_eq!(Fixed::from_ratio(-1, 3).raw(), -21846);
        assert_eq!(Fixed::from_ratio(1, -3).raw(), -21846);
    }

    #[test]
    #[should_panic]
    fn from_ratio_by_zero_panics() {
        Fixed::from_ratio(1, 0);
    }

    #[test]
    fn mul_is_exact_when_representable() {
        assert_eq!(
            Fixed::from_ratio(3, 2) * Fixed::from_ratio(1, 2),
            Fixed::from_ratio(3, 4)
        );
        assert_eq!(
            Fixed::from_ratio(-3, 2) * Fixed::from_ratio(1, 2),
            Fixed::from_ratio(-3, 4)
        );
    }

    #[test]
    fn mul_rounds_toward_negative_infinity() {
        assert_eq!((Fixed::from_raw(1) * Fixed::from_raw(1)).raw(), 0);
        assert_eq!((Fixed::from_raw(-1) * Fixed::from_raw(1)).raw(), -1);
    }

    #[test]
    fn div_rounds_toward_negative_infinity() {
        assert_eq!(
            Fixed::from_int(1) / Fixed::from_int(3),
            Fixed::from_ratio(1, 3)
        );
        assert_eq!(
            Fixed::from_int(-1) / Fixed::from_int(3),
            Fixed::from_ratio(-1, 3)
        );
    }

    #[test]
    fn add_sub_neg() {
        let a = Fixed::from_ratio(5, 4);
        let b = Fixed::from_ratio(1, 4);
        assert_eq!(a + b, Fixed::from_ratio(3, 2));
        assert_eq!(a - b, Fixed::ONE);
        assert_eq!(-a, Fixed::from_ratio(-5, 4));
        let mut c = a;
        c += b;
        c -= b;
        c *= Fixed::from_int(2);
        c /= Fixed::from_int(5);
        assert_eq!(c, Fixed::from_ratio(1, 2));
    }

    #[test]
    #[should_panic(expected = "Fixed overflow")]
    fn add_overflow_panics() {
        let _ = Fixed::from_raw(i64::MAX) + Fixed::from_raw(1);
    }

    #[test]
    #[should_panic(expected = "Fixed overflow")]
    fn sub_overflow_panics() {
        let _ = Fixed::from_raw(i64::MIN) - Fixed::from_raw(1);
    }

    #[test]
    #[should_panic(expected = "Fixed overflow")]
    fn neg_overflow_panics() {
        let _ = -Fixed::from_raw(i64::MIN);
    }

    #[test]
    #[should_panic(expected = "Fixed overflow")]
    fn mul_overflow_panics() {
        let _ = Fixed::from_raw(i64::MAX) * Fixed::from_int(2);
    }

    #[test]
    #[should_panic(expected = "Fixed overflow")]
    fn div_overflow_panics() {
        let _ = Fixed::from_raw(i64::MIN) / Fixed::from_int(-1);
    }

    #[test]
    #[should_panic]
    fn div_by_zero_panics() {
        let _ = Fixed::ONE / Fixed::ZERO;
    }

    #[test]
    fn sqrt_rounds_down() {
        assert_eq!(Fixed::from_int(4).sqrt(), Fixed::from_int(2));
        assert_eq!(Fixed::from_int(2).sqrt().raw(), 92681);
        assert_eq!(Fixed::ZERO.sqrt(), Fixed::ZERO);
        assert_eq!(Fixed::from_ratio(1, 4).sqrt(), Fixed::from_ratio(1, 2));
    }

    #[test]
    #[should_panic(expected = "negative")]
    fn sqrt_of_negative_panics() {
        Fixed::from_int(-1).sqrt();
    }

    #[test]
    fn to_f32_for_presentation() {
        assert_eq!(Fixed::from_ratio(5, 4).to_f32(), 1.25);
        assert_eq!(Fixed::from_ratio(-1, 2).to_f32(), -0.5);
    }

    #[test]
    fn display_shows_decimal_value() {
        assert_eq!(Fixed::from_ratio(-5, 4).to_string(), "-1.25");
    }

    #[test]
    fn ron_reads_plain_numbers_rounding_down() {
        assert_eq!(ron::from_str::<Fixed>("0.8").unwrap().raw(), 52428);
        assert_eq!(ron::from_str::<Fixed>("-0.8").unwrap().raw(), -52429);
        assert_eq!(ron::from_str::<Fixed>("3").unwrap(), Fixed::from_int(3));
        assert_eq!(ron::from_str::<Fixed>("-3").unwrap(), Fixed::from_int(-3));
        assert_eq!(
            ron::from_str::<Fixed>("1.25").unwrap(),
            Fixed::from_ratio(5, 4)
        );
        assert_eq!(ron::from_str::<Fixed>("1e-300").unwrap(), Fixed::ZERO);
        assert_eq!(
            ron::from_str::<Fixed>("-1e-300").unwrap(),
            Fixed::from_raw(-1)
        );
    }

    #[test]
    fn ron_rejects_out_of_range_numbers() {
        assert!(ron::from_str::<Fixed>("1e300").is_err());
        assert!(ron::from_str::<Fixed>("inf").is_err());
    }

    #[test]
    fn ron_writes_exact_values() {
        assert_eq!(ron::to_string(&Fixed::from_ratio(5, 4)).unwrap(), "1.25");
        for raw in [1, -1, 52428, -52429, 1 << 40] {
            let f = Fixed::from_raw(raw);
            assert_eq!(
                ron::from_str::<Fixed>(&ron::to_string(&f).unwrap()).unwrap(),
                f
            );
        }
    }

    #[test]
    fn f64_bits_decoding() {
        assert_eq!(
            Fixed::from_f64_bits(0.5f64.to_bits()),
            Fixed::from_ratio(1, 2)
        );
        assert_eq!(Fixed::from_f64_bits((-0.0f64).to_bits()), Fixed::ZERO);
        assert_eq!(
            Fixed::from_f64_bits(1024.0f64.to_bits()),
            Fixed::from_int(1024)
        );
    }
}
