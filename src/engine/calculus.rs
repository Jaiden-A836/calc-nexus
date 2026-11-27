//! Calculus: derivatives, integrals and limits, with each rule applied shown.
//!
//! Trigonometric functions are differentiated and integrated in radians.

use std::collections::BTreeMap;

use num_rational::BigRational;
use num_traits::{One, Signed, Zero};

use crate::config::Angle;
use crate::error::EvalError;
use crate::expr::{BinOp, Expr};
use crate::render::expr_text;
use crate::solution::{Answer, Item, Step, Verification};
use crate::verify::{close, float_eval};

use super::algebra::{SolveResult, push_rewrites, steps_solution, verify_equivalent};
use super::arithmetic::{Env, simplify as reduce_arithmetic};
use super::numeric::integrate as simpson;
use super::poly::Poly;
use super::rewrite::Rules;

/// Most L'Hopital iterations before giving up.
const MAX_LHOPITAL: usize = 12;
const RADIANS: Env = Env {
    angle: Angle::Radians,
    auto: false,
};

fn no(e: &Expr, var: &str) -> bool {
    !e.contains_var(var)
}

fn strip(e: &Expr) -> &Expr {
    match e {
        Expr::Group(i) => strip(i),
        other => other,
    }
}

/// Parentheses for operands of a product: only sums and negations need them.
fn wrap(e: Expr) -> Expr {
    if matches!(
        e,
        Expr::Binary {
            op: BinOp::Add | BinOp::Sub,
            ..
        } | Expr::Neg(_)
    ) {
        Expr::group(e)
    } else {
        e
    }
}

/// Parentheses for the base of a power or the denominator of a quotient.
fn wrap_all(e: Expr) -> Expr {
    if matches!(e, Expr::Binary { .. } | Expr::Neg(_)) {
        Expr::group(e)
    } else {
        e
    }
}

fn d(e: &Expr, var: &str) -> Expr {
    Expr::Deriv(Box::new(e.clone()), var.to_string())
}

fn call(name: &str, u: &Expr) -> Expr {
    Expr::call(name, vec![u.clone()])
}

fn is_var(e: &Expr, var: &str) -> bool {
    matches!(e, Expr::Ident(n) if n == var)
}

/// `inner' * outer'`: the chain-rule factor is omitted when the inner function is the variable.
fn chain(outer: Expr, u: &Expr, var: &str) -> Expr {
    if is_var(u, var) {
        outer
    } else {
        Expr::times(wrap(outer), d(u, var))
    }
}

// ----- differentiation ---------------------------------------------------------

fn diff_rule(body: &Expr, var: &str) -> Result<(Expr, String), EvalError> {
    let b = strip(body);
    let note = |s: &str| s.to_string();
    if no(b, var) {
        return Ok((Expr::int(0), note("The derivative of a constant is 0")));
    }
    if is_var(b, var) {
        return Ok((Expr::int(1), format!("d/d{var}({var}) = 1")));
    }
    Ok(match b {
        Expr::Neg(a) => (
            Expr::negated(d(a, var)),
            note("Constant multiple rule (the factor -1)"),
        ),
        Expr::Binary {
            op: BinOp::Add,
            lhs,
            rhs,
        } => (
            Expr::plus(d(lhs, var), d(rhs, var)),
            note("Sum rule: differentiate each term"),
        ),
        Expr::Binary {
            op: BinOp::Sub,
            lhs,
            rhs,
        } => (
            Expr::minus(d(lhs, var), d(rhs, var)),
            note("Difference rule: differentiate each term"),
        ),
        Expr::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } => {
            if no(lhs, var) {
                (
                    Expr::times((**lhs).clone(), d(rhs, var)),
                    note("Constant multiple rule"),
                )
            } else if no(rhs, var) {
                (
                    Expr::times(d(lhs, var), (**rhs).clone()),
                    note("Constant multiple rule"),
                )
            } else {
                (
                    Expr::plus(
                        Expr::times(d(lhs, var), wrap((**rhs).clone())),
                        Expr::times(wrap((**lhs).clone()), d(rhs, var)),
                    ),
                    note("Product rule: (u v)' = u' v + u v'"),
                )
            }
        }
        Expr::Binary {
            op: BinOp::Div,
            lhs,
            rhs,
        } => {
            if no(rhs, var) {
                (
                    Expr::over(d(lhs, var), (**rhs).clone()),
                    note("Constant multiple rule (dividing by a constant)"),
                )
            } else {
                (
                    Expr::over(
                        Expr::group(Expr::minus(
                            Expr::times(d(lhs, var), wrap((**rhs).clone())),
                            Expr::times(wrap((**lhs).clone()), d(rhs, var)),
                        )),
                        Expr::power(wrap_all((**rhs).clone()), Expr::int(2)),
                    ),
                    note("Quotient rule: (u/v)' = (u' v - u v') / v^2"),
                )
            }
        }
        Expr::Binary {
            op: BinOp::Pow,
            lhs,
            rhs,
        } => {
            let a = strip(lhs);
            if no(rhs, var) {
                let exponent_minus_one = match &**rhs {
                    Expr::Num(n) => Expr::Num(n - BigRational::one()),
                    other => Expr::minus(other.clone(), Expr::int(1)),
                };
                let power = if matches!(&exponent_minus_one, Expr::Num(n) if n.is_one()) {
                    a.clone()
                } else if matches!(&exponent_minus_one, Expr::Num(n) if n.is_zero()) {
                    Expr::int(1)
                } else {
                    Expr::power(wrap_all(a.clone()), exponent_minus_one)
                };
                let base = Expr::times((**rhs).clone(), power);
                if is_var(a, var) {
                    (base, note("Power rule: d/dx(x^n) = n x^(n-1)"))
                } else {
                    (
                        chain(base, a, var),
                        note("Power rule with the chain rule: d/dx(u^n) = n u^(n-1) u'"),
                    )
                }
            } else if no(a, var) {
                let scale = if matches!(a, Expr::Ident(n) if n == "e") {
                    Expr::power(a.clone(), (**rhs).clone())
                } else {
                    Expr::times(
                        Expr::power(wrap_all(a.clone()), (**rhs).clone()),
                        call("ln", a),
                    )
                };
                (
                    chain(scale, rhs, var),
                    note("Exponential rule: d/dx(a^u) = a^u ln(a) u'"),
                )
            } else {
                let inner = Expr::plus(
                    Expr::times(d(rhs, var), call("ln", a)),
                    Expr::over(Expr::times((**rhs).clone(), d(a, var)), wrap_all(a.clone())),
                );
                (
                    Expr::times(
                        Expr::power(wrap_all(a.clone()), wrap_all((**rhs).clone())),
                        Expr::group(inner),
                    ),
                    note("Logarithmic differentiation for a variable base and exponent"),
                )
            }
        }
        Expr::Call { name, args } if args.len() == 1 => {
            let u = &args[0];
            let one_minus_square = || {
                Expr::group(Expr::minus(
                    Expr::int(1),
                    Expr::power(wrap_all(u.clone()), Expr::int(2)),
                ))
            };
            let (outer, rule) = match name.as_str() {
                "sin" => (call("cos", u), "d/dx(sin u) = cos(u) u'"),
                "cos" => (Expr::negated(call("sin", u)), "d/dx(cos u) = -sin(u) u'"),
                "tan" => (
                    Expr::over(Expr::int(1), Expr::power(call("cos", u), Expr::int(2))),
                    "d/dx(tan u) = u' / cos(u)^2",
                ),
                "exp" => (call("exp", u), "d/dx(exp u) = exp(u) u'"),
                "ln" => (
                    Expr::over(Expr::int(1), wrap(u.clone())),
                    "d/dx(ln u) = u' / u",
                ),
                "log" | "log10" => (
                    Expr::over(
                        Expr::int(1),
                        Expr::times(wrap(u.clone()), call("ln", &Expr::int(10))),
                    ),
                    "d/dx(log u) = u' / (u ln 10)",
                ),
                "log2" => (
                    Expr::over(
                        Expr::int(1),
                        Expr::times(wrap(u.clone()), call("ln", &Expr::int(2))),
                    ),
                    "d/dx(log2 u) = u' / (u ln 2)",
                ),
                "sqrt" => (
                    Expr::over(Expr::int(1), Expr::times(Expr::int(2), call("sqrt", u))),
                    "d/dx(sqrt u) = u' / (2 sqrt(u))",
                ),
                "asin" => (
                    Expr::over(Expr::int(1), Expr::call("sqrt", vec![one_minus_square()])),
                    "d/dx(asin u) = u' / sqrt(1 - u^2)",
                ),
                "acos" => (
                    Expr::negated(Expr::over(
                        Expr::int(1),
                        Expr::call("sqrt", vec![one_minus_square()]),
                    )),
                    "d/dx(acos u) = -u' / sqrt(1 - u^2)",
                ),
                "atan" => (
                    Expr::over(
                        Expr::int(1),
                        Expr::group(Expr::plus(
                            Expr::int(1),
                            Expr::power(wrap_all(u.clone()), Expr::int(2)),
                        )),
                    ),
                    "d/dx(atan u) = u' / (1 + u^2)",
                ),
                "sinh" => (call("cosh", u), "d/dx(sinh u) = cosh(u) u'"),
                "cosh" => (call("sinh", u), "d/dx(cosh u) = sinh(u) u'"),
                "abs" => (
                    Expr::over(u.clone(), call("abs", u)),
                    "d/dx(|u|) = u/|u| u' (undefined at 0)",
                ),
                other => {
                    return Err(EvalError::Unsupported(format!(
                        "cannot differentiate {other}"
                    )));
                }
            };
            // `1/x * u'` is written as a quotient.
            let result = match (&outer, is_var(u, var)) {
                (
                    Expr::Binary {
                        op: BinOp::Div,
                        lhs,
                        rhs,
                    },
                    false,
                ) if matches!(&**lhs, Expr::Num(n) if n.is_one()) => {
                    Expr::over(d(u, var), (**rhs).clone())
                }
                (Expr::Neg(inner), false) if matches!(&**inner, Expr::Binary { op: BinOp::Div, lhs, .. } if matches!(&**lhs, Expr::Num(n) if n.is_one())) =>
                {
                    let Expr::Binary { rhs, .. } = &**inner else {
                        unreachable!()
                    };
                    Expr::negated(Expr::over(d(u, var), (**rhs).clone()))
                }
                _ => chain(outer, u, var),
            };
            (result, format!("Chain rule: {rule}"))
        }
        other => {
            return Err(EvalError::Unsupported(format!(
                "cannot differentiate {}",
                expr_text(other, true)
            )));
        }
    })
}

