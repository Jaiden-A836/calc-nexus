//! Scientific functions: exact results where they exist, floating point otherwise.

use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::config::Angle;
use crate::error::EvalError;
use crate::units::Unit;
use crate::value::{Scalar, Value, exact_root, pow_exact};

/// Largest factorial argument.
const MAX_FACTORIAL: u32 = 5000;

/// Accepted argument counts (min, max) for a scientific function.
pub fn arity(name: &str) -> Option<(usize, usize)> {
    Some(match name {
        "sqrt" | "cbrt" | "abs" | "exp" | "ln" | "log2" | "log10" | "sin" | "cos" | "tan"
        | "asin" | "acos" | "atan" | "sinh" | "cosh" | "tanh" | "fact" | "floor" | "ceil"
        | "rad" | "deg" => (1, 1),
        "root" => (2, 2),
        "log" | "round" => (1, 2),
        "min" | "max" => (1, usize::MAX),
        "mod" | "gcd" | "lcm" | "ncr" | "npr" => (2, 2),
        _ => return None,
    })
}

fn check_arity(name: &str, n: usize) -> Result<(), EvalError> {
    let (lo, hi) = arity(name).ok_or_else(|| EvalError::UnknownName(name.to_string()))?;
    if n < lo || n > hi {
        let expected = if lo == hi {
            lo.to_string()
        } else if hi == usize::MAX {
            format!("at least {lo}")
        } else {
            format!("{lo} or {hi}")
        };
        return Err(EvalError::Invalid(format!(
            "{name} expects {expected} argument(s), got {n}"
        )));
    }
    Ok(())
}

fn plain<'a>(name: &str, v: &'a Value) -> Result<&'a Scalar, EvalError> {
    if v.unit.is_some() {
        return Err(EvalError::IncompatibleUnits(format!(
            "{name} expects a plain number, not a quantity with units"
        )));
    }
    Ok(&v.scalar)
}

fn rational(n: i64, d: i64) -> BigRational {
    BigRational::new(n.into(), d.into())
}

/// The scalar and unit of `value`, rewritten in SI base units when the unit's exponents do not
/// divide by `n` (so `sqrt` of `m^3*kg/(s^2*N)` works: that is `m^2`).
fn root_operand(value: &Value, n: i32) -> (Scalar, Option<Unit>) {
    match &value.unit {
        Some(u) if !u.is_offset_scale() && !u.terms().iter().all(|(_, e)| e % n == 0) => {
            let factor = u.factor();
            let scalar = match &value.scalar {
                Scalar::Exact(x) => Scalar::Exact(x * &factor),
                Scalar::Approx(f) => Scalar::Approx(f * crate::value::ratio_to_f64(&factor)),
            };
            (scalar, Some(Unit::si_base(&u.dim())))
        }
        _ => (value.scalar.clone(), value.unit.clone()),
    }
}

/// Takes an exact `n`th root of a unit, if every exponent allows it.
fn unit_root(unit: &Unit, n: i32) -> Result<Unit, EvalError> {
    if unit.terms().iter().all(|(_, e)| e % n == 0) {
        Ok(Unit::from_terms(
            unit.terms().iter().map(|(d, e)| (*d, e / n)).collect(),
        ))
    } else {
        Err(EvalError::IncompatibleUnits(format!(
            "cannot take a root {n} of {} (unit exponents are not divisible)",
            unit.display(false)
        )))
    }
}

fn root_index(v: &Value) -> Result<u32, EvalError> {
    v.as_rational()
        .filter(|r| r.is_integer() && r.is_positive())
        .and_then(|r| r.to_integer().to_u32())
        .ok_or_else(|| EvalError::Domain("a root index must be a positive whole number".into()))
}

