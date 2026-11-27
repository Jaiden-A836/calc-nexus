//! Exact arithmetic as a sequence of single-operation rewrites.
//!
//! The expression tree is reduced one operation at a time, leftmost and
//! innermost first. Tree shape already encodes operator precedence, so the
//! recorded steps are exactly the operations performed.
//!
//! Exact results are kept exact. Irrational atoms (`pi`, `sqrt(2)`) stay
//! symbolic until nothing else can be reduced; only then are they replaced by
//! floating-point values, one labelled step at a time.

use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};

use crate::config::Angle;
use crate::error::EvalError;
use crate::expr::{BinOp, Expr};
use crate::mode::is_constant;
use crate::solution::{Answer, Item, Op, Step};
use crate::units::{self, Unit};
use crate::value::{ExactPow, Scalar, Value, binary, ratio_to_f64, scalar_binary, try_pow_exact};

use super::functions;

#[derive(Debug, Clone, Copy)]
pub struct Env {
    pub angle: Angle,
    pub auto: bool,
}

#[derive(Debug)]
pub struct Simplified {
    pub steps: Vec<Step>,
    pub answer: Answer,
    /// The exact symbolic form, when the answer needed approximation.
    pub exact_form: Option<Expr>,
}

enum Reduce {
    /// Already a value.
    Value,
    /// Cannot be reduced exactly (irrational constants and results).
    Stuck,
    Done(Expr, Box<Op>),
}

pub fn constant_value(name: &str) -> Option<f64> {
    match name {
        "pi" => Some(std::f64::consts::PI),
        "e" => Some(std::f64::consts::E),
        _ => None,
    }
}

/// Silently turns `3/4` (coprime whole numbers) into the fraction 3/4, so
/// fraction input is not "evaluated" into a decimal as a first step.
pub fn fold_fractions(expr: &Expr) -> Expr {
    let f = |e: &Expr| Box::new(fold_fractions(e));
    match expr {
        Expr::Binary {
            op: BinOp::Div,
            lhs,
            rhs,
        } => {
            let (l, r) = (fold_fractions(lhs), fold_fractions(rhs));
            if let (Expr::Num(a), Expr::Num(b)) = (&l, &r)
                && a.is_integer()
                && b.is_integer()
                && !b.is_zero()
                && a.numer().gcd(b.numer()).is_one()
            {
                return Expr::Num(a / b);
            }
            Expr::binary(BinOp::Div, l, r)
        }
        Expr::Binary { op, lhs, rhs } => Expr::Binary {
            op: *op,
            lhs: f(lhs),
            rhs: f(rhs),
        },
        Expr::Group(e) => Expr::Group(f(e)),
        Expr::Neg(e) => Expr::Neg(f(e)),
        Expr::Percent(e) => Expr::Percent(f(e)),
        Expr::Factorial(e) => Expr::Factorial(f(e)),
        Expr::Convert(e, u) => Expr::Convert(f(e), u.clone()),
        Expr::Call { name, args } => Expr::Call {
            name: name.clone(),
            args: args.iter().map(fold_fractions).collect(),
        },
        other => other.clone(),
    }
}

pub fn simplify(expr: &Expr, env: &Env) -> Result<Simplified, EvalError> {
    let mut steps: Vec<Step> = Vec::new();
    let mut exact_form = None;
    // Each step owns its expression and the next step reads it back, so a long calculation
    // does not copy the whole expression twice per step.
    loop {
        let current = match steps.last() {
            Some(Step {
                item: Item::Expr(e),
                ..
            }) => e,
            _ => expr,
        };
        let (next, op) = match reduce(current, env)? {
            Reduce::Value => break,
            Reduce::Done(next, op) => (next, *op),
            Reduce::Stuck => {
                if exact_form.is_none() {
                    exact_form = Some(current.clone());
                }
                approximate_next(current, env)?.ok_or_else(|| {
                    EvalError::Unsupported("this expression cannot be evaluated".into())
                })?
            }
        };
        steps.push(Step::expr(next, op));
    }
    let mut current = match steps.last() {
        Some(Step {
            item: Item::Expr(e),
            ..
        }) => e.clone(),
        _ => expr.clone(),
    };
    if let Some(value) = current.as_value()
        && let Some((tidy, op)) = tidy_units(&value)
    {
        current = Expr::from_value(&tidy);
        steps.push(Step::expr(current.clone(), op));
    }
    let answer = match (&current, &exact_form) {
        (Expr::Ratio(a, b), _) => match (&**a, &**b) {
            (Expr::Num(a), Expr::Num(b)) => Answer::Ratio(a.to_integer(), b.to_integer()),
            _ => return Err(EvalError::Invalid("malformed ratio".into())),
        },
        (Expr::Approx(f), Some(exact)) => Answer::Symbolic {
            exact: exact.clone(),
            approx: *f,
        },
        _ => Answer::Value(
            current
                .as_value()
                .ok_or_else(|| EvalError::Invalid("result is not a number".into()))?,
        ),
    };
    Ok(Simplified {
        steps,
        answer,
        exact_form,
    })
}

