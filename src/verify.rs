//! Independent result verification.
//!
//! Checks use methods that do not reuse the evaluator's code path:
//! 1. every recorded operation is re-checked with its inverse or an
//!    identity (for example `a + b = c` is checked as `c - b = a`);
//! 2. the whole input is re-evaluated in `f64` by a separate evaluator and
//!    compared with the answer.
//!
//! A result is only `Verified` when every check was exact. Anything that
//! relied on floating point is `ApproximatelyChecked`.

use std::collections::BTreeMap;

use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::config::Angle;
use crate::engine::arithmetic::{Env, constant_value};
use crate::expr::{BinOp, Expr};
use crate::solution::{Answer, Op, Step, Verification};
use crate::units::{self, DIMENSIONLESS, Dim};
use crate::value::{Scalar, Value, ratio_to_f64};

const REL_TOLERANCE: f64 = 1e-9;

pub fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= REL_TOLERANCE * a.abs().max(b.abs()).max(1.0)
}

#[derive(Debug, PartialEq)]
enum Check {
    Exact,
    Numeric,
    Skipped,
    Fail(String),
}

pub fn verify(input: &Expr, steps: &[Step], answer: &Answer, env: &Env) -> Verification {
    let (mut exact, mut numeric) = (0, 0);
    for (i, step) in steps.iter().enumerate() {
        match check_op(&step.op, env.angle) {
            Check::Exact => exact += 1,
            Check::Numeric => numeric += 1,
            Check::Skipped => {}
            Check::Fail(why) => return Verification::Failed(format!("step {}: {why}", i + 1)),
        }
    }

    let answer_float = match answer {
        Answer::Value(v) if v.unit.is_none() => Some(v.scalar.to_f64()),
        Answer::Symbolic { approx, .. } => Some(*approx),
        _ => None,
    };
    let cross_check = match (float_eval(input, &BTreeMap::new(), env), answer_float) {
        (Some(expected), Some(actual)) if expected.is_finite() && actual.is_finite() => {
            if close(expected, actual) {
                Some(true)
            } else {
                return Verification::Failed(format!(
                    "independent floating-point evaluation gave {expected}, the result is {actual}"
                ));
            }
        }
        _ => None,
    };

    let approximated = matches!(answer, Answer::Symbolic { .. }) || numeric > 0;
    let total = exact + numeric;
    if total == 0 && cross_check.is_none() {
        return Verification::Verified("no operations to check".into());
    }
    let plural = if total == 1 {
        "operation"
    } else {
        "operations"
    };
    let has_units = input.any(|e| matches!(e, Expr::Qty(..) | Expr::Convert(..)));
    let cross = if cross_check.is_some() {
        "independent floating-point evaluation agrees"
    } else if has_units {
        "units and dimensions checked per operation"
    } else {
        "no floating-point cross-check (value out of range)"
    };
    let detail = format!("{total} {plural} re-checked; {cross}");
    if approximated {
        Verification::ApproximatelyChecked(detail)
    } else {
        Verification::Verified(detail)
    }
}

/// Coherent-SI magnitude of an exact value, if it has one.
fn si(v: &Value) -> Option<BigRational> {
    let Scalar::Exact(x) = &v.scalar else {
        return None;
    };
    match &v.unit {
        None => Some(x.clone()),
        Some(u) if u.is_offset_scale() => None,
        Some(u) => Some(x * u.factor()),
    }
}

fn si_f(v: &Value) -> f64 {
    let factor = v.unit.as_ref().map_or(1.0, |u| ratio_to_f64(&u.factor()));
    v.scalar.to_f64() * factor
}

fn dim_of(v: &Value) -> Dim {
    v.unit.as_ref().map_or(DIMENSIONLESS, |u| u.dim())
}

fn dim_combine(a: Dim, b: Dim, sign: i8) -> Dim {
    let mut out = a;
    for (o, x) in out.iter_mut().zip(b) {
        *o += sign * x;
    }
    out
}

fn verdict(ok: bool, exact: bool, what: &str) -> Check {
    match (ok, exact) {
        (true, true) => Check::Exact,
        (true, false) => Check::Numeric,
        (false, _) => Check::Fail(format!("{what} did not hold")),
    }
}