/// Exact evaluation. `Ok(None)` means the result is not exactly representable
/// (for example `sqrt(2)`), and must be kept symbolic or approximated.
pub fn exact(
    name: &str,
    args: &[Value],
    angle: Angle,
) -> Result<Option<(Value, Option<&'static str>)>, EvalError> {
    check_arity(name, args.len())?;
    let value = |r: BigRational| Value::exact(r);
    let a = &args[0];
    let out = match name {
        "sqrt" | "cbrt" | "root" => {
            let n = match name {
                "sqrt" => 2,
                "cbrt" => 3,
                _ => root_index(&args[1])?,
            };
            let (scalar, base_unit) = root_operand(a, n as i32);
            let Scalar::Exact(x) = &scalar else {
                return Ok(None);
            };
            if x.is_negative() && n % 2 == 0 {
                return Err(EvalError::Domain(
                    "even root of a negative number is not a real number".into(),
                ));
            }
            let unit = base_unit
                .as_ref()
                .map(|u| unit_root(u, n as i32))
                .transpose()?;
            exact_root(x, n).map(|r| {
                (
                    Value {
                        scalar: Scalar::Exact(r),
                        unit,
                    },
                    None,
                )
            })
        }
        "abs" => {
            let scalar = match &a.scalar {
                Scalar::Exact(x) => Scalar::Exact(x.abs()),
                Scalar::Approx(f) => Scalar::Approx(f.abs()),
            };
            Some((
                Value {
                    scalar,
                    unit: a.unit.clone(),
                },
                None,
            ))
        }
        "floor" | "ceil" => {
            let Scalar::Exact(x) = plain(name, a)? else {
                return Ok(None);
            };
            let r = if name == "floor" { x.floor() } else { x.ceil() };
            Some((value(r), None))
        }
        "round" => {
            let Scalar::Exact(x) = plain(name, a)? else {
                return Ok(None);
            };
            let places = match args.get(1) {
                Some(p) => p
                    .as_rational()
                    .filter(|r| r.is_integer())
                    .and_then(|r| r.to_integer().to_i32())
                    .ok_or_else(|| {
                        EvalError::Domain("round expects a whole number of decimal places".into())
                    })?,
                None => 0,
            };
            let scale = pow_exact(&BigRational::from_integer(10.into()), i64::from(places))?;
            let scaled = x * &scale;
            let rounded = (scaled.abs() + rational(1, 2)).floor();
            let rounded = if scaled.is_negative() {
                -rounded
            } else {
                rounded
            };
            Some((value(rounded / scale), None))
        }
        "min" | "max" => {
            let mut best = a;
            for v in &args[1..] {
                if v.unit != a.unit {
                    return Err(EvalError::IncompatibleUnits(format!(
                        "{name} needs values with the same units"
                    )));
                }
                let better = if name == "min" {
                    v.scalar.to_f64() < best.scalar.to_f64()
                } else {
                    v.scalar.to_f64() > best.scalar.to_f64()
                };
                if better {
                    best = v;
                }
            }
            Some((best.clone(), None))
        }
        "fact" => {
            let Scalar::Exact(x) = plain(name, a)? else {
                return Ok(None);
            };
            Some((value(factorial(x)?), None))
        }
        "mod" | "gcd" | "lcm" | "ncr" | "npr" => {
            let (Scalar::Exact(x), Scalar::Exact(y)) = (plain(name, a)?, plain(name, &args[1])?)
            else {
                return Ok(None);
            };
            Some((value(integer_function(name, x, y)?), None))
        }
        "sin" | "cos" | "tan" => {
            let Scalar::Exact(x) = plain(name, a)? else {
                return Ok(None);
            };
            let degrees = match angle {
                Angle::Degrees => Some(x.clone()),
                Angle::Radians => x.is_zero().then(BigRational::zero),
            };
            match degrees {
                Some(d) => trig_exact_degrees(name, &d)?.map(|r| (value(r), Some("special angle"))),
                None => None,
            }
        }
        "asin" | "acos" | "atan" => {
            let Scalar::Exact(x) = plain(name, a)? else {
                return Ok(None);
            };
            if name != "atan" && x.abs() > BigRational::one() {
                return Err(EvalError::Domain(format!(
                    "{name} is only defined for values from -1 to 1"
                )));
            }
            inverse_trig_exact(name, x, angle).map(|r| (value(r), Some("special value")))
        }
        "sinh" | "tanh" | "cosh" => {
            let Scalar::Exact(x) = plain(name, a)? else {
                return Ok(None);
            };
            x.is_zero().then(|| {
                (
                    value(if name == "cosh" {
                        BigRational::one()
                    } else {
                        BigRational::zero()
                    }),
                    None,
                )
            })
        }
        "exp" => {
            let Scalar::Exact(x) = plain(name, a)? else {
                return Ok(None);
            };
            x.is_zero().then(|| (value(BigRational::one()), None))
        }
        "ln" | "log" | "log2" | "log10" => {
            let Scalar::Exact(x) = plain(name, a)? else {
                return Ok(None);
            };
            if !x.is_positive() {
                return Err(EvalError::Domain(format!(
                    "{name} is only defined for positive numbers"
                )));
            }
            let base = match name {
                "ln" => None,
                "log2" => Some(rational(2, 1)),
                "log10" => Some(rational(10, 1)),
                _ => match args.get(1) {
                    None => Some(rational(10, 1)),
                    Some(b) => {
                        let Scalar::Exact(b) = plain(name, b)? else {
                            return Ok(None);
                        };
                        if !b.is_positive() || b.is_one() {
                            return Err(EvalError::Domain(
                                "a logarithm base must be positive and not 1".into(),
                            ));
                        }
                        Some(b.clone())
                    }
                },
            };
            match base {
                None => x.is_one().then(|| (value(BigRational::zero()), None)),
                Some(b) => exact_log(x, &b).map(|k| (value(k), None)),
            }
        }
        "rad" | "deg" => {
            let Scalar::Exact(x) = plain(name, a)? else {
                return Ok(None);
            };
            x.is_zero().then(|| (value(BigRational::zero()), None))
        }
        _ => return Err(EvalError::UnknownName(name.to_string())),
    };
    Ok(out)
}