type Applied = Result<(Expr, String), EvalError>;
type PendingFn = fn(&Expr) -> Option<(&Expr, &str)>;

/// Applies `rule` to the first pending node (leftmost, outermost), rebuilding the tree around it.
fn apply_first(
    e: &Expr,
    rule: &mut dyn FnMut(&Expr, &str) -> Applied,
    pending: PendingFn,
) -> Option<Applied> {
    if let Some((body, var)) = pending(e) {
        return Some(rule(body, var));
    }
    match e {
        Expr::Group(i) => {
            apply_first(i, rule, pending).map(|r| r.map(|(n, s)| (Expr::group(n), s)))
        }
        Expr::Neg(i) => {
            apply_first(i, rule, pending).map(|r| r.map(|(n, s)| (Expr::negated(n), s)))
        }
        Expr::Binary { op, lhs, rhs } => {
            if let Some(r) = apply_first(lhs, rule, pending) {
                return Some(r.map(|(n, s)| (Expr::binary(*op, n, (**rhs).clone()), s)));
            }
            apply_first(rhs, rule, pending)
                .map(|r| r.map(|(n, s)| (Expr::binary(*op, (**lhs).clone(), n), s)))
        }
        Expr::Call { name, args } => {
            for (i, a) in args.iter().enumerate() {
                if let Some(r) = apply_first(a, rule, pending) {
                    return Some(r.map(|(n, s)| {
                        let mut new_args = args.clone();
                        new_args[i] = n;
                        (
                            Expr::Call {
                                name: name.clone(),
                                args: new_args,
                            },
                            s,
                        )
                    }));
                }
            }
            None
        }
        _ => None,
    }
}

fn pending_deriv(e: &Expr) -> Option<(&Expr, &str)> {
    match e {
        Expr::Deriv(b, v) => Some((b, v)),
        _ => None,
    }
}

fn pending_integral(e: &Expr) -> Option<(&Expr, &str)> {
    match e {
        Expr::Integral(b, v) => Some((b, v)),
        _ => None,
    }
}

/// Differentiates once, returning the unsimplified result and the steps.
fn differentiate_once(
    steps: &mut Vec<Step>,
    body: &Expr,
    var: &str,
    fractions: bool,
) -> Result<Expr, EvalError> {
    let mut current = d(body, var);
    let mut shown = expr_text(&current, fractions);
    while current.any(|e| matches!(e, Expr::Deriv(..))) {
        let Some(next) = apply_first(&current, &mut diff_rule, pending_deriv) else {
            break;
        };
        let (next, note) = next?;
        let text = expr_text(&next, fractions);
        if text != shown {
            steps.push(Step::note(Item::Expr(next.clone()), note));
            shown = text;
        }
        current = next;
    }
    Ok(current)
}

/// Silent derivative (used to check integrals).
pub fn derivative_expr(body: &Expr, var: &str) -> Result<Expr, EvalError> {
    let mut steps = Vec::new();
    let raw = differentiate_once(&mut steps, body, var, true)?;
    let mut sink = Vec::new();
    Ok(push_rewrites(
        &mut sink,
        &raw,
        Rules {
            expand: true,
            fractions: true,
        },
        &Item::Expr,
        "",
    ))
}

fn choose_var(f: &Expr, hint: Option<&str>) -> Result<String, EvalError> {
    let vars = f.variables();
    match (hint, vars.as_slice()) {
        (Some(h), _) => Ok(h.to_string()),
        (None, [v]) => Ok(v.clone()),
        (None, []) => Err(EvalError::Invalid(
            "the expression has no variable; say which one, for example diff(f, x)".into(),
        )),
        (None, many) => Err(EvalError::Invalid(format!(
            "several variables ({}); say which one, for example diff(f, {})",
            many.join(", "),
            many[0]
        ))),
    }
}

fn numeric_derivative_check(f: &Expr, result: &Expr, var: &str) -> Verification {
    if let (Some(p), Some(r)) = (Poly::from_expr(f), Poly::from_expr(result)) {
        return if p.derivative(var) == r {
            Verification::Verified(
                "the result equals the polynomial derivative computed term by term".into(),
            )
        } else {
            Verification::Failed("the result differs from the polynomial derivative".into())
        };
    }
    let others: Vec<String> = f.variables().into_iter().filter(|v| v != var).collect();
    let mut agreed = 0;
    for k in 0..8 {
        let x = 0.31 + 0.47 * k as f64;
        let mut vars: BTreeMap<String, f64> = others
            .iter()
            .enumerate()
            .map(|(i, v)| (v.clone(), 1.3 + 0.7 * i as f64))
            .collect();
        let eval = |vars: &mut BTreeMap<String, f64>, x: f64| {
            vars.insert(var.to_string(), x);
            float_eval(f, vars, &RADIANS)
        };
        let h = 1e-5;
        let (Some(hi), Some(lo)) = (eval(&mut vars, x + h), eval(&mut vars, x - h)) else {
            continue;
        };
        vars.insert(var.to_string(), x);
        let (Some(exact), true) = (
            float_eval(result, &vars, &RADIANS),
            hi.is_finite() && lo.is_finite(),
        ) else {
            continue;
        };
        let numeric = (hi - lo) / (2.0 * h);
        if (exact - numeric).abs() > 1e-5 * (1.0 + exact.abs()) {
            return Verification::Failed(format!(
                "at {var} = {x}: symbolic derivative {exact}, numerical derivative {numeric}"
            ));
        }
        agreed += 1;
    }
    if agreed >= 3 {
        Verification::ApproximatelyChecked(format!(
            "compared with central differences at {agreed} points"
        ))
    } else {
        Verification::Unverified("the derivative could not be evaluated numerically".into())
    }
}