fn check_op(op: &Op, angle: Angle) -> Check {
    match op {
        Op::Binary {
            op,
            lhs,
            rhs,
            result,
        } => check_binary(*op, lhs, rhs, result),
        Op::Neg { value, result } => match (&value.scalar, &result.scalar) {
            (Scalar::Exact(a), Scalar::Exact(r)) => {
                verdict(r + a == BigRational::zero(), true, "negation")
            }
            _ => verdict(
                close(value.scalar.to_f64(), -result.scalar.to_f64()),
                false,
                "negation",
            ),
        },
        Op::Percent { value, result } => match (&value.scalar, &result.scalar) {
            (Scalar::Exact(a), Scalar::Exact(r)) => verdict(
                r * BigRational::from_integer(100.into()) == *a,
                true,
                "percent conversion",
            ),
            _ => verdict(
                close(result.scalar.to_f64() * 100.0, value.scalar.to_f64()),
                false,
                "percent conversion",
            ),
        },
        Op::PercentAdjust {
            base,
            percent,
            add,
            delta,
            result,
        } => match (&base.scalar, &percent.scalar, &delta.scalar, &result.scalar) {
            (Scalar::Exact(b), Scalar::Exact(p), Scalar::Exact(d), Scalar::Exact(r)) => {
                let delta_ok = d * BigRational::from_integer(100.into()) == b * p;
                let result_ok = if *add { r - d == *b } else { r + d == *b };
                verdict(delta_ok && result_ok, true, "percentage adjustment")
            }
            _ => {
                let (b, p, d, r) = (
                    base.scalar.to_f64(),
                    percent.scalar.to_f64(),
                    delta.scalar.to_f64(),
                    result.scalar.to_f64(),
                );
                let sign = if *add { 1.0 } else { -1.0 };
                verdict(
                    close(d, b * p / 100.0) && close(r, b + sign * d),
                    false,
                    "percentage adjustment",
                )
            }
        },
        Op::Function {
            name,
            args,
            result,
            why,
        } => check_function(name, args, result, *why, angle),
        Op::Approximate { atom, value } => {
            match float_eval(atom, &BTreeMap::new(), &Env { angle, auto: false }) {
                Some(expected) => verdict(close(expected, *value), false, "approximation"),
                None => Check::Skipped,
            }
        }
        Op::Ratio { a, b, factor } => {
            let (ra, rb) = (a * factor, b * factor);
            let ok = ra.is_integer()
                && rb.is_integer()
                && ra.to_integer().gcd(&rb.to_integer()).is_one();
            verdict(ok, true, "ratio reduction")
        }
        Op::Convert { from, to } => check_convert(from, to),
        Op::Unwrap | Op::Note(_) | Op::Section(_) => Check::Skipped,
    }
}

fn check_convert(from: &Value, to: &Value) -> Check {
    let (Some(fu), Some(tu)) = (&from.unit, &to.unit) else {
        return Check::Fail("missing unit".into());
    };
    if fu.dim() != tu.dim() {
        return Check::Fail("conversion changed the dimension".into());
    }
    match (&from.scalar, &to.scalar) {
        (Scalar::Exact(f), Scalar::Exact(t)) => match units::convert(t, tu, fu) {
            Ok(back) => verdict(back == *f, true, "converting back"),
            Err(e) => Check::Fail(e.to_string()),
        },
        _ => {
            if fu.is_offset_scale() || tu.is_offset_scale() {
                return Check::Skipped;
            }
            verdict(close(si_f(from), si_f(to)), false, "SI magnitudes agreeing")
        }
    }
}