/// Exact trigonometric value for an angle in degrees, when it is rational.
pub fn trig_exact_degrees(
    name: &str,
    degrees: &BigRational,
) -> Result<Option<BigRational>, EvalError> {
    let turn = BigRational::from_integer(360.into());
    let t = degrees - (degrees / &turn).floor() * &turn;
    if !t.is_integer() {
        return Ok(None);
    }
    let t = t.to_integer().to_i64().unwrap_or(-1);
    let r = |n: i64, d: i64| Some(rational(n, d));
    Ok(match name {
        "sin" => match t {
            0 | 180 => r(0, 1),
            30 | 150 => r(1, 2),
            90 => r(1, 1),
            210 | 330 => r(-1, 2),
            270 => r(-1, 1),
            _ => None,
        },
        "cos" => match t {
            0 => r(1, 1),
            60 | 300 => r(1, 2),
            90 | 270 => r(0, 1),
            120 | 240 => r(-1, 2),
            180 => r(-1, 1),
            _ => None,
        },
        "tan" => match t {
            0 | 180 => r(0, 1),
            45 | 225 => r(1, 1),
            135 | 315 => r(-1, 1),
            90 | 270 => {
                return Err(EvalError::Domain(
                    "tan is undefined at odd multiples of 90 degrees".into(),
                ));
            }
            _ => None,
        },
        _ => None,
    })
}

fn inverse_trig_exact(name: &str, x: &BigRational, angle: Angle) -> Option<BigRational> {
    let deg = |n: i64| Some(BigRational::from_integer(n.into()));
    let key = (x.numer().to_i64()?, x.denom().to_i64()?);
    let degrees = match (name, key) {
        ("asin", (0, _)) | ("atan", (0, _)) | ("acos", (1, 1)) => deg(0),
        ("asin", (1, 2)) => deg(30),
        ("asin", (1, 1)) | ("acos", (0, _)) => deg(90),
        ("asin", (-1, 2)) => deg(-30),
        ("asin", (-1, 1)) => deg(-90),
        ("acos", (1, 2)) => deg(60),
        ("acos", (-1, 2)) => deg(120),
        ("acos", (-1, 1)) => deg(180),
        ("atan", (1, 1)) => deg(45),
        ("atan", (-1, 1)) => deg(-45),
        _ => None,
    }?;
    match angle {
        Angle::Degrees => Some(degrees),
        Angle::Radians => degrees.is_zero().then_some(degrees),
    }
}

/// `log_base(x)` when it is a whole number.
fn exact_log(x: &BigRational, base: &BigRational) -> Option<BigRational> {
    if x.is_one() {
        return Some(BigRational::zero());
    }
    for k in 1..=200i64 {
        if pow_exact(base, k).ok()? == *x {
            return Some(rational(k, 1));
        }
        if pow_exact(base, -k).ok()? == *x {
            return Some(rational(-k, 1));
        }
    }
    None
}

