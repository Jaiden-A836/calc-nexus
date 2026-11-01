//! Numeric values (exact or approximate, with optional units) and their
//! arithmetic. This is the single place scalar arithmetic is defined.

use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{Signed, ToPrimitive, Zero};

use crate::error::EvalError;
use crate::expr::BinOp;
use crate::units::{Unit, incompatible};

/// Largest accepted exponent magnitude for exact powers.
pub const MAX_EXPONENT: i64 = 10_000;
/// Cap on the size of an exact power result, in bits.
const MAX_RESULT_BITS: u64 = 1_000_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Scalar {
    Exact(BigRational),
    Approx(f64),
}

impl Scalar {
    pub fn int(n: i64) -> Self {
        Scalar::Exact(BigRational::from_integer(n.into()))
    }

    pub fn to_f64(&self) -> f64 {
        match self {
            Scalar::Exact(r) => ratio_to_f64(r),
            Scalar::Approx(f) => *f,
        }
    }

    pub fn exact(&self) -> Option<&BigRational> {
        match self {
            Scalar::Exact(r) => Some(r),
            Scalar::Approx(_) => None,
        }
    }

    pub fn is_zero(&self) -> bool {
        match self {
            Scalar::Exact(r) => r.is_zero(),
            Scalar::Approx(f) => *f == 0.0,
        }
    }

    pub fn is_negative(&self) -> bool {
        match self {
            Scalar::Exact(r) => r.is_negative(),
            Scalar::Approx(f) => *f < 0.0,
        }
    }

    pub fn neg(&self) -> Scalar {
        match self {
            Scalar::Exact(r) => Scalar::Exact(-r),
            Scalar::Approx(f) => Scalar::Approx(-f),
        }
    }
}