fn check_binary(op: BinOp, a: &Value, b: &Value, r: &Value) -> Check {
    // Dimensional consistency.
    let (da, db, dr) = (dim_of(a), dim_of(b), dim_of(r));
    let dims_ok = match op {
        BinOp::Add | BinOp::Sub => da == db && dr == da,
        BinOp::Mul => dr == dim_combine(da, db, 1),
        BinOp::Div => dr == dim_combine(da, db, -1),
        BinOp::Pow => match &b.scalar {
            Scalar::Exact(e) if e.is_integer() => {
                let n = e.to_integer().to_i64().unwrap_or(0);
                // A dimensionless result may come from unit cancellation.
                dr == da.map(|x| (i64::from(x) * n) as i8) || da == DIMENSIONLESS
            }
            _ => true,
        },
    };
    // `km/m` style cancellation folds a factor into the number, which keeps dimensions equal.
    if !dims_ok {
        return Check::Fail("dimensions are inconsistent".into());
    }

    let all_exact = [a, b, r].iter().all(|v| v.is_exact());
    if all_exact && let (Some(x), Some(y), Some(z)) = (si(a), si(b), si(r)) {
        let ok = match op {
            BinOp::Add => &z - &y == x,
            BinOp::Sub => &z + &y == x,
            BinOp::Mul => {
                if y.is_zero() {
                    z.is_zero()
                } else {
                    &z / &y == x
                }
            }
            BinOp::Div => !y.is_zero() && &z * &y == x,
            BinOp::Pow => {
                let n = b
                    .scalar
                    .exact()
                    .and_then(|e| e.to_integer().to_i64())
                    .unwrap_or(0);
                if b.scalar.exact().is_some_and(|e| !e.is_integer()) {
                    // Fractional exponent with an exact result: (z)^q == x^p.
                    let e = b.scalar.exact().expect("exact");
                    let (p, q) = (
                        e.numer().to_i64().unwrap_or(1),
                        e.denom().to_u32().unwrap_or(1),
                    );
                    let lhs = repeat_mul(&z, i64::from(q));
                    let rhs = repeat_mul(&x, p);
                    return verdict(lhs == rhs, true, "fractional power");
                }
                let mut acc = BigRational::one();
                for _ in 0..n.unsigned_abs() {
                    acc *= &x;
                }
                if n < 0 {
                    !acc.is_zero() && &z * &acc == BigRational::one()
                } else {
                    acc == z
                }
            }
        };
        return verdict(ok, true, "inverse operation");
    }

    let (x, y, z) = (si_f(a), si_f(b), si_f(r));
    let ok = match op {
        BinOp::Add => close(z - y, x),
        BinOp::Sub => close(z + y, x),
        BinOp::Mul => close(z / y, x) || (y == 0.0 && z == 0.0),
        BinOp::Div => close(z * y, x),
        BinOp::Pow => {
            if x > 0.0 {
                close(z.ln(), y * x.ln()) || (z == 0.0 && y * x.ln() < -700.0)
            } else {
                return Check::Skipped;
            }
        }
    };
    verdict(ok, false, "inverse operation")
}

/// `x` multiplied `n` times (`n` may be negative).
fn repeat_mul(x: &BigRational, n: i64) -> BigRational {
    let mut acc = BigRational::one();
    for _ in 0..n.unsigned_abs() {
        acc *= x;
    }
    if n < 0 && !acc.is_zero() {
        acc.recip()
    } else {
        acc
    }
}

fn check_function(
    name: &str,
    args: &[Value],
    result: &Value,
    why: Option<&'static str>,
    angle: Angle,
) -> Check {
    let exact_args: Option<Vec<&BigRational>> = args.iter().map(|a| a.scalar.exact()).collect();
    if let (Some(xs), Scalar::Exact(r)) = (exact_args, &result.scalar) {
        let x = xs[0];
        match name {
            "sqrt" | "cbrt" | "root" => {
                let n = match name {
                    "sqrt" => 2,
                    "cbrt" => 3,
                    _ => xs[1].to_integer().to_i64().unwrap_or(2),
                };
                return verdict(
                    &repeat_mul(r, n) == x,
                    true,
                    "root check (result^n = argument)",
                );
            }
            "abs" => return verdict(!r.is_negative() && r * r == x * x, true, "absolute value"),
            "fact" => {
                let n = x.to_integer().to_u64().unwrap_or(0);
                let mut acc = BigInt::one();
                for i in (2..=n).rev() {
                    acc *= i;
                }
                return verdict(BigRational::from_integer(acc) == *r, true, "factorial");
            }
            "floor" => return verdict(r <= x && x < &(r + BigRational::one()), true, "floor"),
            "ceil" => return verdict(r >= x && x > &(r - BigRational::one()), true, "ceiling"),
            "min" | "max" => {
                let ok = xs.contains(&r)
                    && xs
                        .iter()
                        .all(|v| if name == "min" { r <= *v } else { r >= *v });
                return verdict(ok, true, name);
            }
            "round" => {
                let places = xs.get(1).and_then(|p| p.to_integer().to_i32()).unwrap_or(0);
                let half = BigRational::new(1.into(), 2.into())
                    * BigRational::new(1.into(), 10.into()).pow(places);
                return verdict((r - x).abs() <= half, true, "rounding");
            }
            _ => {}
        }
    }
    let floats: Vec<f64> = args.iter().map(|a| a.scalar.to_f64()).collect();
    let expected = match float_function(name, &floats, angle) {
        Some(v) => v,
        None => return Check::Skipped,
    };
    let _ = why;
    verdict(
        close(expected, result.scalar.to_f64()),
        false,
        "independent floating-point evaluation",
    )
}