pub fn factorial(x: &BigRational) -> Result<BigRational, EvalError> {
    if !x.is_integer() || x.is_negative() {
        return Err(EvalError::Domain(
            "factorial is only defined for whole numbers 0 or greater".into(),
        ));
    }
    let n = x
        .to_integer()
        .to_u32()
        .filter(|n| *n <= MAX_FACTORIAL)
        .ok_or_else(|| EvalError::ExponentTooLarge(x.to_integer().to_string()))?;
    let mut acc = BigInt::one();
    for i in 2..=n {
        acc *= i;
    }
    Ok(BigRational::from_integer(acc))
}

/// Floating-point evaluation of a function of plain numbers.
pub fn float(name: &str, args: &[f64], angle: Angle) -> Result<f64, EvalError> {
    check_arity(name, args.len())?;
    let x = args[0];
    let to_rad = |v: f64| {
        if angle == Angle::Degrees {
            v.to_radians()
        } else {
            v
        }
    };
    let from_rad = |v: f64| {
        if angle == Angle::Degrees {
            v.to_degrees()
        } else {
            v
        }
    };
    let domain = |msg: &str| Err(EvalError::Domain(msg.to_string()));
    let r = match name {
        "sqrt" if x < 0.0 => {
            return domain("square root of a negative number is not a real number");
        }
        "sqrt" => x.sqrt(),
        "cbrt" => x.cbrt(),
        "root" => {
            let n = args[1];
            if n < 1.0 || n.fract() != 0.0 {
                return domain("a root index must be a positive whole number");
            }
            if x < 0.0 {
                if n % 2.0 == 0.0 {
                    return domain("even root of a negative number is not a real number");
                }
                -(-x).powf(1.0 / n)
            } else {
                x.powf(1.0 / n)
            }
        }
        "abs" => x.abs(),
        "exp" => x.exp(),
        "ln" | "log" | "log2" | "log10" if x <= 0.0 => {
            return domain("logarithms are only defined for positive numbers");
        }
        "ln" => x.ln(),
        "log2" => x.log2(),
        "log10" => x.log10(),
        "log" => match args.get(1) {
            None => x.log10(),
            Some(b) if *b <= 0.0 || *b == 1.0 => {
                return domain("a logarithm base must be positive and not 1");
            }
            Some(b) => x.ln() / b.ln(),
        },
        "sin" => to_rad(x).sin(),
        "cos" => to_rad(x).cos(),
        "tan" => to_rad(x).tan(),
        "asin" | "acos" if x.abs() > 1.0 => {
            return domain("asin and acos are only defined for values from -1 to 1");
        }
        "asin" => from_rad(x.asin()),
        "acos" => from_rad(x.acos()),
        "atan" => from_rad(x.atan()),
        "sinh" => x.sinh(),
        "cosh" => x.cosh(),
        "tanh" => x.tanh(),
        "fact" => {
            if x < 0.0 || x.fract() != 0.0 || x > f64::from(MAX_FACTORIAL) {
                return domain("factorial is only defined for whole numbers 0 or greater");
            }
            (2..=x as u64).fold(1.0, |a, i| a * i as f64)
        }
        "floor" => x.floor(),
        "ceil" => x.ceil(),
        "round" => {
            let scale = 10f64.powi(args.get(1).copied().unwrap_or(0.0) as i32);
            (x * scale).round() / scale
        }
        "mod" => {
            let y = args[1];
            if y == 0.0 {
                return domain("cannot take a remainder by zero");
            }
            x - y * (x / y).floor()
        }
        "gcd" | "lcm" | "ncr" | "npr" => {
            let y = args[1];
            if x.fract() != 0.0 || y.fract() != 0.0 {
                return domain("this function needs whole numbers");
            }
            let to_big = |f: f64| BigRational::from_integer(BigInt::from(f as i64));
            integer_function(name, &to_big(x), &to_big(y))?
                .to_f64()
                .unwrap_or(f64::NAN)
        }
        "min" => args.iter().copied().fold(f64::INFINITY, f64::min),
        "max" => args.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        "rad" => x.to_radians(),
        "deg" => x.to_degrees(),
        _ => return Err(EvalError::UnknownName(name.to_string())),
    };
    if r.is_finite() {
        Ok(r)
    } else {
        domain("result is not a finite real number")
    }
}