/// Names compound units: `kg*m/s^2` becomes `N`, `N/kg` becomes `m/s^2`.
fn tidy_units(v: &Value) -> Option<(Value, Op)> {
    let unit = v.unit.as_ref()?;
    if unit.terms().len() < 2 || unit.is_offset_scale() {
        return None;
    }
    let derived = |s: &str| ["N", "J", "W", "Pa", "V", "ohm", "C", "F"].contains(&s);
    let all_coherent = unit.terms().iter().all(|(d, _)| d.factor().is_one());
    let has_derived = unit.terms().iter().any(|(d, _)| derived(d.symbol()));
    // mL * mol / L: two units of the same quantity cancel, so name the result plainly.
    let cancelling = unit.terms().iter().enumerate().any(|(i, (a, ea))| {
        unit.terms()
            .iter()
            .skip(i + 1)
            .any(|(b, eb)| a.dimension() == b.dimension() && ea.signum() != eb.signum())
    });
    // mph * h is a distance in miles.
    let miles = (unit.terms().len() == 2
        && unit
            .terms()
            .iter()
            .any(|(d, e)| d.symbol() == "mph" && *e == 1)
        && unit
            .terms()
            .iter()
            .any(|(d, e)| d.symbol() == "h" && *e == 1))
    .then(|| crate::units::lookup("mi").map(Unit::of))
    .flatten();
    if !(all_coherent || has_derived || cancelling || miles.is_some()) {
        return None;
    }
    let dim = unit.dim();
    let target = miles
        .or_else(|| Unit::named_coherent(&dim))
        .unwrap_or_else(|| Unit::si_base(&dim));
    if target == *unit {
        return None;
    }
    let converted = convert_value(v, &target).ok()?;
    Some((
        converted.clone(),
        Op::Convert {
            from: v.clone(),
            to: converted,
        },
    ))
}

pub fn convert_value(v: &Value, to: &Unit) -> Result<Value, EvalError> {
    let from = v.unit.as_ref().ok_or_else(|| {
        EvalError::IncompatibleUnits(
            "only a quantity with units can be converted to another unit".into(),
        )
    })?;
    let scalar = match &v.scalar {
        Scalar::Exact(x) => Scalar::Exact(units::convert(x, from, to)?),
        Scalar::Approx(f) => {
            if from.dim() != to.dim() {
                return Err(units::incompatible("convert", from, to));
            }
            if from.is_offset_scale() || to.is_offset_scale() {
                return Err(EvalError::Unsupported(
                    "approximate temperature conversion is not supported".into(),
                ));
            }
            Scalar::Approx(f * ratio_to_f64(&(from.factor() / to.factor())))
        }
    };
    Ok(Value {
        scalar,
        unit: Some(to.clone()),
    })
}

fn done(expr: Expr, op: impl Into<Box<Op>>) -> Reduce {
    Reduce::Done(expr, op.into())
}

fn wrap(expr: Expr, op: Box<Op>, rebuild: impl FnOnce(Expr) -> Expr) -> Reduce {
    done(rebuild(expr), op)
}

fn reduce(expr: &Expr, env: &Env) -> Result<Reduce, EvalError> {
    Ok(match expr {
        Expr::Num(_) | Expr::Approx(_) | Expr::Qty(..) => Reduce::Value,
        Expr::Ident(name) if is_constant(name) => Reduce::Stuck,
        Expr::Ident(name) => return Err(EvalError::UnknownName(name.clone())),
        Expr::Call { name, args } => reduce_call(name, args, env)?,
        Expr::Group(inner) => match reduce(inner, env)? {
            Reduce::Value => done((**inner).clone(), Op::Unwrap),
            Reduce::Stuck => Reduce::Stuck,
            Reduce::Done(next, op) => {
                let next = if next.is_value() {
                    next
                } else {
                    Expr::group(next)
                };
                done(next, op)
            }
        },
        Expr::Neg(inner) => match inner.as_value() {
            Some(v) => {
                let result = Value {
                    scalar: v.scalar.neg(),
                    unit: v.unit.clone(),
                };
                done(Expr::from_value(&result), Op::Neg { value: v, result })
            }
            None => match reduce(inner, env)? {
                Reduce::Done(next, op) => wrap(next, op, Expr::negated),
                other => other,
            },
        },
        Expr::Percent(inner) => match inner.as_value() {
            Some(v) => {
                let hundred = Scalar::int(100);
                let result = Value {
                    scalar: scalar_binary(BinOp::Div, &v.scalar, &hundred)?,
                    unit: v.unit.clone(),
                };
                done(Expr::from_value(&result), Op::Percent { value: v, result })
            }
            None => match reduce(inner, env)? {
                Reduce::Done(next, op) => wrap(next, op, |e| Expr::Percent(Box::new(e))),
                other => other,
            },
        },
        Expr::Factorial(inner) => match inner.as_value() {
            Some(v) => {
                let Some(x) = v.as_rational() else {
                    return Err(EvalError::Domain(
                        "factorial is only defined for whole numbers 0 or greater".into(),
                    ));
                };
                let result = Value::exact(functions::factorial(x)?);
                done(
                    Expr::from_value(&result),
                    Op::Function {
                        name: "fact".into(),
                        args: vec![v],
                        result,
                        why: None,
                    },
                )
            }
            None => match reduce(inner, env)? {
                Reduce::Done(next, op) => wrap(next, op, |e| Expr::Factorial(Box::new(e))),
                other => other,
            },
        },
        Expr::Convert(inner, unit) => match inner.as_value() {
            Some(v) => {
                let to = convert_value(&v, unit)?;
                done(Expr::from_value(&to), Op::Convert { from: v, to })
            }
            None => match reduce(inner, env)? {
                Reduce::Done(next, op) => {
                    wrap(next, op, |e| Expr::Convert(Box::new(e), unit.clone()))
                }
                other => other,
            },
        },
        Expr::Ratio(a, b) => reduce_ratio(a, b, env)?,
        Expr::Binary { op, lhs, rhs } => reduce_binary(*op, lhs, rhs, env)?,
        Expr::Eq(..) => {
            return Err(EvalError::Unsupported(
                "an equation cannot be evaluated as a number; use solve".into(),
            ));
        }
        Expr::Ineq(..) => {
            return Err(EvalError::Unsupported(
                "an inequality cannot be evaluated as a number; write it with an unknown to solve it".into(),
            ));
        }
        Expr::Vector(_) | Expr::Matrix(_) => {
            return Err(EvalError::Unsupported(
                "vectors and matrices are handled by the matrix engine".into(),
            ));
        }
        Expr::Deriv(..) | Expr::Integral(..) => {
            return Err(EvalError::Unsupported(
                "calculus expressions are handled by the calculus engine".into(),
            ));
        }
    })
}