/// A separate implementation of the scientific functions on `f64`.
fn float_function(name: &str, a: &[f64], angle: Angle) -> Option<f64> {
    let x = *a.first()?;
    let rad = |v: f64| {
        if angle == Angle::Degrees {
            v * std::f64::consts::PI / 180.0
        } else {
            v
        }
    };
    let unrad = |v: f64| {
        if angle == Angle::Degrees {
            v * 180.0 / std::f64::consts::PI
        } else {
            v
        }
    };
    Some(match name {
        "sqrt" => x.powf(0.5),
        "cbrt" => x.signum() * x.abs().powf(1.0 / 3.0),
        "root" => {
            let n = *a.get(1)?;
            x.signum() * x.abs().powf(1.0 / n)
        }
        "abs" => x.abs(),
        "exp" => std::f64::consts::E.powf(x),
        "ln" => x.ln(),
        "log" | "log10" => match a.get(1) {
            Some(b) => x.ln() / b.ln(),
            None => x.ln() / 10f64.ln(),
        },
        "log2" => x.ln() / 2f64.ln(),
        "sin" => rad(x).sin(),
        "cos" => rad(x).cos(),
        "tan" => rad(x).sin() / rad(x).cos(),
        "asin" => unrad((x / (1.0 - x * x).sqrt()).atan()),
        "acos" => unrad(std::f64::consts::FRAC_PI_2 - (x / (1.0 - x * x).sqrt()).atan()),
        "atan" => unrad(x.atan()),
        "sinh" => (x.exp() - (-x).exp()) / 2.0,
        "cosh" => (x.exp() + (-x).exp()) / 2.0,
        "tanh" => (x.exp() - (-x).exp()) / (x.exp() + (-x).exp()),
        "fact" => (1..=x as u64).rev().fold(1.0, |acc, i| acc * i as f64),
        "floor" => x.floor(),
        "ceil" => x.ceil(),
        "round" => {
            let s = 10f64.powi(a.get(1).copied().unwrap_or(0.0) as i32);
            (x * s).round() / s
        }
        "min" => a.iter().copied().fold(f64::INFINITY, f64::min),
        "max" => a.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        "rad" => x * std::f64::consts::PI / 180.0,
        "deg" => x * 180.0 / std::f64::consts::PI,
        _ => return None,
    })
}