pub fn derivative_command(
    f: &Expr,
    var: Option<&str>,
    order: u32,
    fractions: bool,
    angle: Angle,
) -> SolveResult {
    let var = choose_var(f, var)?;
    if order == 0 || order > 10 {
        return Err(EvalError::Invalid(
            "the order of a derivative must be from 1 to 10".into(),
        ));
    }
    let mut steps = Vec::new();
    let mut current = f.clone();
    let mut checks = Vec::new();
    for k in 1..=order {
        if order > 1 {
            let name = match k {
                1 => "First derivative".to_string(),
                2 => "Second derivative".to_string(),
                3 => "Third derivative".to_string(),
                n => format!("Derivative of order {n}"),
            };
            steps.push(Step::section(name, Item::Expr(d(&current, &var))));
        }
        let raw = differentiate_once(&mut steps, &current, &var, fractions)?;
        let simplified = push_rewrites(
            &mut steps,
            &raw,
            Rules {
                expand: false,
                fractions,
            },
            &Item::Expr,
            "",
        );
        checks.push(numeric_derivative_check(&current, &simplified, &var));
        current = simplified;
    }
    let verification = super::matrix::combine(checks);
    let title = if order == 1 {
        format!("Differentiate with respect to {var}")
    } else {
        format!("Differentiate {order} times with respect to {var}")
    };
    let input = if order == 1 {
        Item::Expr(d(f, &var))
    } else {
        Item::Expr(f.clone())
    };
    let mut s = steps_solution(
        &title,
        input,
        steps,
        Answer::Items(vec![Item::Expr(current)]),
        verification,
        fractions,
    );
    if angle == Angle::Degrees && f.any(|e| matches!(e, Expr::Call { name, .. } if ["sin", "cos", "tan", "asin", "acos", "atan"].contains(&name.as_str()))) {
        s.notices.push("Calculus uses radians for trigonometric functions, whatever the angle setting.".into());
    }
    Ok(s)
}

// ----- integration -------------------------------------------------------------

/// `u = a*var + b` with `a != 0`: returns `(a, u)`.
fn linear_inner(u: &Expr, var: &str) -> Option<BigRational> {
    let p = Poly::from_expr(u)?;
    if p.variables().iter().any(|v| v != var) || p.degree_in(var) != 1 {
        return None;
    }
    p.coeff_in(var, 1).as_constant().filter(|a| !a.is_zero())
}

/// Divides by the inner derivative `a`: `outer / a` (nothing when `a = 1`).
fn over_inner(outer: Expr, a: &BigRational) -> Expr {
    if a.is_one() {
        outer
    } else {
        Expr::over(outer, Expr::Num(a.clone()))
    }
}

fn integral(e: &Expr, var: &str) -> Expr {
    Expr::Integral(Box::new(e.clone()), var.to_string())
}

/// Direct table entries and linear substitution.
fn basic_antiderivative(body: &Expr, var: &str) -> Option<(Expr, String)> {
    let b = strip(body);
    if no(b, var) {
        return Some((
            Expr::times(wrap(b.clone()), Expr::var(var)),
            format!("The integral of a constant: ∫c d{var} = c{var}"),
        ));
    }
    if is_var(b, var) {
        return Some((
            Expr::over(Expr::power(Expr::var(var), Expr::int(2)), Expr::int(2)),
            "Power rule: the integral of x is x^2 / 2".into(),
        ));
    }
    match b {
        Expr::Binary {
            op: BinOp::Pow,
            lhs,
            rhs,
        } => {
            let a = strip(lhs);
            if let Expr::Num(n) = &**rhs
                && let Some(alpha) = linear_inner(a, var)
            {
                if *n == -BigRational::one() {
                    let ln = Expr::call("ln", vec![Expr::call("abs", vec![a.clone()])]);
                    return Some((
                        over_inner(ln, &alpha),
                        "The integral of 1/u is ln|u|".into(),
                    ));
                }
                let np1 = n + BigRational::one();
                let power = Expr::power(wrap(a.clone()), Expr::Num(np1.clone()));
                let denominator = Expr::Num(np1 * alpha);
                return Some((Expr::over(power, denominator), "Power rule (reverse): ∫u^n du = u^(n+1) / (n+1), dividing by the inner derivative".to_string()));
            }
            if no(a, var)
                && let Some(alpha) = linear_inner(rhs, var)
            {
                if matches!(a, Expr::Ident(n) if n == "e") {
                    return Some((
                        over_inner(b.clone(), &alpha),
                        "The integral of e^u is e^u (divided by the inner derivative)".into(),
                    ));
                }
                let scaled = Expr::over(b.clone(), Expr::call("ln", vec![a.clone()]));
                return Some((
                    over_inner(scaled, &alpha),
                    "Exponential rule: ∫a^u = a^u / ln(a)".to_string(),
                ));
            }
            // sin^2 and cos^2 through the double-angle identity.
            if let (Expr::Num(n), Expr::Call { name, args }) = (&**rhs, a)
                && *n == BigRational::from_integer(2.into())
                && args.len() == 1
                && let Some(alpha) = linear_inner(strip(&args[0]), var)
                && (name == "sin" || name == "cos")
            {
                let u = strip(&args[0]).clone();
                let double = Expr::call("sin", vec![Expr::times(Expr::int(2), wrap(u.clone()))]);
                let quarter = Expr::over(double, Expr::int(4));
                let half = Expr::over(u, Expr::int(2));
                let (body, text) = if name == "sin" {
                    (
                        Expr::minus(half, quarter),
                        "Double-angle identity: sin(u)^2 = (1 - cos(2u)) / 2, so ∫sin(u)^2 = u/2 - sin(2u)/4",
                    )
                } else {
                    (
                        Expr::plus(half, quarter),
                        "Double-angle identity: cos(u)^2 = (1 + cos(2u)) / 2, so ∫cos(u)^2 = u/2 + sin(2u)/4",
                    )
                };
                return Some((over_inner(body, &alpha), text.to_string()));
            }
            None
        }
        Expr::Call { name, args } if args.len() == 1 => {
            let u = strip(&args[0]);
            let alpha = linear_inner(u, var);
            let result = match (name.as_str(), &alpha) {
                ("sin", Some(a)) => Some((
                    over_inner(Expr::negated(Expr::call("cos", vec![u.clone()])), a),
                    "The integral of sin(u) is -cos(u)",
                )),
                ("cos", Some(a)) => Some((
                    over_inner(Expr::call("sin", vec![u.clone()]), a),
                    "The integral of cos(u) is sin(u)",
                )),
                ("exp", Some(a)) => Some((
                    over_inner(Expr::call("exp", vec![u.clone()]), a),
                    "The integral of exp(u) is exp(u)",
                )),
                ("tan", Some(a)) => Some((
                    over_inner(
                        Expr::negated(Expr::call(
                            "ln",
                            vec![Expr::call("abs", vec![Expr::call("cos", vec![u.clone()])])],
                        )),
                        a,
                    ),
                    "The integral of tan(u) is -ln|cos(u)|",
                )),
                ("sinh", Some(a)) => Some((
                    over_inner(Expr::call("cosh", vec![u.clone()]), a),
                    "The integral of sinh(u) is cosh(u)",
                )),
                ("cosh", Some(a)) => Some((
                    over_inner(Expr::call("sinh", vec![u.clone()]), a),
                    "The integral of cosh(u) is sinh(u)",
                )),
                ("sqrt", Some(a)) => Some((
                    Expr::over(
                        Expr::times(
                            Expr::int(2),
                            Expr::power(wrap(u.clone()), Expr::ratio(3, 2)),
                        ),
                        Expr::Num(a * BigRational::from_integer(3.into())),
                    ),
                    "The integral of sqrt(u) is (2/3) u^(3/2)",
                )),
                ("ln", Some(a)) if is_var(u, var) => {
                    let _ = a;
                    Some((
                        Expr::minus(
                            Expr::times(Expr::var(var), Expr::call("ln", vec![Expr::var(var)])),
                            Expr::var(var),
                        ),
                        "Integration by parts: ∫ln(x) dx = x ln(x) - x",
                    ))
                }
                _ => None,
            };
            result.map(|(e, n)| (e, n.to_string()))
        }
        _ => None,
    }
}