fn reduce_ratio(a: &Expr, b: &Expr, env: &Env) -> Result<Reduce, EvalError> {
    for (i, part) in [a, b].into_iter().enumerate() {
        if !part.is_value() {
            return Ok(match reduce(part, env)? {
                Reduce::Done(next, op) => {
                    let (x, y) = if i == 0 {
                        (next, b.clone())
                    } else {
                        (a.clone(), next)
                    };
                    done(Expr::Ratio(Box::new(x), Box::new(y)), op)
                }
                other => other,
            });
        }
    }
    let (Some(x), Some(y)) = (a.as_num(), b.as_num()) else {
        return Err(EvalError::Invalid(
            "ratios are between plain exact numbers".into(),
        ));
    };
    if x.is_negative() || y.is_negative() || (x.is_zero() && y.is_zero()) || y.is_zero() {
        return Err(EvalError::Domain(
            "ratio terms must be non-negative, and the second term cannot be zero".into(),
        ));
    }
    let lcm = x.denom().lcm(y.denom());
    let (xi, yi) = (
        x.numer() * (&lcm / x.denom()),
        y.numer() * (&lcm / y.denom()),
    );
    let g: BigInt = xi.gcd(&yi);
    let (rx, ry) = (&xi / &g, &yi / &g);
    let factor = BigRational::new(lcm, g);
    if rx == *x.numer() && ry == *y.numer() && x.is_integer() && y.is_integer() {
        return Ok(Reduce::Value);
    }
    let next = Expr::Ratio(
        Box::new(Expr::Num(BigRational::from_integer(rx))),
        Box::new(Expr::Num(BigRational::from_integer(ry))),
    );
    Ok(done(
        next,
        Op::Ratio {
            a: x.clone(),
            b: y.clone(),
            factor,
        },
    ))
}