/// Floating-point evaluation of a function of values, carrying units through roots.
pub fn float_value(name: &str, args: &[Value], angle: Angle) -> Result<Value, EvalError> {
    check_arity(name, args.len())?;
    let unit_ok = matches!(name, "sqrt" | "cbrt" | "root" | "abs" | "min" | "max");
    if !unit_ok {
        args.iter().try_for_each(|a| plain(name, a).map(|_| ()))?;
    }
    let n = match name {
        "sqrt" => Some(2),
        "cbrt" => Some(3),
        "root" => Some(root_index(&args[1])? as i32),
        _ => None,
    };
    let (first, unit) = match (n, &args[0].unit) {
        (Some(n), Some(_)) => {
            let (scalar, base) = root_operand(&args[0], n);
            let unit = base.map(|u| unit_root(&u, n)).transpose()?;
            (scalar.to_f64(), unit)
        }
        (None, u) => (args[0].scalar.to_f64(), u.clone()),
        _ => (args[0].scalar.to_f64(), None),
    };
    let mut floats: Vec<f64> = args.iter().map(|a| a.scalar.to_f64()).collect();
    floats[0] = first;
    Ok(Value {
        scalar: Scalar::Approx(float(name, &floats, angle)?),
        unit,
    })
}

fn whole(name: &str, x: &BigRational) -> Result<BigInt, EvalError> {
    if x.is_integer() {
        Ok(x.to_integer())
    } else {
        Err(EvalError::Domain(format!(
            "{name} needs whole numbers (got {x})"
        )))
    }
}

/// `mod`, `gcd`, `lcm`, `ncr` and `npr` on exact values. `mod` takes the sign of the divisor
/// (`-1 mod 3 = 2`) and accepts any exact numbers; the others need whole numbers.
fn integer_function(
    name: &str,
    x: &BigRational,
    y: &BigRational,
) -> Result<BigRational, EvalError> {
    if name == "mod" {
        if y.is_zero() {
            return Err(EvalError::Domain("cannot take a remainder by zero".into()));
        }
        return Ok(x - y * (x / y).floor());
    }
    let (a, b) = (whole(name, x)?, whole(name, y)?);
    let r = match name {
        "gcd" => a.gcd(&b),
        "lcm" => a.lcm(&b),
        _ => {
            if a.is_negative() || b.is_negative() || b > a {
                return Err(EvalError::Domain(format!("{name}(n, k) needs 0 <= k <= n")));
            }
            if a > BigInt::from(MAX_FACTORIAL) {
                return Err(EvalError::Domain(format!(
                    "{name}: n is too large (limit {MAX_FACTORIAL})"
                )));
            }
            let k = b.to_u32().unwrap_or(0);
            let n = a.clone();
            let mut falling = BigInt::one();
            let mut i = BigInt::zero();
            while i < BigInt::from(k) {
                falling *= &n - &i;
                i += 1;
            }
            if name == "npr" {
                falling
            } else {
                let mut kfact = BigInt::one();
                for j in 2..=k {
                    kfact *= j;
                }
                falling / kfact
            }
        }
    };
    Ok(BigRational::from_integer(r))
}