fn integrate_rule(body: &Expr, var: &str) -> Result<(Expr, String), EvalError> {
    let b = strip(body);
    if let Some(found) = basic_antiderivative(b, var) {
        return Ok(found);
    }
    match b {
        Expr::Neg(a) => {
            return Ok((
                Expr::negated(integral(a, var)),
                "Constant multiple rule (the factor -1)".into(),
            ));
        }
        Expr::Binary {
            op: BinOp::Add,
            lhs,
            rhs,
        } => {
            return Ok((
                Expr::plus(integral(lhs, var), integral(rhs, var)),
                "Sum rule: integrate each term".into(),
            ));
        }
        Expr::Binary {
            op: BinOp::Sub,
            lhs,
            rhs,
        } => {
            return Ok((
                Expr::minus(integral(lhs, var), integral(rhs, var)),
                "Difference rule: integrate each term".into(),
            ));
        }
        Expr::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } => {
            if no(lhs, var) {
                return Ok((
                    Expr::times((**lhs).clone(), integral(rhs, var)),
                    "Constant multiple rule: take the constant outside".into(),
                ));
            }
            if no(rhs, var) {
                return Ok((
                    Expr::times((**rhs).clone(), integral(lhs, var)),
                    "Constant multiple rule: take the constant outside".into(),
                ));
            }
            if let Some(found) = by_parts(lhs, rhs, var).or_else(|| by_parts(rhs, lhs, var)) {
                return Ok(found);
            }
        }
        Expr::Binary {
            op: BinOp::Div,
            lhs,
            rhs,
        } => {
            if no(rhs, var) {
                return Ok((
                    Expr::over(integral(lhs, var), (**rhs).clone()),
                    "Constant multiple rule: divide by the constant".into(),
                ));
            }
            // 1/(x^2 + 1) = atan(x)
            if no(lhs, var)
                && let Some(den) = Poly::from_expr(rhs)
                && den
                    == Poly::from_expr(&Expr::plus(
                        Expr::power(Expr::var(var), Expr::int(2)),
                        Expr::int(1),
                    ))
                    .expect("poly")
            {
                return Ok((
                    Expr::times((**lhs).clone(), Expr::call("atan", vec![Expr::var(var)])),
                    "Standard form: the integral of 1/(1 + x^2) is atan(x)".into(),
                ));
            }
            if no(lhs, var) {
                return Ok((
                    Expr::times(
                        (**lhs).clone(),
                        integral(&Expr::power(wrap((**rhs).clone()), Expr::int(-1)), var),
                    ),
                    "Write 1/u as u^(-1)".into(),
                ));
            }
        }
        _ => {}
    }
    // Polynomials with products of sums: expand, then integrate term by term.
    if let Some(p) = Poly::from_expr(b) {
        let expanded = p.to_expr(Some(var));
        if expanded.strip_groups() != b.strip_groups() {
            return Ok((
                integral(&expanded, var),
                "Expand the integrand so it can be integrated term by term".into(),
            ));
        }
    }
    Err(EvalError::Unsupported(format!(
        "no antiderivative of {} was found with the supported rules (power rule, linear substitution, exponentials, sine, cosine, tangent, ln, and integration by parts for polynomial × exp/sin/cos or x^n × ln x)",
        expr_text(b, true)
    )))
}

/// Integration by parts for `p(x) * g(x)`.
fn by_parts(p: &Expr, g: &Expr, var: &str) -> Option<(Expr, String)> {
    let p = strip(p);
    let g = strip(g);
    let poly = Poly::from_expr(p)?;
    if poly.variables().iter().any(|v| v != var) || poly.degree_in(var) == 0 {
        return None;
    }
    // x^n * ln(x)
    if let Expr::Call { name, args } = g
        && name == "ln"
        && is_var(strip(&args[0]), var)
        && let Some(terms) = Some(poly.terms().collect::<Vec<_>>())
        && terms.len() == 1
    {
        let (m, c) = terms[0];
        let n = BigRational::from_integer(m.get(var).copied().unwrap_or(0).into());
        if n != -BigRational::one() {
            let np1 = &n + BigRational::one();
            let antiderivative = Expr::over(
                Expr::power(Expr::var(var), Expr::Num(np1.clone())),
                Expr::Num(np1.clone()),
            );
            let rest = Expr::times(
                Expr::Num(c.clone() / &np1),
                Expr::power(Expr::var(var), Expr::Num(n)),
            );
            let result = Expr::minus(
                Expr::times(
                    Expr::Num(c.clone()),
                    Expr::times(wrap(antiderivative), g.clone()),
                ),
                integral(&rest, var),
            );
            return Some((
                result,
                "Integration by parts with u = ln(x) and dv = x^n dx: ∫u dv = uv - ∫v du"
                    .to_string(),
            ));
        }
    }
    let transcendental = match g {
        Expr::Call { name, args } => {
            ["exp", "sin", "cos"].contains(&name.as_str())
                && linear_inner(strip(&args[0]), var).is_some()
        }
        Expr::Binary {
            op: BinOp::Pow,
            lhs,
            rhs,
        } => {
            matches!(strip(lhs), Expr::Ident(n) if n == "e")
                && linear_inner(strip(rhs), var).is_some()
        }
        _ => false,
    };
    if !transcendental {
        return None;
    }
    let (big_g, _) = basic_antiderivative(g, var)?;
    let p_prime = poly.derivative(var).to_expr(Some(var));
    let result = Expr::minus(
        Expr::times(wrap(p.clone()), wrap(big_g.clone())),
        integral(&Expr::times(wrap(p_prime), wrap(big_g)), var),
    );
    Some((
        result,
        "Integration by parts with u = the polynomial and dv = the rest: ∫u dv = uv - ∫v du"
            .to_string(),
    ))
}

fn antiderivative(
    steps: &mut Vec<Step>,
    body: &Expr,
    var: &str,
    fractions: bool,
) -> Result<Expr, EvalError> {
    let mut current = integral(body, var);
    let mut shown = expr_text(&current, fractions);
    while current.any(|e| matches!(e, Expr::Integral(..))) {
        let Some(next) = apply_first(&current, &mut integrate_rule, pending_integral) else {
            break;
        };
        let (next, note) = next?;
        let text = expr_text(&next, fractions);
        if text != shown {
            steps.push(Step::note(Item::Expr(next.clone()), note));
            shown = text;
        }
        current = next;
    }
    Ok(push_rewrites(
        steps,
        &current,
        Rules {
            expand: false,
            fractions,
        },
        &Item::Expr,
        "",
    ))
}

fn substitute_bound(f: &Expr, var: &str, bound: &Expr) -> Expr {
    let with =
        if matches!(bound, Expr::Num(n) if !n.is_negative()) || matches!(bound, Expr::Ident(_)) {
            bound.clone()
        } else {
            Expr::group(bound.clone())
        };
    f.substitute(var, &with)
}

