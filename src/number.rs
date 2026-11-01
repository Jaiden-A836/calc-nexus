//! Exact decimal parsing and rational formatting.

use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};

/// Parses a plain decimal such as `12`, `0.125` or `.5` exactly.
pub fn parse_decimal(text: &str) -> Option<BigRational> {
    let (int_part, frac_part) = text.split_once('.').unwrap_or((text, ""));
    if int_part.is_empty() && frac_part.is_empty() {
        return None;
    }
    let digits = format!("{int_part}{frac_part}");
    let numer: BigInt = digits.parse().ok()?;
    let denom = BigInt::from(10).pow(u32::try_from(frac_part.len()).ok()?);
    Some(BigRational::new(numer, denom))
}

/// Returns true when the value has a finite decimal expansion.
pub fn is_terminating(value: &BigRational) -> bool {
    let mut d = value.denom().clone();
    for p in [2u32, 5] {
        let p = BigInt::from(p);
        while (&d % &p).is_zero() {
            d /= &p;
        }
    }
    d.is_one()
}

/// Formats `value` rounded half away from zero to `places` decimals.
/// Trailing zeros are trimmed unless `pad` is set.
pub fn to_decimal(value: &BigRational, places: u32, pad: bool) -> String {
    let scale = BigInt::from(10).pow(places);
    let scaled = value.numer() * &scale;
    let (mut q, r) = scaled.abs().div_rem(value.denom());
    if &r * 2 >= *value.denom() {
        q += 1;
    }
    let negative = value.is_negative() && !q.is_zero();
    let digits = q.to_string();
    let places = places as usize;
    let padded = format!("{digits:0>width$}", width = places + 1);
    let (int_part, frac_part) = padded.split_at(padded.len() - places);
    let mut frac = frac_part.to_string();
    if !pad {
        frac = frac.trim_end_matches('0').to_string();
    }
    let sign = if negative { "-" } else { "" };
    if frac.is_empty() {
        format!("{sign}{int_part}")
    } else {
        format!("{sign}{int_part}.{frac}")
    }
}

/// Formats a value for use inside working: integers and terminating decimals
/// are shown as decimals, other rationals as `a/b`.
pub fn to_display(value: &BigRational) -> String {
    if value.is_integer() {
        return value.numer().to_string();
    }
    if is_terminating(value) {
        // Denominator is 2^a * 5^b, so max(a, b) places are exact.
        let mut places = 0u32;
        let mut scale = BigInt::one();
        while !(&scale % value.denom()).is_zero() {
            scale *= 10;
            places += 1;
        }
        return to_decimal(value, places, false);
    }
    format!("{}/{}", value.numer(), value.denom())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(n: i64, d: i64) -> BigRational {
        BigRational::new(n.into(), d.into())
    }

    #[test]
    fn parses_decimals_exactly() {
        assert_eq!(parse_decimal("0.125"), Some(r(1, 8)));
        assert_eq!(parse_decimal(".5"), Some(r(1, 2)));
        assert_eq!(parse_decimal("42"), Some(r(42, 1)));
        assert_eq!(parse_decimal("."), None);
    }

    #[test]
    fn rounds_half_away_from_zero() {
        assert_eq!(to_decimal(&r(1, 3), 4, false), "0.3333");
        assert_eq!(to_decimal(&r(2, 3), 4, false), "0.6667");
        assert_eq!(to_decimal(&r(-1, 8), 2, false), "-0.13");
        assert_eq!(to_decimal(&r(1, 1000), 2, false), "0");
        assert_eq!(to_decimal(&r(-1, 1000), 2, false), "0");
        assert_eq!(to_decimal(&r(3, 2), 3, true), "1.500");
    }

    #[test]
    fn display_chooses_decimal_or_fraction() {
        assert_eq!(to_display(&r(7, 1)), "7");
        assert_eq!(to_display(&r(1, 8)), "0.125");
        assert_eq!(to_display(&r(-3, 2)), "-1.5");
        assert_eq!(to_display(&r(1, 3)), "1/3");
        assert_eq!(to_display(&r(-5, 6)), "-5/6");
    }
}