fn reduce_call(name: &str, args: &[Expr], env: &Env) -> Result<Reduce, EvalError> {
    if functions::arity(name).is_none() {
        return Err(EvalError::NotImplemented(name.to_string()));
    }
    let mut stuck = false;
    for (i, arg) in args.iter().enumerate() {
        match reduce(arg, env)? {
            Reduce::Value => {}
            Reduce::Stuck => stuck = true,
            Reduce::Done(next, op) => {
                let mut new_args = args.to_vec();
                new_args[i] = next;
                return Ok(done(
                    Expr::Call {
                        name: name.to_string(),
                        args: new_args,
                    },
                    op,
                ));
            }
        }
    }
    // Inverse trigonometry in radians: asin(1) = pi/2, atan(1) = pi/4 and so on.
    if let ([arg], Angle::Radians) = (args, env.angle)
        && let Expr::Num(v) = strip_group(arg)
    {
        let (zero, one) = (v.is_zero(), v.is_one());
        let pi = || Expr::var("pi");
        let found = match name {
            "asin" | "atan" if zero => Some(Expr::int(0)),
            "acos" if one => Some(Expr::int(0)),
            "asin" if one => Some(Expr::over(pi(), Expr::int(2))),
            "acos" if zero => Some(Expr::over(pi(), Expr::int(2))),
            "atan" if one => Some(Expr::over(pi(), Expr::int(4))),
            _ => None,
        };
        if let Some(result) = found {
            return Ok(done(
                result,
                Op::Note(format!("{name}({v}) is a standard angle in radians")),
            ));
        }
    }
    if stuck {
        // |e| and |pi| are themselves: both are positive.
        if let ([arg], "abs") = (args, name)
            && matches!(strip_group(arg), Expr::Ident(n) if n == "e" || n == "pi")
        {
            return Ok(done(
                strip_group(arg).clone(),
                Op::Note("e and pi are positive, so their absolute value is themselves".into()),
            ));
        }
        // ln(e) = 1 and ln(e^n) = n.
        if let ([arg], "ln") = (args, name) {
            let power = match strip_group(arg) {
                Expr::Ident(n) if n == "e" => Some(BigRational::one()),
                Expr::Binary {
                    op: BinOp::Pow,
                    lhs,
                    rhs,
                } if matches!(strip_group(lhs), Expr::Ident(n) if n == "e") => {
                    match strip_group(rhs) {
                        Expr::Num(n) => Some(n.clone()),
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some(n) = power {
                return Ok(done(
                    Expr::Num(n),
                    Op::Note("ln(e^n) = n, because ln undoes e^".to_string()),
                ));
            }
        }
        // sin(pi/6) and friends: a rational multiple of pi is a rational number of degrees.
        if let ([arg], Angle::Radians) = (args, env.angle)
            && let Some(q) = pi_multiple(arg)
        {
            let degrees = q.clone() * BigRational::from_integer(180.into());
            if let Some(r) = functions::trig_exact_degrees(name, &degrees)? {
                let radians = Value::approx(ratio_to_f64(&q) * std::f64::consts::PI);
                let result = Value::exact(r);
                return Ok(done(
                    Expr::from_value(&result),
                    Op::Function {
                        name: name.to_string(),
                        args: vec![radians],
                        result,
                        why: Some("multiple of pi"),
                    },
                ));
            }
        }
        return Ok(Reduce::Stuck);
    }
    let values: Vec<Value> = args
        .iter()
        .map(|a| a.as_value().expect("all arguments are values"))
        .collect();
    let any_approx = values.iter().any(|v| !v.is_exact());
    if any_approx {
        let result = functions::float_value(name, &values, env.angle)?;
        return Ok(done(
            Expr::from_value(&result),
            Op::Function {
                name: name.to_string(),
                args: values,
                result,
                why: None,
            },
        ));
    }
    Ok(match functions::exact(name, &values, env.angle)? {
        Some((result, why)) => done(
            Expr::from_value(&result),
            Op::Function {
                name: name.to_string(),
                args: values,
                result,
                why,
            },
        ),
        None => simplify_surd(name, &values).unwrap_or(Reduce::Stuck),
    })
}

/// If `expr` is a rational multiple of pi, returns that multiple.
pub fn pi_multiple(expr: &Expr) -> Option<BigRational> {
    match expr {
        Expr::Ident(n) if n == "pi" => Some(BigRational::one()),
        Expr::Group(e) => pi_multiple(e),
        Expr::Neg(e) => pi_multiple(e).map(|q| -q),
        Expr::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } => match (&**lhs, &**rhs) {
            (Expr::Num(n), r) => pi_multiple(r).map(|q| q * n),
            (l, Expr::Num(n)) => pi_multiple(l).map(|q| q * n),
            _ => None,
        },
        Expr::Binary {
            op: BinOp::Div,
            lhs,
            rhs,
        } => match &**rhs {
            Expr::Num(n) if !n.is_zero() => pi_multiple(lhs).map(|q| q / n),
            _ => None,
        },
        _ => None,
    }
}

fn reduce_binary(op: BinOp, lhs: &Expr, rhs: &Expr, env: &Env) -> Result<Reduce, EvalError> {
    let rebuild = |l: Expr, r: Expr| Expr::binary(op, l, r);
    let mut stuck = false;
    match reduce(lhs, env)? {
        Reduce::Done(next, step) => return Ok(done(rebuild(next, rhs.clone()), step)),
        Reduce::Stuck => stuck = true,
        Reduce::Value => {}
    }

    // Auto: `base +/- p%` means `base +/- (p% of base)`.
    if env.auto
        && matches!(op, BinOp::Add | BinOp::Sub)
        && let (Some(base), Expr::Percent(inner)) = (lhs.as_value(), rhs)
        && let Some(percent) = inner.as_value()
    {
        let hundred = Scalar::int(100);
        let fraction = scalar_binary(BinOp::Div, &percent.scalar, &hundred)?;
        let delta = Value {
            scalar: scalar_binary(BinOp::Mul, &base.scalar, &fraction)?,
            unit: base.unit.clone(),
        };
        let add = op == BinOp::Add;
        let result = binary(op, &base, &delta)?;
        let step = Op::PercentAdjust {
            base: base.clone(),
            percent,
            add,
            delta: delta.clone(),
            result,
        };
        return Ok(done(
            rebuild(Expr::from_value(&base), Expr::from_value(&delta)),
            step,
        ));
    }

    match reduce(rhs, env)? {
        Reduce::Done(next, step) => return Ok(done(rebuild(lhs.clone(), next), step)),
        Reduce::Stuck => stuck = true,
        Reduce::Value => {}
    }
    if stuck {
        return Ok(stuck_identity(op, lhs, rhs).unwrap_or(Reduce::Stuck));
    }

    let not_number = || EvalError::Invalid("a ratio cannot be used in arithmetic".into());
    let a = lhs.as_value().ok_or_else(not_number)?;
    let b = rhs.as_value().ok_or_else(not_number)?;

    // Compatible but different units: convert the right operand first.
    if matches!(op, BinOp::Add | BinOp::Sub)
        && let (Some(ua), Some(ub)) = (&a.unit, &b.unit)
        && ua != ub
        && ua.dim() == ub.dim()
        && !ua.is_offset_scale()
        && !ub.is_offset_scale()
    {
        let to = convert_value(&b, ua)?;
        return Ok(done(
            rebuild(lhs.clone(), Expr::from_value(&to)),
            Op::Convert { from: b, to },
        ));
    }

    if op == BinOp::Pow
        && a.unit.is_none()
        && let (Scalar::Exact(x), Scalar::Exact(y)) = (&a.scalar, &b.scalar)
        && matches!(try_pow_exact(x, y)?, ExactPow::Irrational)
    {
        return Ok(Reduce::Stuck);
    }

    let result = binary(op, &a, &b)?;
    let next = Expr::from_value(&result);
    Ok(done(
        next,
        Op::Binary {
            op,
            lhs: a,
            rhs: b,
            result,
        },
    ))
}

/// Identities that hold even when one operand is an irrational atom: `e^0 = 1`, `1 * pi = pi`.
fn stuck_identity(op: BinOp, lhs: &Expr, rhs: &Expr) -> Option<Reduce> {
    let is =
        |e: &Expr, n: i64| matches!(e, Expr::Num(x) if *x == BigRational::from_integer(n.into()));
    let note = |text: &str| Op::Note(text.to_string());
    match op {
        BinOp::Pow if is(rhs, 0) => Some(done(
            Expr::int(1),
            note("Any non-zero value to the power 0 is 1"),
        )),
        BinOp::Pow if is(rhs, 1) => Some(done(lhs.clone(), note("A power of 1 changes nothing"))),
        BinOp::Mul if is(lhs, 0) || is(rhs, 0) => {
            Some(done(Expr::int(0), note("Anything times 0 is 0")))
        }
        BinOp::Mul if is(lhs, 1) => {
            Some(done(rhs.clone(), note("Multiplying by 1 changes nothing")))
        }
        BinOp::Mul if is(rhs, 1) => {
            Some(done(lhs.clone(), note("Multiplying by 1 changes nothing")))
        }
        BinOp::Div if is(rhs, 1) => Some(done(lhs.clone(), note("Dividing by 1 changes nothing"))),
        BinOp::Pow if let (Some(a), Expr::Num(n)) = (sqrt_radicand(lhs), strip_group(rhs)) => {
            // (sqrt a)^n = a^(n/2), keeping one sqrt a when n is odd.
            let n = n.is_integer().then(|| n.to_integer())?;
            let n = usize::try_from(n).ok().filter(|n| (2..=1000).contains(n))?;
            let power = num_traits::pow::pow(a.clone(), n / 2);
            let text = |r: &BigRational| crate::render::rational_text(r, true);
            let (value, how) = if n % 2 == 0 {
                (
                    Expr::Num(power.clone()),
                    format!(
                        "(√{})^{n} = {}^{} = {}",
                        text(&a),
                        text(&a),
                        n / 2,
                        text(&power)
                    ),
                )
            } else {
                (
                    Expr::times(
                        Expr::Num(power.clone()),
                        Expr::call("sqrt", vec![Expr::Num(a.clone())]),
                    ),
                    format!(
                        "(√{})^{n} = {}^{} x √{}",
                        text(&a),
                        text(&a),
                        n / 2,
                        text(&a)
                    ),
                )
            };
            Some(done(value, Op::Note(how.replace(" x ", " × "))))
        }
        BinOp::Mul | BinOp::Div | BinOp::Add | BinOp::Sub
            if let Some(step) = surd_arithmetic(op, lhs, rhs) =>
        {
            Some(step)
        }
        BinOp::Add if is(lhs, 0) => Some(done(rhs.clone(), note("Adding 0 changes nothing"))),
        BinOp::Add | BinOp::Sub if is(rhs, 0) => Some(done(
            lhs.clone(),
            note("Adding or subtracting 0 changes nothing"),
        )),
        _ => None,
    }
}

fn strip_group(e: &Expr) -> &Expr {
    match e {
        Expr::Group(inner) => strip_group(inner),
        other => other,
    }
}

/// `(coefficient, radicand)` for `k * sqrt(m)` or `sqrt(m)` with positive rational `m`.
fn surd_parts(e: &Expr) -> Option<(BigRational, BigRational)> {
    if let Some(m) = sqrt_radicand(e) {
        return Some((BigRational::one(), m));
    }
    match strip_group(e) {
        Expr::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } => match (strip_group(lhs), sqrt_radicand(rhs)) {
            (Expr::Num(k), Some(m)) => Some((k.clone(), m)),
            _ => None,
        },
        _ => None,
    }
}

fn surd_expr(coefficient: BigRational, radicand: BigRational) -> Expr {
    let root = Expr::call("sqrt", vec![Expr::Num(radicand)]);
    if coefficient.is_zero() {
        Expr::int(0)
    } else if coefficient.is_one() {
        root
    } else {
        Expr::times(Expr::Num(coefficient), root)
    }
}

/// Arithmetic on surds with the same radicand, and on a surd and a plain number:
/// `3√2 × 2 = 6√2`, `5√2 ÷ 5 = √2`, `2√3 + √3 = 3√3`, `√2 × √2 = 2`.
fn surd_arithmetic(op: BinOp, lhs: &Expr, rhs: &Expr) -> Option<Reduce> {
    let text = |r: &BigRational| crate::render::rational_text(r, true);
    let number = |e: &Expr| match strip_group(e) {
        Expr::Num(n) => Some(n.clone()),
        _ => None,
    };
    let note = |how: String| Op::Note(how);
    // `3 × √2` is already in its simplest form.
    if op == BinOp::Mul && matches!(strip_group(lhs), Expr::Num(_)) && sqrt_radicand(rhs).is_some()
    {
        return None;
    }
    match (surd_parts(lhs), surd_parts(rhs), number(lhs), number(rhs)) {
        (Some((k, m)), None, _, Some(c)) if op == BinOp::Mul => Some(done(
            surd_expr(&k * &c, m.clone()),
            note(format!(
                "Multiply the number in front of √{}: {} × {} = {}",
                text(&m),
                text(&k),
                text(&c),
                text(&(&k * &c))
            )),
        )),
        (None, Some((k, m)), Some(c), _) if op == BinOp::Mul => Some(done(
            surd_expr(&k * &c, m.clone()),
            note(format!(
                "Multiply the number in front of √{}: {} × {} = {}",
                text(&m),
                text(&c),
                text(&k),
                text(&(&k * &c))
            )),
        )),
        (Some((k, m)), None, _, Some(c)) if op == BinOp::Div && !c.is_zero() => Some(done(
            surd_expr(&k / &c, m.clone()),
            note(format!(
                "Divide the number in front of √{}: {} ÷ {} = {}",
                text(&m),
                text(&k),
                text(&c),
                text(&(&k / &c))
            )),
        )),
        (Some((k1, m1)), Some((k2, m2)), _, _) if m1 == m2 => match op {
            BinOp::Mul => {
                let value = &k1 * &k2 * &m1;
                Some(done(
                    Expr::Num(value.clone()),
                    note(format!(
                        "√{m} × √{m} = {m}, so the product is {} × {} × {m} = {}",
                        text(&k1),
                        text(&k2),
                        text(&value),
                        m = text(&m1)
                    )),
                ))
            }
            BinOp::Add | BinOp::Sub => {
                let k = if op == BinOp::Add {
                    &k1 + &k2
                } else {
                    &k1 - &k2
                };
                Some(done(
                    surd_expr(k.clone(), m1.clone()),
                    note(format!(
                        "Like surds: ({} {} {})√{} = {}√{}",
                        text(&k1),
                        if op == BinOp::Add { "+" } else { "−" },
                        text(&k2),
                        text(&m1),
                        text(&k),
                        text(&m1)
                    )),
                ))
            }
            BinOp::Div if !k2.is_zero() => Some(done(
                Expr::Num(&k1 / &k2),
                note(format!(
                    "√{} ÷ √{} = 1, so the quotient is {} ÷ {}",
                    text(&m1),
                    text(&m1),
                    text(&k1),
                    text(&k2)
                )),
            )),
            _ => None,
        },
        _ => None,
    }
}

/// `a` for an irrational atom `sqrt(a)` with a positive rational `a`.
fn sqrt_radicand(e: &Expr) -> Option<BigRational> {
    match strip_group(e) {
        Expr::Call { name, args } if name == "sqrt" && args.len() == 1 => {
            match strip_group(&args[0]) {
                Expr::Num(a) if a.is_positive() => Some(a.clone()),
                _ => None,
            }
        }
        _ => None,
    }
}

/// `sqrt(n)` of a rational that is not a perfect square, rewritten as `k * sqrt(m)` with the
/// square factors taken out (`sqrt(8) = 2 * sqrt(2)`, `sqrt(1/2) = 1/2 * sqrt(2)`).
fn simplify_surd(name: &str, args: &[Value]) -> Option<Reduce> {
    if name != "sqrt" || args.len() != 1 || args[0].unit.is_some() {
        return None;
    }
    let Scalar::Exact(x) = &args[0].scalar else {
        return None;
    };
    if !x.is_positive() {
        return None;
    }
    let (p, q) = (x.numer(), x.denom());
    let (k, m) = super::equation::split_square(&(p * q));
    if m.is_one() || (k.is_one() && q.is_one()) {
        return None;
    }
    let coefficient = BigRational::new(k.clone(), q.clone());
    let text = crate::render::rational_text;
    let how = if q.is_one() {
        format!(
            "√{x_text} has the square factor {k}^2, so √{x_text} = {k} × √{m}",
            x_text = text(x, true)
        )
    } else {
        format!(
            "√{} = √({} × {}) ÷ {q} = {} × √{m}",
            text(x, true),
            p,
            q,
            text(&coefficient, true)
        )
    };
    let root = Expr::call("sqrt", vec![Expr::Num(BigRational::from_integer(m))]);
    let next = if coefficient.is_one() {
        root
    } else {
        Expr::times(Expr::Num(coefficient), root)
    };
    Some(done(next, Op::Note(how)))
}

/// Replaces the leftmost remaining irrational atom with its floating-point value.
fn approximate_next(expr: &Expr, env: &Env) -> Result<Option<(Expr, Op)>, EvalError> {
    let atom = |value: f64| {
        Some((
            Expr::Approx(value),
            Op::Approximate {
                atom: expr.clone(),
                value,
            },
        ))
    };
    Ok(match expr {
        Expr::Ident(name) => constant_value(name).and_then(atom),
        Expr::Call { name, args } => {
            for (i, arg) in args.iter().enumerate() {
                if let Some((next, op)) = approximate_next(arg, env)? {
                    let mut new_args = args.clone();
                    new_args[i] = next;
                    return Ok(Some((
                        Expr::Call {
                            name: name.clone(),
                            args: new_args,
                        },
                        op,
                    )));
                }
            }
            let values: Option<Vec<Value>> = args.iter().map(Expr::as_value).collect();
            match values {
                Some(values) => {
                    let result = functions::float_value(name, &values, env.angle)?;
                    return Ok(Some((
                        Expr::from_value(&result),
                        Op::Approximate {
                            atom: expr.clone(),
                            value: result.scalar.to_f64(),
                        },
                    )));
                }
                None => None,
            }
        }
        Expr::Binary { op, lhs, rhs } => {
            if let Some((next, step)) = approximate_next(lhs, env)? {
                return Ok(Some((Expr::binary(*op, next, (**rhs).clone()), step)));
            }
            if let Some((next, step)) = approximate_next(rhs, env)? {
                return Ok(Some((Expr::binary(*op, (**lhs).clone(), next), step)));
            }
            match (op, lhs.as_value(), rhs.as_value()) {
                (BinOp::Pow, Some(a), Some(b)) => {
                    let value = crate::value::float_pow(a.scalar.to_f64(), b.scalar.to_f64())?;
                    atom(value)
                }
                _ => None,
            }
        }
        Expr::Group(e) => approximate_next(e, env)?.map(|(n, o)| (Expr::group(n), o)),
        Expr::Neg(e) => approximate_next(e, env)?.map(|(n, o)| (Expr::negated(n), o)),
        Expr::Percent(e) => approximate_next(e, env)?.map(|(n, o)| (Expr::Percent(Box::new(n)), o)),
        Expr::Factorial(e) => {
            approximate_next(e, env)?.map(|(n, o)| (Expr::Factorial(Box::new(n)), o))
        }
        Expr::Convert(e, u) => {
            approximate_next(e, env)?.map(|(n, o)| (Expr::Convert(Box::new(n), u.clone()), o))
        }
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{ParseOptions, parse};

    fn r(n: i64, d: i64) -> BigRational {
        BigRational::new(n.into(), d.into())
    }

    fn env(auto: bool) -> Env {
        Env {
            angle: Angle::Degrees,
            auto,
        }
    }

    fn run_with(input: &str, e: Env) -> Result<Simplified, EvalError> {
        let expr = parse(
            input,
            ParseOptions {
                shorthand: e.auto,
                units: true,
            },
        )
        .unwrap();
        simplify(&expr, &e)
    }

    fn run(input: &str, auto: bool) -> Result<Simplified, EvalError> {
        run_with(input, env(auto))
    }

    fn exact(input: &str, auto: bool) -> BigRational {
        match run(input, auto).unwrap().answer {
            Answer::Value(v) => v.as_rational().expect("exact plain number").clone(),
            other => panic!("expected an exact number, got {other:?}"),
        }
    }

    fn approx(input: &str) -> f64 {
        match run(input, true).unwrap().answer {
            Answer::Symbolic { approx, .. } => approx,
            Answer::Value(v) => v.scalar.to_f64(),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn follows_order_of_operations() {
        let s = run("2 + 3 * 4", false).unwrap();
        assert_eq!(s.steps.len(), 2);
        assert!(matches!(&s.steps[0].op, Op::Binary { op: BinOp::Mul, .. }));
        assert!(matches!(&s.steps[1].op, Op::Binary { op: BinOp::Add, .. }));
        assert_eq!(exact("2 + 3 * 4", false), r(14, 1));
    }

    #[test]
    fn parentheses_first_and_collapse() {
        let s = run("(2 + 3) * 4", false).unwrap();
        assert_eq!(exact("(2 + 3) * 4", false), r(20, 1));
        assert_eq!(
            s.steps[0].item,
            crate::solution::Item::Expr(parse("5 * 4", ParseOptions::default()).unwrap())
        );
    }

    #[test]
    fn fractions_and_decimals_stay_exact() {
        assert_eq!(exact("1/2 + 1/3", false), r(5, 6));
        assert_eq!(exact("3/4 + 2/5", false), r(23, 20));
        assert_eq!(exact("0.1 + 0.2", false), r(3, 10));
        assert_eq!(exact("-3.5 * 2", false), r(-7, 1));
    }

    #[test]
    fn powers() {
        assert_eq!(exact("2^10", false), r(1024, 1));
        assert_eq!(exact("2^-2", false), r(1, 4));
        assert_eq!(exact("-3^2", false), r(-9, 1));
        assert_eq!(exact("(2/3)^2", false), r(4, 9));
        assert_eq!(exact("4^0.5", false), r(2, 1));
        assert_eq!(exact("8^(1/3)", false), r(2, 1));
    }

    #[test]
    fn domain_errors() {
        assert_eq!(run("1/0", false).unwrap_err(), EvalError::DivisionByZero);
        assert_eq!(
            run("1/(2-2)", false).unwrap_err(),
            EvalError::DivisionByZero
        );
        assert_eq!(run("0^0", false).unwrap_err(), EvalError::ZeroToZero);
        assert_eq!(run("0^-1", false).unwrap_err(), EvalError::ZeroToNegative);
        assert!(matches!(
            run("2^99999", false),
            Err(EvalError::ExponentTooLarge(_))
        ));
        assert!(run("(-4)^0.5", false).is_err());
        assert!(run("sqrt(-1)", false).is_err());
        assert!(run("ln(0)", false).is_err());
        assert!(run("(-1)!", false).is_err());
    }

    #[test]
    fn percent_depends_on_auto() {
        assert_eq!(exact("200 + 10%", true), r(220, 1));
        assert_eq!(exact("200 - 10%", true), r(180, 1));
        assert_eq!(exact("200 + 10%", false), r(2001, 10));
        assert_eq!(exact("20% of 50", true), r(10, 1));
        assert_eq!(exact("15% of 850", true), r(255, 2));
        assert_eq!(exact("50%", false), r(1, 2));
    }

    #[test]
    fn single_value_has_no_steps() {
        let s = run("7", false).unwrap();
        assert!(s.steps.is_empty());
    }

    #[test]
    fn scientific_functions_exact_and_symbolic() {
        assert_eq!(exact("sqrt(144)", true), r(12, 1));
        assert_eq!(exact("sin(30)", true), r(1, 2));
        assert_eq!(exact("log(100)", true), r(2, 1));
        assert_eq!(exact("5!", true), r(120, 1));
        assert_eq!(exact("1.5e3 + 500", true), r(2000, 1));
        let s = run("sqrt(144) + 2 * pi", true).unwrap();
        let Answer::Symbolic { exact, approx } = s.answer else {
            panic!("symbolic expected")
        };
        assert!((approx - (12.0 + 2.0 * std::f64::consts::PI)).abs() < 1e-12);
        assert!(exact.names().contains(&"pi"));
        assert!(
            s.steps
                .iter()
                .any(|st| matches!(st.op, Op::Approximate { .. }))
        );
    }

    #[test]
    fn irrational_results_stay_exact_until_approximated() {
        let s = run("sqrt(2)", true).unwrap();
        assert!(matches!(&s.exact_form, Some(Expr::Call { name, .. }) if name == "sqrt"));
        assert!((approx("sqrt(2)") - 2f64.sqrt()).abs() < 1e-12);
        assert!((approx("2^0.5") - 2f64.sqrt()).abs() < 1e-12);
        assert!((approx("ln(10)") - 10f64.ln()).abs() < 1e-12);
        assert!((approx("sin(1)") - 1f64.to_radians().sin()).abs() < 1e-12);
    }

    #[test]
    fn angle_unit_is_applied_consistently() {
        let radians = Env {
            angle: Angle::Radians,
            auto: true,
        };
        let value = |input: &str| match run_with(input, radians).unwrap().answer {
            Answer::Value(v) => v.scalar.to_f64(),
            Answer::Symbolic { approx, .. } => approx,
            other => panic!("unexpected {other:?}"),
        };
        assert!((value("sin(1)") - 1f64.sin()).abs() < 1e-12);
        assert!((value("cos(0)") - 1.0).abs() < 1e-12);
        // Exact special values come from recognising multiples of pi.
        let s = run_with("sin(pi/6)", radians).unwrap();
        assert!(matches!(s.answer, Answer::Value(v) if v.as_rational() == Some(&r(1, 2))));
        let s = run_with("cos(pi)", radians).unwrap();
        assert!(matches!(s.answer, Answer::Value(v) if v.as_rational() == Some(&r(-1, 1))));
        assert!((value("asin(1)") - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    }

    #[test]
    fn ratios_reduce_to_lowest_terms() {
        let s = run("12:8", true).unwrap();
        assert!(matches!(&s.answer, Answer::Ratio(a, b) if *a == 3.into() && *b == 2.into()));
        let s = run("0.5:2", true).unwrap();
        assert!(matches!(&s.answer, Answer::Ratio(a, b) if *a == 1.into() && *b == 4.into()));
        assert!(run("3:0", true).is_err());
        assert!(run("(3:4) + 1", true).is_err());
    }

    #[test]
    fn units_convert_and_combine() {
        let q = |input: &str| match run(input, true).unwrap().answer {
            Answer::Value(v) => (
                v.scalar.exact().cloned().unwrap(),
                v.unit.unwrap().display(false),
            ),
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(q("5 km to m"), (r(5000, 1), "m".into()));
        assert_eq!(q("5 km + 300 m"), (r(53, 10), "km".into()));
        assert_eq!(q("10 m / 2 s"), (r(5, 1), "m/s".into()));
        assert_eq!(q("5 kg * 2 m/s^2"), (r(10, 1), "N".into()));
        assert_eq!(q("10 N / 5 kg"), (r(2, 1), "m/s^2".into()));
        assert_eq!(q("100 degC to degF"), (r(212, 1), "degF".into()));
        assert_eq!(q("60 mph to kph").1, "kph");
        assert!(matches!(
            run("5 m + 3 s", true),
            Err(EvalError::IncompatibleUnits(_))
        ));
        assert!(matches!(
            run("5 kg to m", true),
            Err(EvalError::IncompatibleUnits(_))
        ));
        assert!(matches!(
            run("5 m + 3", true),
            Err(EvalError::IncompatibleUnits(_))
        ));
    }
}