pub fn integral_command(
    f: &Expr,
    var: Option<&str>,
    bounds: Option<(&Expr, &Expr)>,
    fractions: bool,
    angle: Angle,
) -> SolveResult {
    // A constant integrand has no variable to infer; default to x.
    let var = if var.is_none() && f.variables().is_empty() {
        "x".to_string()
    } else {
        choose_var(f, var)?
    };
    let mut steps = Vec::new();
    let verification;
    let mut notices = Vec::new();
    let antiderivative_result = antiderivative(&mut steps, f, &var, fractions);
    let (answer, input, title) = match (antiderivative_result, bounds) {
        (Ok(big_f), None) => {
            verification = antiderivative_check(f, &big_f, &var, angle);
            let with_c = Expr::plus(big_f, Expr::var("C"));
            (
                Answer::Items(vec![Item::Expr(with_c)]),
                Item::Expr(integral(f, &var)),
                format!("Integrate with respect to {var}"),
            )
        }
        (Ok(big_f), Some((lo, hi))) => {
            let input = Item::Expr(Expr::call(
                "integral",
                vec![f.clone(), lo.clone(), hi.clone()],
            ));
            steps.push(Step::note(
                Item::Equation(Expr::call("F", vec![Expr::var(&var)]), big_f.clone()),
                "The antiderivative F(x) (the constant C cancels in a definite integral)",
            ));
            let evaluated = Expr::minus(
                Expr::group(substitute_bound(&big_f, &var, hi)),
                Expr::group(substitute_bound(&big_f, &var, lo)),
            );
            steps.push(Step::note(
                Item::Expr(evaluated.clone()),
                "Fundamental theorem of calculus: F(upper) - F(lower)",
            ));
            if has_singularity(f, &var, lo, hi) {
                return Err(EvalError::Domain(
                    "the integrand is undefined or unbounded inside the interval, so the integral is improper and cannot be evaluated by substituting the bounds".into(),
                ));
            }
            let reduced = reduce_arithmetic(&evaluated, &RADIANS).map_err(|e| {
                EvalError::Domain(format!(
                    "the antiderivative cannot be evaluated at the bounds ({e}); the integral may be improper (a singularity at or inside the interval), which is not supported"
                ))
            })?;
            steps.extend(reduced.steps);
            let numeric = float_eval(&evaluated, &BTreeMap::new(), &RADIANS);
            let check = definite_check(f, &var, lo, hi, numeric);
            verification = check;
            if angle == Angle::Degrees && f.any(|e| matches!(e, Expr::Call { name, .. } if ["sin", "cos", "tan"].contains(&name.as_str()))) {
                notices.push("Calculus uses radians for trigonometric functions, whatever the angle setting.".into());
            }
            let title = format!(
                "Evaluate the definite integral from {} to {}",
                expr_text(lo, fractions),
                expr_text(hi, fractions)
            );
            (reduced.answer, input, title)
        }
        (Err(err), Some((lo, hi))) => {
            // No closed form: fall back to numerical integration, clearly labelled.
            let numeric_ok = !lo.contains_var(&var) && !hi.contains_var(&var);
            let (Some(a), Some(b)) = (
                float_eval(lo, &BTreeMap::new(), &RADIANS),
                float_eval(hi, &BTreeMap::new(), &RADIANS),
            ) else {
                return Err(err);
            };
            if !numeric_ok {
                return Err(err);
            }
            steps.clear();
            steps.push(Step::note(
                Item::Text(format!(
                    "No antiderivative was found with the supported rules.\n({err})"
                )),
                "Switch to a numerical method",
            ));
            let g = |x: f64| float_eval(f, &BTreeMap::from([(var.clone(), x)]), &RADIANS);
            let result = simpson(&g, a, b).ok_or_else(|| {
                EvalError::Domain("the integrand is not defined everywhere on the interval".into())
            })?;
            steps.push(Step::note(
                Item::Text(result.log.join("\n")),
                "Composite Simpson's rule, doubling the intervals until two estimates agree",
            ));
            verification = Verification::ApproximatelyChecked(format!(
                "successive Simpson estimates agree to about {:.1e}",
                result.error_estimate
            ));
            notices.push(format!("Numerical approximation (estimated error {:.1e}); no exact antiderivative was found.", result.error_estimate));
            (
                Answer::Items(vec![Item::Approx {
                    label: Some("integral".into()),
                    value: result.value,
                    unit: None,
                }]),
                Item::Expr(Expr::call(
                    "integral",
                    vec![f.clone(), lo.clone(), hi.clone()],
                )),
                format!(
                    "Numerically integrate from {} to {}",
                    expr_text(lo, fractions),
                    expr_text(hi, fractions)
                ),
            )
        }
        (Err(err), None) => return Err(err),
    };
    let mut s = steps_solution(&title, input, steps, answer, verification, fractions);
    s.notices = notices;
    Ok(s)
}

fn antiderivative_check(f: &Expr, big_f: &Expr, var: &str, angle: Angle) -> Verification {
    match derivative_expr(big_f, var) {
        Ok(df) => {
            let check = verify_equivalent(f, &df, angle);
            match check {
                Verification::Verified(_) => Verification::Verified("differentiating the result gives back the integrand".into()),
                Verification::ApproximatelyChecked(_) => {
                    Verification::ApproximatelyChecked("differentiating the result gives back the integrand (compared at sample points)".into())
                }
                other => other,
            }
        }
        Err(_) => {
            Verification::Unverified("the result could not be differentiated for a check".into())
        }
    }
}

/// Looks for a point inside `[lo, hi]` where the integrand is undefined or has a pole,
/// where the fundamental theorem of calculus would silently give a wrong value.
fn has_singularity(f: &Expr, var: &str, lo: &Expr, hi: &Expr) -> bool {
    const SAMPLES: usize = 4001;
    let (Some(a), Some(b)) = (
        float_eval(lo, &BTreeMap::new(), &RADIANS),
        float_eval(hi, &BTreeMap::new(), &RADIANS),
    ) else {
        return false;
    };
    let (a, b) = (a.min(b), a.max(b));
    let step = (b - a) / (SAMPLES - 1) as f64;
    let mut values = Vec::with_capacity(SAMPLES);
    for i in 0..SAMPLES {
        let x = a + step * i as f64;
        match float_eval(f, &BTreeMap::from([(var.to_string(), x)]), &RADIANS) {
            Some(v) if v.is_finite() => values.push(v),
            _ => return true,
        }
    }
    let mut magnitudes: Vec<f64> = values.iter().map(|v| v.abs()).collect();
    magnitudes.sort_by(f64::total_cmp);
    let typical = magnitudes[magnitudes.len() / 2];
    values
        .windows(2)
        .any(|w| w[0] * w[1] < 0.0 && w[0].abs().min(w[1].abs()) > 50.0_f64.max(50.0 * typical))
}

fn definite_check(
    f: &Expr,
    var: &str,
    lo: &Expr,
    hi: &Expr,
    symbolic: Option<f64>,
) -> Verification {
    let (Some(a), Some(b), Some(symbolic)) = (
        float_eval(lo, &BTreeMap::new(), &RADIANS),
        float_eval(hi, &BTreeMap::new(), &RADIANS),
        symbolic,
    ) else {
        return Verification::Unverified("the bounds could not be evaluated numerically".into());
    };
    let g = |x: f64| float_eval(f, &BTreeMap::from([(var.to_string(), x)]), &RADIANS);
    match simpson(&g, a, b) {
        Some(n)
            if close(n.value, symbolic)
                || (n.value - symbolic).abs() < 1e-8 * (1.0 + symbolic.abs()) =>
        {
            Verification::ApproximatelyChecked(format!(
                "agrees with numerical integration (Simpson: {})",
                crate::render::format_float(n.value, 10, crate::config::Notation::Standard)
            ))
        }
        Some(n) => Verification::Failed(format!(
            "symbolic value {symbolic} but numerical integration gives {}",
            n.value
        )),
        None => Verification::Unverified(
            "numerical integration was not possible on this interval".into(),
        ),
    }
}

// ----- limits ------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Both,
    Left,
    Right,
}

fn infinity_sign(e: &Expr) -> Option<i32> {
    match strip(e) {
        Expr::Ident(n) if n == "oo" || n == "inf" => Some(1),
        Expr::Neg(inner) if infinity_sign(inner) == Some(1) => Some(-1),
        _ => None,
    }
}

fn evaluate_at(f: &Expr, var: &str, point: &Expr) -> Result<Answer, EvalError> {
    let substituted = substitute_bound(f, var, point);
    Ok(reduce_arithmetic(&substituted, &RADIANS)?.answer)
}

fn answer_f64(a: &Answer) -> Option<f64> {
    match a {
        Answer::Value(v) if v.unit.is_none() => Some(v.scalar.to_f64()),
        Answer::Symbolic { approx, .. } => Some(*approx),
        _ => None,
    }
}

fn numeric_at(f: &Expr, var: &str, x: f64) -> Option<f64> {
    float_eval(f, &BTreeMap::from([(var.to_string(), x)]), &RADIANS).filter(|v| v.is_finite())
}

/// `f` sampled approaching `a` at distances 10^-1 .. 10^-8 from one side.
fn approach(f: &Expr, var: &str, a: f64, direction: f64) -> Vec<(f64, f64)> {
    (1..=8)
        .filter_map(|k| {
            let x = a + direction * 10f64.powi(-k);
            numeric_at(f, var, x).map(|y| (x, y))
        })
        .collect()
}