/// Evaluates an expression in `f64`, with optional variable values. `None`
/// if the expression uses anything unsupported (units, matrices...).
pub fn float_eval(expr: &Expr, vars: &BTreeMap<String, f64>, env: &Env) -> Option<f64> {
    let ev = |e: &Expr| float_eval(e, vars, env);
    Some(match expr {
        Expr::Num(n) => ratio_to_f64(n),
        Expr::Approx(f) => *f,
        Expr::Ident(n) => constant_value(n).or_else(|| vars.get(n).copied())?,
        Expr::Group(e) => ev(e)?,
        Expr::Neg(e) => -ev(e)?,
        Expr::Percent(e) => ev(e)? / 100.0,
        Expr::Factorial(e) => float_function("fact", &[ev(e)?], env.angle)?,
        Expr::Call { name, args } => {
            let values: Option<Vec<f64>> = args.iter().map(ev).collect();
            float_function(name, &values?, env.angle)?
        }
        Expr::Binary { op, lhs, rhs } => {
            let a = ev(lhs)?;
            if env.auto
                && matches!(op, BinOp::Add | BinOp::Sub)
                && let Expr::Percent(p) = &**rhs
            {
                let delta = a * ev(p)? / 100.0;
                return Some(if *op == BinOp::Add {
                    a + delta
                } else {
                    a - delta
                });
            }
            let b = ev(rhs)?;
            match op {
                BinOp::Add => a + b,
                BinOp::Sub => a - b,
                BinOp::Mul => a * b,
                BinOp::Div => a / b,
                BinOp::Pow => {
                    if a < 0.0 && b.fract() != 0.0 {
                        // Odd roots of negatives are real; mirror the engine.
                        let r = b.recip();
                        if r.fract() == 0.0 && r % 2.0 != 0.0 {
                            -((-a).powf(b))
                        } else {
                            return None;
                        }
                    } else {
                        a.powf(b)
                    }
                }
            }
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{ParseOptions, parse};

    fn r(n: i64) -> BigRational {
        BigRational::from_integer(n.into())
    }

    fn v(n: i64) -> Value {
        Value::exact(r(n))
    }

    fn env() -> Env {
        Env {
            angle: Angle::Degrees,
            auto: true,
        }
    }

    #[test]
    fn inverse_checks_accept_correct_and_reject_wrong_operations() {
        let ok = |op, a, b, c| check_binary(op, &v(a), &v(b), &v(c));
        assert_eq!(ok(BinOp::Add, 2, 3, 5), Check::Exact);
        assert!(matches!(ok(BinOp::Add, 2, 3, 6), Check::Fail(_)));
        assert_eq!(ok(BinOp::Mul, 0, 3, 0), Check::Exact);
        assert!(matches!(ok(BinOp::Mul, 2, 0, 1), Check::Fail(_)));
        assert_eq!(ok(BinOp::Pow, 2, 3, 8), Check::Exact);
        assert!(matches!(ok(BinOp::Pow, 2, 3, 9), Check::Fail(_)));
        assert!(matches!(ok(BinOp::Div, 1, 0, 0), Check::Fail(_)));
        assert_eq!(ok(BinOp::Sub, 5, 3, 2), Check::Exact);
    }

    #[test]
    fn dimension_errors_are_caught() {
        let metres = Value {
            scalar: Scalar::int(2),
            unit: Some(units::Unit::of(units::lookup("m").unwrap())),
        };
        let seconds = Value {
            scalar: Scalar::int(2),
            unit: Some(units::Unit::of(units::lookup("s").unwrap())),
        };
        assert!(matches!(
            check_binary(BinOp::Add, &metres, &seconds, &metres),
            Check::Fail(_)
        ));
        let speed = Value {
            scalar: Scalar::int(1),
            unit: Some(
                units::Unit::of(units::lookup("m").unwrap())
                    .div(&units::Unit::of(units::lookup("s").unwrap())),
            ),
        };
        assert_eq!(
            check_binary(BinOp::Div, &metres, &seconds, &speed),
            Check::Exact
        );
        assert!(matches!(
            check_binary(BinOp::Mul, &metres, &seconds, &speed),
            Check::Fail(_)
        ));
    }

    #[test]
    fn tampered_answer_fails_float_cross_check() {
        let expr = parse("2 + 2", ParseOptions::default()).unwrap();
        let verdict = verify(&expr, &[], &Answer::Value(v(5)), &env());
        assert!(matches!(verdict, Verification::Failed(_)));
    }

    #[test]
    fn exact_chain_is_verified_but_approximations_are_not() {
        use crate::engine::arithmetic::simplify;
        let check = |input: &str| {
            let expr = parse(
                input,
                ParseOptions {
                    shorthand: true,
                    units: true,
                },
            )
            .unwrap();
            let s = simplify(&expr, &env()).unwrap();
            verify(&expr, &s.steps, &s.answer, &env())
        };
        assert!(matches!(check("3/4 + 2/5"), Verification::Verified(_)));
        assert!(matches!(check("sqrt(144)"), Verification::Verified(_)));
        assert!(matches!(
            check("sin(30)"),
            Verification::ApproximatelyChecked(_)
        ));
        assert!(matches!(
            check("2 * pi"),
            Verification::ApproximatelyChecked(_)
        ));
        assert!(matches!(check("5 km + 300 m"), Verification::Verified(_)));
        assert!(matches!(check("7"), Verification::Verified(_)));
    }

    #[test]
    fn function_checks_catch_wrong_results() {
        let bad = Op::Function {
            name: "sqrt".into(),
            args: vec![v(16)],
            result: v(5),
            why: None,
        };
        assert!(matches!(check_op(&bad, Angle::Degrees), Check::Fail(_)));
        let good = Op::Function {
            name: "sqrt".into(),
            args: vec![v(16)],
            result: v(4),
            why: None,
        };
        assert_eq!(check_op(&good, Angle::Degrees), Check::Exact);
        let bad_sin = Op::Function {
            name: "sin".into(),
            args: vec![v(30)],
            result: v(1),
            why: None,
        };
        assert!(matches!(check_op(&bad_sin, Angle::Degrees), Check::Fail(_)));
    }

    #[test]
    fn float_tolerance_is_relative() {
        assert!(close(1e15, 1e15 + 1.0));
        assert!(!close(1.0, 1.001));
    }

    #[test]
    fn float_eval_supports_variables() {
        let expr = parse("x^2 + 1", ParseOptions::default()).unwrap();
        let vars = BTreeMap::from([("x".to_string(), 3.0)]);
        assert_eq!(float_eval(&expr, &vars, &env()), Some(10.0));
        assert_eq!(float_eval(&expr, &BTreeMap::new(), &env()), None);
    }
}