/// Greatest-common-divisor helper for ratios.
pub fn gcd(a: &BigInt, b: &BigInt) -> BigInt {
    a.gcd(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(n: i64, d: i64) -> Value {
        Value::exact(rational(n, d))
    }

    fn ex(name: &str, args: &[Value], angle: Angle) -> Option<BigRational> {
        exact(name, args, angle)
            .unwrap()
            .map(|(v, _)| v.as_rational().unwrap().clone())
    }

    #[test]
    fn roots_are_exact_when_perfect() {
        assert_eq!(
            ex("sqrt", &[v(144, 1)], Angle::Degrees),
            Some(rational(12, 1))
        );
        assert_eq!(ex("sqrt", &[v(9, 4)], Angle::Degrees), Some(rational(3, 2)));
        assert_eq!(ex("sqrt", &[v(2, 1)], Angle::Degrees), None);
        assert_eq!(
            ex("cbrt", &[v(-27, 1)], Angle::Degrees),
            Some(rational(-3, 1))
        );
        assert_eq!(
            ex("root", &[v(32, 1), v(5, 1)], Angle::Degrees),
            Some(rational(2, 1))
        );
        assert!(exact("sqrt", &[v(-4, 1)], Angle::Degrees).is_err());
    }

    #[test]
    fn special_angles_depend_on_angle_unit() {
        assert_eq!(ex("sin", &[v(30, 1)], Angle::Degrees), Some(rational(1, 2)));
        assert_eq!(ex("cos", &[v(60, 1)], Angle::Degrees), Some(rational(1, 2)));
        assert_eq!(ex("tan", &[v(45, 1)], Angle::Degrees), Some(rational(1, 1)));
        assert_eq!(ex("sin", &[v(30, 1)], Angle::Radians), None);
        assert_eq!(ex("sin", &[v(0, 1)], Angle::Radians), Some(rational(0, 1)));
        assert_eq!(
            ex("sin", &[v(390, 1)], Angle::Degrees),
            Some(rational(1, 2))
        );
        assert!(exact("tan", &[v(90, 1)], Angle::Degrees).is_err());
        assert_eq!(
            ex("asin", &[v(1, 2)], Angle::Degrees),
            Some(rational(30, 1))
        );
        assert_eq!(
            ex("acos", &[v(-1, 1)], Angle::Degrees),
            Some(rational(180, 1))
        );
    }

    #[test]
    fn logarithms() {
        assert_eq!(
            ex("log", &[v(100, 1)], Angle::Degrees),
            Some(rational(2, 1))
        );
        assert_eq!(
            ex("log", &[v(1, 1000)], Angle::Degrees),
            Some(rational(-3, 1))
        );
        assert_eq!(
            ex("log", &[v(8, 1), v(2, 1)], Angle::Degrees),
            Some(rational(3, 1))
        );
        assert_eq!(
            ex("log2", &[v(1024, 1)], Angle::Degrees),
            Some(rational(10, 1))
        );
        assert_eq!(ex("ln", &[v(1, 1)], Angle::Degrees), Some(rational(0, 1)));
        assert_eq!(ex("log", &[v(50, 1)], Angle::Degrees), None);
        assert!(exact("ln", &[v(0, 1)], Angle::Degrees).is_err());
    }

    #[test]
    fn factorials() {
        assert_eq!(
            ex("fact", &[v(5, 1)], Angle::Degrees),
            Some(rational(120, 1))
        );
        assert_eq!(ex("fact", &[v(0, 1)], Angle::Degrees), Some(rational(1, 1)));
        assert!(exact("fact", &[v(-1, 1)], Angle::Degrees).is_err());
        assert!(exact("fact", &[v(1, 2)], Angle::Degrees).is_err());
        assert!(exact("fact", &[v(100000, 1)], Angle::Degrees).is_err());
    }

    #[test]
    fn rounding() {
        assert_eq!(
            ex("round", &[v(5, 2)], Angle::Degrees),
            Some(rational(3, 1))
        );
        assert_eq!(
            ex("round", &[v(-5, 2)], Angle::Degrees),
            Some(rational(-3, 1))
        );
        assert_eq!(
            ex("round", &[v(314159, 100000), v(2, 1)], Angle::Degrees),
            Some(rational(314, 100))
        );
        assert_eq!(
            ex("floor", &[v(-1, 2)], Angle::Degrees),
            Some(rational(-1, 1))
        );
    }

    #[test]
    fn float_functions_respect_angle_unit() {
        assert!((float("sin", &[30.0], Angle::Degrees).unwrap() - 0.5).abs() < 1e-12);
        assert!(
            (float("sin", &[std::f64::consts::FRAC_PI_6], Angle::Radians).unwrap() - 0.5).abs()
                < 1e-12
        );
        assert!((float("atan", &[1.0], Angle::Degrees).unwrap() - 45.0).abs() < 1e-9);
        assert!((float("log", &[1000.0], Angle::Degrees).unwrap() - 3.0).abs() < 1e-12);
        assert!(float("ln", &[-1.0], Angle::Degrees).is_err());
        assert_eq!(float("fact", &[6.0], Angle::Degrees).unwrap(), 720.0);
    }

    #[test]
    fn arity_is_checked() {
        assert!(exact("sqrt", &[], Angle::Degrees).is_err());
        assert!(exact("sqrt", &[v(1, 1), v(2, 1)], Angle::Degrees).is_err());
    }
}