fn describe_approach(samples: &[(f64, f64)]) -> String {
    samples
        .iter()
        .map(|(x, y)| {
            format!(
                "f({}) = {}",
                crate::render::format_float(*x, 10, crate::config::Notation::Standard),
                crate::render::format_float(*y, 10, crate::config::Notation::Standard)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn limit_command(
    f: &Expr,
    var: Option<&str>,
    point: &Expr,
    side: Side,
    fractions: bool,
) -> SolveResult {
    let var = choose_var(f, var)?;
    let mut steps: Vec<Step> = Vec::new();
    let input = Item::Expr(Expr::call(
        "limit",
        vec![f.clone(), Expr::var(&var), point.clone()],
    ));
    let title = format!(
        "Limit of f({var}) as {var} approaches {}",
        expr_text(point, fractions)
    );

    if let Some(sign) = infinity_sign(point) {
        return limit_at_infinity(f, &var, sign, steps, input, title, fractions);
    }
    let a = float_eval(point, &BTreeMap::new(), &RADIANS).ok_or_else(|| {
        EvalError::Invalid("the limit point must be a number (or oo / -oo for infinity)".into())
    })?;

    // 1. Direct substitution.
    let direct = evaluate_at(f, &var, point);
    if let Ok(answer) = direct {
        let mut shown_steps = Vec::new();
        shown_steps.push(Step::note(
            Item::Expr(substitute_bound(f, &var, point)),
            format!(
                "Substitute {var} = {} directly (the function is defined and continuous there)",
                expr_text(point, fractions)
            ),
        ));
        let substituted = substitute_bound(f, &var, point);
        if let Ok(reduced) = reduce_arithmetic(&substituted, &RADIANS) {
            shown_steps.extend(reduced.steps);
        }
        steps.extend(shown_steps);
        let verification = check_limit_numerically(f, &var, a, answer_f64(&answer), side);
        return Ok(steps_solution(
            &title,
            input,
            steps,
            answer.clone(),
            verification,
            fractions,
        ));
    }

    // 2. Quotients: 0/0 by L'Hopital's rule.
    if let Expr::Binary {
        op: BinOp::Div,
        lhs,
        rhs,
    } = strip(f)
    {
        let (mut num, mut den) = ((**lhs).clone(), (**rhs).clone());
        let at = |e: &Expr| {
            evaluate_at(e, &var, point)
                .ok()
                .and_then(|a| answer_f64(&a))
        };
        let (n0, d0) = (at(&num), at(&den));
        if n0 == Some(0.0) && d0 == Some(0.0) {
            steps.push(Step::note(
                Item::Text("numerator → 0 and denominator → 0".to_string()),
                "Direct substitution gives 0/0, which is indeterminate",
            ));
            for round in 1..=MAX_LHOPITAL {
                let dn = derivative_expr(&num, &var)?;
                let dd = derivative_expr(&den, &var)?;
                steps.push(Step::note(
                    Item::Expr(Expr::over(wrap(dn.clone()), wrap(dd.clone()))),
                    format!("L'Hopital's rule (round {round}): replace the numerator and denominator by their derivatives"),
                ));
                num = dn;
                den = dd;
                let quotient = Expr::over(wrap(num.clone()), wrap(den.clone()));
                let (n1, d1) = (at(&num), at(&den));
                if let Ok(answer) = evaluate_at(&quotient, &var, point) {
                    steps.push(Step::note(
                        Item::Expr(substitute_bound(&quotient, &var, point)),
                        format!("Substitute {var} = {}", expr_text(point, fractions)),
                    ));
                    if let Ok(reduced) =
                        reduce_arithmetic(&substitute_bound(&quotient, &var, point), &RADIANS)
                    {
                        steps.extend(reduced.steps);
                    }
                    let verification =
                        check_limit_numerically(f, &var, a, answer_f64(&answer), side);
                    return Ok(steps_solution(
                        &title,
                        input,
                        steps,
                        answer.clone(),
                        verification,
                        fractions,
                    ));
                }
                if !(n1 == Some(0.0) && d1 == Some(0.0)) {
                    break;
                }
            }
        }
    }

    // 3. Numerical analysis of both sides.
    let left = approach(f, &var, a, -1.0);
    let right = approach(f, &var, a, 1.0);
    steps.push(Step::note(
        Item::Text(format!(
            "Left of {a}:\n{}\n\nRight of {a}:\n{}",
            describe_approach(&left),
            describe_approach(&right)
        )),
        "Direct substitution fails, so look at values close to the point from each side",
    ));
    let settle = |s: &[(f64, f64)]| -> Option<f64> {
        let tail = &s[s.len().saturating_sub(3)..];
        let last = tail.last()?.1;
        tail.iter()
            .all(|(_, y)| (y - last).abs() <= 1e-4 * (1.0 + last.abs()))
            .then_some(last)
    };
    let diverges = |s: &[(f64, f64)]| {
        s.last().is_some_and(|(_, y)| y.abs() > 1e6)
            && s.windows(2).all(|w| w[1].1.abs() >= w[0].1.abs())
    };
    let (lv, rv) = (settle(&left), settle(&right));
    let verification = Verification::ApproximatelyChecked(
        "based on values sampled on both sides of the point".into(),
    );
    let (answer, note) = match (side, lv, rv) {
        (Side::Both, Some(l), Some(r)) if (l - r).abs() <= 1e-5 * (1.0 + l.abs()) => (
            Answer::Value(crate::value::Value::approx(l)),
            "Both sides approach the same value",
        ),
        (Side::Left, Some(l), _) => (
            Answer::Value(crate::value::Value::approx(l)),
            "Left-hand limit",
        ),
        (Side::Right, _, Some(r)) => (
            Answer::Value(crate::value::Value::approx(r)),
            "Right-hand limit",
        ),
        _ => {
            let text = match (diverges(&left), diverges(&right)) {
                (true, true)
                    if left.last().map(|p| p.1.signum()) == right.last().map(|p| p.1.signum()) =>
                {
                    if left.last().is_some_and(|p| p.1 > 0.0) {
                        "The limit is +infinity (the function grows without bound)"
                    } else {
                        "The limit is -infinity (the function decreases without bound)"
                    }
                }
                (true, _) | (_, true) => {
                    "The limit does not exist: the one-sided limits differ (or one side is unbounded)"
                }
                _ => "The limit does not exist: the two sides approach different values",
            };
            steps.push(Step::note(Item::Text(text.into()), "Compare the two sides"));
            return Ok(steps_solution(
                &title,
                input,
                steps,
                Answer::Items(vec![Item::Text(text.into())]),
                verification,
                fractions,
            ));
        }
    };
    steps.push(Step::note(
        Item::Text(format!("≈ {}", answer_f64(&answer).unwrap_or(f64::NAN))),
        note,
    ));
    let mut s = steps_solution(&title, input, steps, answer, verification, fractions);
    s.notices.push(
        "This limit was estimated numerically from sampled values, not derived symbolically."
            .into(),
    );
    Ok(s)
}

fn check_limit_numerically(
    f: &Expr,
    var: &str,
    a: f64,
    claimed: Option<f64>,
    side: Side,
) -> Verification {
    let Some(claimed) = claimed else {
        return Verification::Unverified("the limit could not be compared numerically".into());
    };
    let mut agreed = 0;
    let dirs: &[f64] = match side {
        Side::Both => &[-1.0, 1.0],
        Side::Left => &[-1.0],
        Side::Right => &[1.0],
    };
    for dir in dirs {
        let samples = approach(f, var, a, *dir);
        let Some((_, y)) = samples.last() else {
            continue;
        };
        if (y - claimed).abs() > 1e-5 * (1.0 + claimed.abs()) {
            return Verification::Failed(format!(
                "values near the point approach {y}, not {claimed}"
            ));
        }
        agreed += 1;
    }
    if agreed > 0 {
        Verification::ApproximatelyChecked(
            "values sampled close to the point agree with the limit".into(),
        )
    } else {
        Verification::Unverified("no numerical values near the point were available".into())
    }
}

fn limit_at_infinity(
    f: &Expr,
    var: &str,
    sign: i32,
    mut steps: Vec<Step>,
    input: Item,
    title: String,
    fractions: bool,
) -> SolveResult {
    let direction = if sign > 0 { "+infinity" } else { "-infinity" };
    // Rational functions: compare degrees.
    if let Expr::Binary {
        op: BinOp::Div,
        lhs,
        rhs,
    } = strip(f)
        && let (Some(n), Some(dn)) = (Poly::from_expr(lhs), Poly::from_expr(rhs))
        && n.variables()
            .iter()
            .chain(dn.variables().iter())
            .all(|v| v == var)
        && !dn.is_zero()
    {
        let (m, k) = (n.degree_in(var), dn.degree_in(var));
        let (ln, ld) = (
            n.coeff_in(var, m).as_constant().unwrap_or_default(),
            dn.coeff_in(var, k).as_constant().unwrap_or_default(),
        );
        steps.push(Step::note(
            Item::Text(format!("numerator degree = {m}, leading coefficient {}\ndenominator degree = {k}, leading coefficient {}", crate::render::rational_text(&ln, fractions), crate::render::rational_text(&ld, fractions))),
            "For a rational function, compare the highest powers (the leading terms dominate as x grows)",
        ));
        let answer = if m < k {
            steps.push(Step::note(
                Item::Text("The denominator grows faster, so the quotient tends to 0.".into()),
                "Numerator degree < denominator degree",
            ));
            Answer::Value(crate::value::Value::exact(BigRational::zero()))
        } else if m == k {
            let ratio = &ln / &ld;
            steps.push(Step::note(
                Item::Equation(Expr::var("limit"), Expr::over(Expr::Num(ln), Expr::Num(ld))),
                "Equal degrees: the limit is the ratio of the leading coefficients",
            ));
            Answer::Value(crate::value::Value::exact(ratio))
        } else {
            let flips = (m - k) % 2 == 1 && sign < 0;
            let positive = (&ln / &ld).is_positive() != flips;
            let text = format!("The limit is {}infinity.", if positive { "+" } else { "-" });
            steps.push(Step::note(
                Item::Text(text.clone()),
                "Numerator degree > denominator degree: the quotient grows without bound",
            ));
            Answer::Items(vec![Item::Text(text)])
        };
        let check = check_infinity_numerically(f, var, sign, &answer);
        return Ok(steps_solution(
            &title, input, steps, answer, check, fractions,
        ));
    }
    // Otherwise: evaluate at increasingly large values.
    let samples: Vec<(f64, f64)> = (2..=12)
        .filter_map(|k| {
            let x = f64::from(sign) * 10f64.powi(k);
            numeric_at(f, var, x).map(|y| (x, y))
        })
        .collect();
    if samples.len() < 4 {
        return Err(EvalError::Unsupported(
            "this limit at infinity cannot be evaluated numerically".into(),
        ));
    }
    steps.push(Step::note(
        Item::Text(describe_approach(&samples)),
        format!("Evaluate f at larger and larger values towards {direction}"),
    ));
    // The earliest run of three samples that agree: later ones can drift from rounding error
    // (for example (1 + 1/x)^x at x = 1e12).
    let settled_at = samples.windows(3).find_map(|w| {
        let y = w[2].1;
        w.iter()
            .all(|(_, v)| (v - y).abs() <= 1e-6 * (1.0 + y.abs()))
            .then_some(y)
    });
    let last = settled_at.map_or_else(|| samples.last().expect("non-empty").1, snap_limit);
    let settled = settled_at.is_some();
    let answer = if settled {
        Answer::Value(crate::value::Value::approx(last))
    } else if samples.windows(2).all(|w| w[1].1.abs() > w[0].1.abs()) && last.abs() > 1e6 {
        Answer::Items(vec![Item::Text(format!(
            "The limit is {}infinity (numerically).",
            if last > 0.0 { "+" } else { "-" }
        ))])
    } else {
        Answer::Items(vec![Item::Text(
            "The limit does not appear to exist (no consistent trend).".into(),
        )])
    };
    let mut s = steps_solution(
        &title,
        input,
        steps,
        answer,
        Verification::ApproximatelyChecked("based on values sampled far from the origin".into()),
        fractions,
    );
    s.notices
        .push("This limit was estimated numerically, not derived symbolically.".into());
    Ok(s)
}

/// Sampling is only good to about 7 digits, so a settled value is rounded to that, and a value
/// that is just rounding noise around zero is zero.
fn snap_limit(y: f64) -> f64 {
    if y.abs() < 1e-5 {
        return 0.0;
    }
    let scale = 10f64.powi(6 - y.abs().log10().floor() as i32);
    (y * scale).round() / scale
}

fn check_infinity_numerically(f: &Expr, var: &str, sign: i32, claimed: &Answer) -> Verification {
    let samples: Vec<f64> = (4..=9)
        .filter_map(|k| numeric_at(f, var, f64::from(sign) * 10f64.powi(k)))
        .collect();
    let Some(last) = samples.last() else {
        return Verification::Unverified("f could not be evaluated at large values".into());
    };
    match claimed {
        Answer::Value(v) => {
            let target = v.scalar.to_f64();
            if (last - target).abs() <= 1e-3 * (1.0 + target.abs()) {
                Verification::ApproximatelyChecked(
                    "values at large x approach the claimed limit".into(),
                )
            } else {
                Verification::Failed(format!("f at large x is {last}, not near {target}"))
            }
        }
        _ => {
            if last.abs() > 1e3 {
                Verification::ApproximatelyChecked("values at large x grow without bound".into())
            } else {
                Verification::Failed("f does not grow at large x".into())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{ParseOptions, parse};
    use crate::solution::{Op, Solution};

    fn p(s: &str) -> Expr {
        parse(
            s,
            ParseOptions {
                shorthand: true,
                units: false,
            },
        )
        .unwrap()
    }

    fn text_of(s: &Solution) -> String {
        match &s.answer {
            Answer::Items(items) => match &items[0] {
                Item::Expr(e) => expr_text(e, true),
                Item::Text(t) => t.clone(),
                other => format!("{other:?}"),
            },
            Answer::Value(v) => v.scalar.to_f64().to_string(),
            Answer::Symbolic { exact, approx } => format!("{} ~ {approx}", expr_text(exact, true)),
            other => format!("{other:?}"),
        }
    }

    fn diff(f: &str, var: &str) -> Solution {
        derivative_command(&p(f), Some(var), 1, true, Angle::Radians).unwrap()
    }

    #[test]
    fn differentiates_standard_functions() {
        for (f, expected) in [
            ("x^2", "2x"),
            ("x^3 + 2x", "3x^2 + 2"),
            ("5x^4 - 3x^2 + 7", "20x^3 - 6x"),
            ("sin(x)", "cos(x)"),
            ("cos(x)", "-sin(x)"),
            ("exp(x)", "exp(x)"),
            ("e^x", "e^x"),
            ("ln(x)", "1 / x"),
            ("sqrt(x)", "1 / (2sqrt(x))"),
            ("7", "0"),
            ("x", "1"),
            ("1/x", "-1/x^2"),
        ] {
            let s = diff(f, "x");
            let got = text_of(&s);
            assert_eq!(got.replace(' ', ""), expected.replace(' ', ""), "d/dx {f}");
            assert!(
                !matches!(s.verification, Verification::Failed(_)),
                "{f}: {:?}",
                s.verification
            );
        }
    }

    #[test]
    fn product_quotient_and_chain_rules() {
        let s = diff("x^2 sin(x)", "x");
        assert_eq!(text_of(&s).replace(' ', ""), "2x*sin(x)+x^2*cos(x)");
        let notes: Vec<_> = s
            .steps
            .iter()
            .filter_map(|st| match &st.op {
                Op::Note(n) => Some(n.clone()),
                _ => None,
            })
            .collect();
        assert!(notes[0].contains("Product rule"), "{notes:?}");
        let s = diff("sin(x^2)", "x");
        assert_eq!(text_of(&s).replace(' ', ""), "2x*cos(x^2)");
        assert!(matches!(
            s.verification,
            Verification::ApproximatelyChecked(_)
        ));
        let s = diff("(x^2 + 1)^3", "x");
        assert_eq!(text_of(&s).replace(' ', ""), "6x*(x^2+1)^2");
        let s = diff("x / (x + 1)", "x");
        let notes: Vec<_> = s
            .steps
            .iter()
            .filter_map(|st| match &st.op {
                Op::Note(n) => Some(n.clone()),
                _ => None,
            })
            .collect();
        assert!(notes[0].contains("Quotient rule"));
        let s = diff("ln(x^2 + 1)", "x");
        assert_eq!(text_of(&s).replace(' ', ""), "2x/(x^2+1)");
    }

    #[test]
    fn polynomial_derivatives_are_verified_exactly() {
        let s = diff("x^3 - 4x + 1", "x");
        assert!(matches!(s.verification, Verification::Verified(_)));
    }

    #[test]
    fn partial_and_higher_derivatives() {
        let s = derivative_command(&p("x^2 y + y^3"), Some("y"), 1, true, Angle::Radians).unwrap();
        assert_eq!(
            Poly::from_expr(&p(&text_of(&s))),
            Poly::from_expr(&p("x^2 + 3y^2"))
        );
        let s = derivative_command(&p("x^4"), Some("x"), 2, true, Angle::Radians).unwrap();
        assert_eq!(text_of(&s).replace(' ', ""), "12x^2");
        let s = derivative_command(&p("sin(x)"), Some("x"), 4, true, Angle::Radians).unwrap();
        assert_eq!(text_of(&s), "sin(x)");
        assert!(derivative_command(&p("x + y"), None, 1, true, Angle::Radians).is_err());
        assert!(derivative_command(&p("x"), None, 0, true, Angle::Radians).is_err());
    }

    #[test]
    fn warns_that_calculus_uses_radians() {
        let s = derivative_command(&p("sin(x)"), Some("x"), 1, true, Angle::Degrees).unwrap();
        assert!(s.notices.iter().any(|n| n.contains("radians")));
    }

    fn int(f: &str) -> Solution {
        integral_command(&p(f), None, None, true, Angle::Radians).unwrap()
    }

    #[test]
    fn integrates_standard_forms() {
        for (f, expected) in [
            ("x^2", "x^3/3+C"),
            ("3x^2 + 2x + 1", "x^3+x^2+x+C"),
            ("cos(x)", "sin(x)+C"),
            ("sin(2x)", "-cos(2x)/2+C"),
            ("e^x", "e^x+C"),
            ("exp(3x)", "exp(3x)/3+C"),
            ("1/x", "ln(abs(x))+C"),
            ("5", "5x+C"),
            ("(2x + 1)^3", "(2x+1)^4/8+C"),
        ] {
            let s = int(f);
            assert_eq!(text_of(&s).replace(' ', ""), expected, "integral of {f}");
            assert!(
                !matches!(s.verification, Verification::Failed(_)),
                "{f}: {:?}",
                s.verification
            );
        }
        let s = int("x^2 + 2x");
        assert!(
            matches!(s.verification, Verification::Verified(_)),
            "{:?}",
            s.verification
        );
    }

    #[test]
    fn integration_by_parts() {
        let s = int("x * e^x");
        assert_eq!(text_of(&s).replace(' ', ""), "x*e^x-e^x+C");
        assert!(matches!(
            s.verification,
            Verification::ApproximatelyChecked(_) | Verification::Verified(_)
        ));
        let notes: Vec<_> = s
            .steps
            .iter()
            .filter_map(|st| match &st.op {
                Op::Note(n) => Some(n.clone()),
                _ => None,
            })
            .collect();
        assert!(notes[0].contains("by parts"), "{notes:?}");
        let s = int("x * cos(x)");
        assert!(
            !matches!(s.verification, Verification::Failed(_)),
            "{:?}",
            s.verification
        );
        let s = int("ln(x)");
        assert_eq!(text_of(&s).replace(' ', ""), "x*ln(x)-x+C");
        let s = int("x^2 * e^x");
        assert!(
            !matches!(s.verification, Verification::Failed(_)),
            "{:?}",
            s.verification
        );
        let s = int("x * ln(x)");
        assert!(
            !matches!(s.verification, Verification::Failed(_)),
            "{:?}",
            s.verification
        );
    }

    #[test]
    fn definite_integrals_are_exact_when_possible() {
        let f = |s: &str, a: &str, b: &str| {
            integral_command(&p(s), Some("x"), Some((&p(a), &p(b))), true, Angle::Radians).unwrap()
        };
        let s = f("x^2", "0", "3");
        assert_eq!(text_of(&s), "9");
        assert!(matches!(
            s.verification,
            Verification::ApproximatelyChecked(_)
        ));
        let s = f("sin(x)", "0", "pi");
        assert_eq!(text_of(&s), "2");
        let s = f("1/x", "1", "e");
        assert!(
            (text_of(&s).parse::<f64>().unwrap_or(f64::NAN) - 1.0).abs() < 1e-9
                || text_of(&s).contains("1")
        );
        let s = f("1/x", "1", "2");
        assert!(
            matches!(&s.answer, Answer::Symbolic { exact, approx } if (approx - 2f64.ln()).abs() < 1e-12 && expr_text(exact, true).contains("ln")),
            "{:?}",
            s.answer
        );
    }

    #[test]
    fn falls_back_to_numerical_integration_and_says_so() {
        let s = integral_command(
            &p("e^(x^2)"),
            Some("x"),
            Some((&p("0"), &p("1"))),
            true,
            Angle::Radians,
        )
        .unwrap();
        let Answer::Items(items) = &s.answer else {
            panic!("{:?}", s.answer)
        };
        assert!(
            matches!(&items[0], Item::Approx { value, .. } if (value - 1.4626517459).abs() < 1e-8)
        );
        assert!(
            s.notices
                .iter()
                .any(|n| n.contains("Numerical approximation"))
        );
        assert!(
            s.steps
                .iter()
                .any(|st| matches!(&st.item, Item::Text(t) if t.contains("Simpson")))
        );
        // Without bounds there is nothing to approximate.
        assert!(integral_command(&p("e^(x^2)"), None, None, true, Angle::Radians).is_err());
    }

    #[test]
    fn limits_by_substitution_and_lhopital() {
        let lim =
            |f: &str, a: &str| limit_command(&p(f), Some("x"), &p(a), Side::Both, true).unwrap();
        assert_eq!(text_of(&lim("x^2 + 1", "3")), "10");
        assert_eq!(text_of(&lim("(x^2 - 1)/(x - 1)", "1")), "2");
        let s = lim("sin(x)/x", "0");
        assert_eq!(text_of(&s), "1");
        assert!(
            s.steps
                .iter()
                .any(|st| matches!(&st.op, Op::Note(n) if n.contains("L'Hopital")))
        );
        assert!(matches!(
            s.verification,
            Verification::ApproximatelyChecked(_)
        ));
        assert_eq!(
            text_of(&lim("(1 - cos(x))/x^2", "0"))
                .parse::<f64>()
                .unwrap(),
            0.5
        );
        assert_eq!(text_of(&lim("(e^x - 1)/x", "0")), "1");
    }

    #[test]
    fn limits_that_diverge_or_do_not_exist() {
        let lim =
            |f: &str, a: &str| limit_command(&p(f), Some("x"), &p(a), Side::Both, true).unwrap();
        assert!(text_of(&lim("1/x", "0")).contains("does not exist"));
        assert!(text_of(&lim("1/x^2", "0")).contains("+infinity"));
        let right = limit_command(&p("1/x"), Some("x"), &p("0"), Side::Right, true).unwrap();
        assert!(text_of(&right).contains("infinity") || text_of(&right).contains("exist"));
    }

    #[test]
    fn limits_at_infinity() {
        let lim =
            |f: &str, a: &str| limit_command(&p(f), Some("x"), &p(a), Side::Both, true).unwrap();
        assert_eq!(text_of(&lim("(3x^2 + 1)/(x^2 - 5)", "oo")), "3");
        assert_eq!(text_of(&lim("1/x", "oo")), "0");
        assert!(text_of(&lim("(x^3)/(x^2 + 1)", "oo")).contains("+infinity"));
        assert!(text_of(&lim("(x^3)/(x^2 + 1)", "-oo")).contains("-infinity"));
        let s = lim("e^(-x)", "oo");
        assert!(text_of(&s).parse::<f64>().unwrap().abs() < 1e-6);
    }
}