/// Converts a rational to `f64` even when numerator or denominator overflow it.
pub fn ratio_to_f64(r: &BigRational) -> f64 {
    if let Some(f) = r.to_f64() {
        return f;
    }
    let a = r.numer().bits().saturating_sub(1000);
    let b = r.denom().bits().saturating_sub(1000);
    let n: BigInt = r.numer() >> a;
    let d: BigInt = r.denom() >> b;
    let ratio = n.to_f64().unwrap_or(f64::NAN) / d.to_f64().unwrap_or(f64::NAN);
    let shift = i32::try_from(i64::try_from(a).unwrap_or(i64::MAX) - i64::try_from(b).unwrap_or(0))
        .unwrap_or(i32::MAX);
    ratio * 2f64.powi(shift)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Value {
    pub scalar: Scalar,
    pub unit: Option<Unit>,
}

impl Value {
    pub fn plain(scalar: Scalar) -> Self {
        Value { scalar, unit: None }
    }

    pub fn exact(r: BigRational) -> Self {
        Value::plain(Scalar::Exact(r))
    }

    pub fn approx(f: f64) -> Self {
        Value::plain(Scalar::Approx(f))
    }

    pub fn is_exact(&self) -> bool {
        matches!(self.scalar, Scalar::Exact(_))
    }

    /// The exact number when this value is a plain exact number.
    pub fn as_rational(&self) -> Option<&BigRational> {
        match (&self.scalar, &self.unit) {
            (Scalar::Exact(r), None) => Some(r),
            _ => None,
        }
    }
}

/// Applies a binary operator. Units must already agree for `+`/`-`.
pub fn binary(op: BinOp, a: &Value, b: &Value) -> Result<Value, EvalError> {
    let units = (&a.unit, &b.unit);
    if matches!(op, BinOp::Add | BinOp::Sub) {
        let unit = match units {
            (None, None) => None,
            (Some(x), Some(y)) if x == y => Some(x.clone()),
            (Some(x), Some(y)) => {
                return Err(incompatible(
                    if op == BinOp::Add { "add" } else { "subtract" },
                    x,
                    y,
                ));
            }
            _ => {
                return Err(EvalError::IncompatibleUnits(
                    "cannot add or subtract a plain number and a quantity with units".into(),
                ));
            }
        };
        if unit.as_ref().is_some_and(Unit::is_offset_scale) {
            return Err(offset_error());
        }
        let scalar = scalar_binary(op, &a.scalar, &b.scalar)?;
        return Ok(Value { scalar, unit });
    }

    if [&a.unit, &b.unit]
        .into_iter()
        .flatten()
        .any(Unit::is_offset_scale)
    {
        return Err(offset_error());
    }
    match op {
        BinOp::Pow => {
            if b.unit.is_some() {
                return Err(EvalError::IncompatibleUnits(
                    "an exponent cannot have units".into(),
                ));
            }
            let scalar = scalar_pow(&a.scalar, &b.scalar)?;
            let unit = match (&a.unit, &b.scalar) {
                (None, _) => None,
                (Some(u), Scalar::Exact(e)) if e.is_integer() => {
                    let n = e
                        .to_integer()
                        .to_i32()
                        .ok_or_else(|| EvalError::ExponentTooLarge(e.to_string()))?;
                    Some(u.powi(n))
                }
                (Some(_), _) => {
                    return Err(EvalError::IncompatibleUnits(
                        "a quantity with units can only be raised to an integer power".into(),
                    ));
                }
            };
            Ok(finish(scalar, unit))
        }
        _ => {
            let scalar = scalar_binary(op, &a.scalar, &b.scalar)?;
            let ua = a.unit.clone().unwrap_or(Unit::from_terms(vec![]));
            let ub = b.unit.clone().unwrap_or(Unit::from_terms(vec![]));
            let unit = if op == BinOp::Mul {
                ua.mul(&ub)
            } else {
                ua.div(&ub)
            };
            Ok(finish(scalar, Some(unit)))
        }
    }
}

fn offset_error() -> EvalError {
    EvalError::IncompatibleUnits(
        "arithmetic on degC/degF is ambiguous; convert to K first (for example `20 degC to K`)"
            .into(),
    )
}

/// Drops an empty unit, folding a leftover scale factor (like km/m) into the number.
fn finish(scalar: Scalar, unit: Option<Unit>) -> Value {
    match unit {
        None => Value::plain(scalar),
        Some(u) if u.is_empty() => Value::plain(scalar),
        Some(u) if u.dim() == crate::units::DIMENSIONLESS => {
            let f = u.factor();
            let scalar = match scalar {
                Scalar::Exact(r) => Scalar::Exact(r * f),
                Scalar::Approx(x) => Scalar::Approx(x * ratio_to_f64(&f)),
            };
            Value::plain(scalar)
        }
        Some(u) => Value {
            scalar,
            unit: Some(u),
        },
    }
}

pub fn scalar_binary(op: BinOp, a: &Scalar, b: &Scalar) -> Result<Scalar, EvalError> {
    if let (Scalar::Exact(x), Scalar::Exact(y)) = (a, b) {
        return Ok(Scalar::Exact(match op {
            BinOp::Add => x + y,
            BinOp::Sub => x - y,
            BinOp::Mul => x * y,
            BinOp::Div => {
                if y.is_zero() {
                    return Err(EvalError::DivisionByZero);
                }
                x / y
            }
            BinOp::Pow => return scalar_pow(a, b),
        }));
    }
    let (x, y) = (a.to_f64(), b.to_f64());
    let r = match op {
        BinOp::Add => x + y,
        BinOp::Sub => x - y,
        BinOp::Mul => x * y,
        BinOp::Div => {
            if y == 0.0 {
                return Err(EvalError::DivisionByZero);
            }
            x / y
        }
        BinOp::Pow => return scalar_pow(a, b),
    };
    finite(r)
}

fn finite(r: f64) -> Result<Scalar, EvalError> {
    if r.is_finite() {
        Ok(Scalar::Approx(r))
    } else {
        Err(EvalError::Domain(
            "result is not a finite real number".into(),
        ))
    }
}

/// Exact `n`th root of a rational if it exists.
pub fn exact_root(x: &BigRational, n: u32) -> Option<BigRational> {
    if n == 0 || (x.is_negative() && n.is_multiple_of(2)) {
        return None;
    }
    let root = |v: &BigInt| -> Option<BigInt> {
        let r = v.abs().nth_root(n);
        (r.pow(n) == v.abs()).then(|| if v.is_negative() { -r } else { r })
    };
    Some(BigRational::new(root(x.numer())?, root(x.denom())?))
}

pub fn pow_exact(base: &BigRational, exponent: i64) -> Result<BigRational, EvalError> {
    if exponent.abs() > MAX_EXPONENT {
        return Err(EvalError::ExponentTooLarge(exponent.to_string()));
    }
    if base.is_zero() {
        return match exponent {
            0 => Err(EvalError::ZeroToZero),
            e if e < 0 => Err(EvalError::ZeroToNegative),
            _ => Ok(BigRational::zero()),
        };
    }
    let k = exponent.unsigned_abs();
    let bits = base.numer().bits().max(base.denom().bits());
    if bits.saturating_mul(k) > MAX_RESULT_BITS {
        return Err(EvalError::ExponentTooLarge(exponent.to_string()));
    }
    let k = u32::try_from(k).expect("bounded by MAX_EXPONENT");
    let numer: BigInt = base.numer().pow(k);
    let denom: BigInt = base.denom().pow(k);
    Ok(if exponent < 0 {
        BigRational::new(denom, numer)
    } else {
        BigRational::new(numer, denom)
    })
}

/// Result of an exact power that may not be representable exactly.
pub enum ExactPow {
    Exact(BigRational),
    Irrational,
}

/// Exact `base^exp` where possible. Fractional exponents give an exact result
/// only when the root is exact.
pub fn try_pow_exact(base: &BigRational, exp: &BigRational) -> Result<ExactPow, EvalError> {
    if exp.is_integer() {
        let n = exp
            .to_integer()
            .to_i64()
            .ok_or_else(|| EvalError::ExponentTooLarge(exp.to_integer().to_string()))?;
        return pow_exact(base, n).map(ExactPow::Exact);
    }
    let q = exp
        .denom()
        .to_u32()
        .ok_or_else(|| EvalError::ExponentTooLarge(exp.to_string()))?;
    let p = exp
        .numer()
        .to_i64()
        .ok_or_else(|| EvalError::ExponentTooLarge(exp.to_string()))?;
    if base.is_negative() && q % 2 == 0 {
        return Err(EvalError::Domain(
            "even root of a negative number is not a real number".into(),
        ));
    }
    if base.is_zero() {
        return if p > 0 {
            Ok(ExactPow::Exact(BigRational::zero()))
        } else {
            Err(EvalError::ZeroToNegative)
        };
    }
    match exact_root(base, q) {
        Some(root) => pow_exact(&root, p).map(ExactPow::Exact),
        None => Ok(ExactPow::Irrational),
    }
}

pub fn float_pow(base: f64, exp: f64) -> Result<f64, EvalError> {
    let r = base.powf(exp);
    if r.is_nan() {
        return Err(EvalError::Domain("result is not a real number".into()));
    }
    if !r.is_finite() {
        return Err(EvalError::Domain(
            "result is not a finite real number".into(),
        ));
    }
    Ok(r)
}

pub fn scalar_pow(a: &Scalar, b: &Scalar) -> Result<Scalar, EvalError> {
    if let (Scalar::Exact(x), Scalar::Exact(y)) = (a, b)
        && let ExactPow::Exact(r) = try_pow_exact(x, y)?
    {
        return Ok(Scalar::Exact(r));
    }
    let (x, y) = (a.to_f64(), b.to_f64());
    // Real odd roots of negative numbers.
    if x < 0.0
        && let Scalar::Exact(e) = b
        && !e.is_integer()
        && e.denom().is_odd()
    {
        let magnitude = float_pow(-x, y)?;
        return finite(if e.numer().is_odd() {
            -magnitude
        } else {
            magnitude
        });
    }
    float_pow(x, y).map(Scalar::Approx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::lookup;

    fn r(n: i64, d: i64) -> BigRational {
        BigRational::new(n.into(), d.into())
    }

    fn q(n: i64, unit: &str) -> Value {
        Value {
            scalar: Scalar::int(n),
            unit: Some(Unit::of(lookup(unit).unwrap())),
        }
    }

    #[test]
    fn exact_roots_and_powers() {
        assert_eq!(exact_root(&r(9, 4), 2), Some(r(3, 2)));
        assert_eq!(exact_root(&r(-8, 1), 3), Some(r(-2, 1)));
        assert_eq!(exact_root(&r(2, 1), 2), None);
        assert!(
            matches!(try_pow_exact(&r(4, 1), &r(1, 2)).unwrap(), ExactPow::Exact(x) if x == r(2, 1))
        );
        assert!(matches!(
            try_pow_exact(&r(2, 1), &r(1, 2)).unwrap(),
            ExactPow::Irrational
        ));
        assert!(try_pow_exact(&r(-4, 1), &r(1, 2)).is_err());
    }

    #[test]
    fn negative_base_odd_root_is_real() {
        let v = scalar_pow(&Scalar::int(-2), &Scalar::Exact(r(1, 3))).unwrap();
        assert!((v.to_f64() + 2f64.cbrt()).abs() < 1e-12);
    }

    #[test]
    fn units_combine_through_multiplication_and_division() {
        let v = binary(BinOp::Div, &q(10, "m"), &q(2, "s")).unwrap();
        assert_eq!(v.unit.unwrap().display(false), "m/s");
        let cancelled = binary(BinOp::Div, &q(10, "m"), &q(2, "m")).unwrap();
        assert_eq!(cancelled, Value::exact(r(5, 1)));
        let km_over_m = binary(BinOp::Div, &q(1, "km"), &q(1, "m")).unwrap();
        assert_eq!(km_over_m, Value::exact(r(1000, 1)));
    }

    #[test]
    fn addition_requires_equal_units() {
        assert!(binary(BinOp::Add, &q(1, "m"), &q(1, "s")).is_err());
        assert!(binary(BinOp::Add, &q(1, "m"), &Value::exact(r(1, 1))).is_err());
        assert_eq!(
            binary(BinOp::Add, &q(1, "m"), &q(2, "m")).unwrap(),
            q(3, "m")
        );
    }

    #[test]
    fn offset_scales_reject_arithmetic() {
        assert!(binary(BinOp::Mul, &q(20, "degC"), &Value::exact(r(2, 1))).is_err());
    }

    #[test]
    fn huge_rationals_convert_to_float() {
        let big = BigRational::from_integer(BigInt::from(10).pow(400));
        assert!(ratio_to_f64(&big).is_infinite());
        let ratio = BigRational::new(BigInt::from(10).pow(400), BigInt::from(10).pow(399));
        assert!((ratio_to_f64(&ratio) - 10.0).abs() < 1e-9);
    }
}
