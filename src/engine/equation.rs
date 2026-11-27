//! Solving single equations: linear, quadratic, higher-degree polynomial and
//! numerical, each with the working shown.

use std::collections::BTreeMap;

use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::config::Angle;
use crate::error::EvalError;
use crate::expr::{BinOp, Expr};
use crate::render::{expr_text, rational_text};
use crate::solution::{Answer, Item, Step, Verification};
use crate::value::ratio_to_f64;
use crate::verify::float_eval;

use super::algebra::{
    SolveResult, factor_polynomial, push_reduction, push_rewrites, simplify_sides, steps_solution,
};
use super::arithmetic::{Env, simplify as reduce_arithmetic};
use super::numeric::find_roots;
use super::poly::{Poly, monomial_expr};
use super::rewrite::Rules;

/// Search interval for numerical roots.
const SCAN_RANGE: f64 = 50.0;
const SCAN_SAMPLES: usize = 5000;
/// Iteration tables shown in full for this many numerical roots.
const SHOWN_NUMERIC_ROOTS: usize = 3;

/// A solution of an equation.
#[derive(Debug, Clone, PartialEq)]
pub enum Root {
    Rational(BigRational),
    /// `p + q * sqrt(m)` with rational `p`, `q` and squarefree `m > 1`.
    Surd {
        p: BigRational,
        q: BigRational,
        m: BigInt,
    },
    Numeric(f64),
}

impl Root {
    pub fn to_f64(&self) -> f64 {
        match self {
            Root::Rational(r) => ratio_to_f64(r),
            Root::Surd { p, q, m } => {
                ratio_to_f64(p) + ratio_to_f64(q) * m.to_f64().unwrap_or(f64::NAN).sqrt()
            }
            Root::Numeric(x) => *x,
        }
    }

    /// The exact expression for this root.
    pub fn to_expr(&self) -> Expr {
        match self {
            Root::Rational(r) => Expr::Num(r.clone()),
            Root::Numeric(x) => Expr::Approx(*x),
            Root::Surd { p, q, m } => {
                let d = p.denom().lcm(q.denom());
                let a = (p * BigRational::from_integer(d.clone())).to_integer();
                let b = (q * BigRational::from_integer(d.clone())).to_integer();
                let root = Expr::call(
                    "sqrt",
                    vec![Expr::Num(BigRational::from_integer(m.clone()))],
                );
                let magnitude = b.abs();
                let term = if magnitude.is_one() {
                    root
                } else {
                    Expr::times(Expr::Num(BigRational::from_integer(magnitude)), root)
                };
                let numerator = if a.is_zero() {
                    if b.is_negative() {
                        Expr::negated(term)
                    } else {
                        term
                    }
                } else {
                    let op = if b.is_negative() {
                        BinOp::Sub
                    } else {
                        BinOp::Add
                    };
                    Expr::binary(op, Expr::Num(BigRational::from_integer(a)), term)
                };
                if d.is_one() {
                    numerator
                } else {
                    let top = if matches!(numerator, Expr::Binary { .. }) {
                        Expr::group(numerator)
                    } else {
                        numerator
                    };
                    Expr::over(top, Expr::Num(BigRational::from_integer(d)))
                }
            }
        }
    }
}

/// Exact arithmetic in Q(sqrt m): `p + q sqrt(m)`.
#[derive(Clone)]
struct Quad {
    p: BigRational,
    q: BigRational,
    m: BigInt,
}

impl Quad {
    fn mul(&self, o: &Quad) -> Quad {
        let m = BigRational::from_integer(self.m.clone());
        Quad {
            p: &self.p * &o.p + &self.q * &o.q * &m,
            q: &self.p * &o.q + &self.q * &o.p,
            m: self.m.clone(),
        }
    }

    fn add_const(&self, c: &BigRational) -> Quad {
        Quad {
            p: &self.p + c,
            ..self.clone()
        }
    }

    fn add(&self, o: &Quad) -> Quad {
        Quad {
            p: &self.p + &o.p,
            q: &self.q + &o.q,
            m: self.m.clone(),
        }
    }
}

/// Evaluates a polynomial exactly at `root`, returning true if it is zero.
fn is_exact_root(coeffs: &[BigRational], root: &Root) -> bool {
    match root {
        Root::Rational(r) => coeffs
            .iter()
            .rev()
            .fold(BigRational::zero(), |acc, c| acc * r + c)
            .is_zero(),
        Root::Surd { p, q, m } => {
            let x = Quad {
                p: p.clone(),
                q: q.clone(),
                m: m.clone(),
            };
            let zero = Quad {
                p: BigRational::zero(),
                q: BigRational::zero(),
                m: m.clone(),
            };
            let value = coeffs
                .iter()
                .rev()
                .fold(zero, |acc, c| acc.mul(&x).add_const(c));
            let _ = Quad::add;
            value.p.is_zero() && value.q.is_zero()
        }
        Root::Numeric(_) => false,
    }
}

/// Splits `n = k^2 * m` with `m` squarefree (as far as trial division can tell).
pub fn split_square(n: &BigInt) -> (BigInt, BigInt) {
    let mut rest = n.clone();
    let mut k = BigInt::one();
    let mut d = BigInt::from(2);
    while &d * &d <= rest && d < BigInt::from(1_000_000) {
        let dd = &d * &d;
        while (&rest % &dd).is_zero() {
            rest /= &dd;
            k *= &d;
        }
        d += 1;
    }
    let s = rest.sqrt();
    if &s * &s == rest {
        k *= &s;
        rest = BigInt::one();
    }
    (k, rest)
}

fn fr(r: &BigRational, fractions: bool) -> String {
    rational_text(r, fractions)
}

/// `numerator / denominator` of an expression, with `None` for a denominator of 1.
fn to_fraction(e: &Expr) -> (Expr, Option<Expr>) {
    match e {
        Expr::Group(inner) => to_fraction(inner),
        Expr::Binary {
            op: BinOp::Div,
            lhs,
            rhs,
        } => {
            let ((n1, d1), (n2, d2)) = (to_fraction(lhs), to_fraction(rhs));
            (cross(n1, d2), Some(cross_opt(d1, Some(n2))))
        }
        Expr::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } => {
            let ((n1, d1), (n2, d2)) = (to_fraction(lhs), to_fraction(rhs));
            (
                Expr::times(Expr::group(n1), Expr::group(n2)),
                match (d1, d2) {
                    (None, None) => None,
                    (a, b) => Some(cross_opt(a, b)),
                },
            )
        }
        Expr::Binary {
            op: op @ (BinOp::Add | BinOp::Sub),
            lhs,
            rhs,
        } => {
            let ((n1, d1), (n2, d2)) = (to_fraction(lhs), to_fraction(rhs));
            if d1.is_none() && d2.is_none() {
                return (e.clone(), None);
            }
            let left = cross(n1, d2.clone());
            let right = cross(n2, d1.clone());
            let top = if *op == BinOp::Add {
                Expr::plus(Expr::group(left), Expr::group(right))
            } else {
                Expr::minus(Expr::group(left), Expr::group(right))
            };
            (top, Some(cross_opt(d1, d2)))
        }
        _ => (e.clone(), None),
    }
}

fn cross(a: Expr, b: Option<Expr>) -> Expr {
    match b {
        Some(b) => Expr::times(Expr::group(a), Expr::group(b)),
        None => a,
    }
}

fn cross_opt(a: Option<Expr>, b: Option<Expr>) -> Expr {
    match (a, b) {
        (Some(a), Some(b)) => Expr::times(Expr::group(a), Expr::group(b)),
        (Some(x), None) | (None, Some(x)) => x,
        (None, None) => Expr::int(1),
    }
}

fn var_name(v: &str) -> &str {
    v
}

fn var_expr(var: &str) -> Expr {
    Expr::var(var)
}

/// Finds the unknown of an equation.
pub(super) fn choose_variable(l: &Expr, r: &Expr, hint: Option<&str>) -> Result<String, EvalError> {
    let mut vars = l.variables();
    for v in r.variables() {
        if !vars.contains(&v) {
            vars.push(v);
        }
    }
    match (hint, vars.as_slice()) {
        (Some(h), _) => Ok(h.to_string()),
        (None, []) => Err(EvalError::Invalid(
            "the equation has no unknown to solve for".into(),
        )),
        (None, [v]) => Ok(v.clone()),
        (None, many) => Err(EvalError::Invalid(format!(
            "the equation has several unknowns ({}); say which to solve for, for example solve(..., {})",
            many.join(", "),
            many[0]
        ))),
    }
}

/// Reduces a purely numeric expression, recording each operation as a step
/// whose item is `label = expression`.
fn arithmetic_steps(
    steps: &mut Vec<Step>,
    label: &Expr,
    expr: Expr,
    lead: &str,
    env: &Env,
) -> Result<BigRational, EvalError> {
    steps.push(Step::note(
        Item::Equation(label.clone(), expr.clone()),
        lead,
    ));
    let reduced = reduce_arithmetic(&expr, env)?;
    push_reduction(steps, label, &expr, reduced.steps, true);
    match reduced.answer {
        Answer::Value(v) => v
            .as_rational()
            .cloned()
            .ok_or_else(|| EvalError::Invalid("expected an exact number".into())),
        _ => Err(EvalError::Invalid("expected an exact number".into())),
    }
}

pub struct Settings {
    pub fractions: bool,
    pub angle: Angle,
}

/// Solves `lhs = rhs` for `var` (inferred when absent).
pub fn solve_equation(lhs: &Expr, rhs: &Expr, hint: Option<&str>, st: &Settings) -> SolveResult {
    // Formulas are often typed without spaces (`PV = nRT for T`): split a run of
    // letters that contains the unknown into single-letter factors.
    if let Some(h) = hint
        && h.chars().count() == 1
        && let Some(letter) = h.chars().next()
    {
        let mut split: Vec<String> = Vec::new();
        for name in lhs.variables().into_iter().chain(rhs.variables()) {
            let capitalised_word = name.chars().skip(1).all(|c| c.is_lowercase())
                && name.chars().next().is_some_and(char::is_uppercase);
            if name.len() > 1
                && name.len() <= 4
                && name.chars().all(|c| c.is_ascii_alphabetic())
                && name.contains(letter)
                && name.chars().any(char::is_uppercase)
                && !capitalised_word
                && !split.contains(&name)
            {
                split.push(name);
            }
        }
        if !split.is_empty() {
            let (mut l2, mut r2) = (lhs.clone(), rhs.clone());
            for name in &split {
                let product = name
                    .chars()
                    .map(|c| Expr::var(&c.to_string()))
                    .reduce(Expr::times)
                    .unwrap();
                let product = Expr::group(product);
                l2 = l2.substitute(name, &product);
                r2 = r2.substitute(name, &product);
            }
            return solve_equation(&l2, &r2, hint, st);
        }
    }
    let var = choose_variable(lhs, rhs, hint)?;
    let rules = Rules {
        expand: true,
        fractions: st.fractions,
    };
    let mut steps: Vec<Step> = Vec::new();
    let (mut l, mut r) = (lhs.clone(), rhs.clone());

    // Proportions: a/b = c/d is cross-multiplied.
    let ratio_parts = |e: &Expr| -> Option<(Expr, Expr)> {
        match e {
            Expr::Ratio(a, b) => Some(((**a).clone(), (**b).clone())),
            Expr::Binary {
                op: BinOp::Div,
                lhs,
                rhs,
            } => Some(((**lhs).clone(), (**rhs).clone())),
            Expr::Group(inner) => match &**inner {
                Expr::Binary {
                    op: BinOp::Div,
                    lhs,
                    rhs,
                } => Some(((**lhs).clone(), (**rhs).clone())),
                _ => None,
            },
            _ => None,
        }
    };
    let proportion = matches!((&l, &r), (Expr::Ratio(..), _) | (_, Expr::Ratio(..)))
        || (ratio_parts(&l).is_some() && ratio_parts(&r).is_some());
    if proportion {
        let (Some((a, b)), Some((c, d))) = (ratio_parts(&l), ratio_parts(&r)) else {
            return Err(EvalError::Invalid(
                "a proportion needs a ratio or fraction on both sides".into(),
            ));
        };
        let wrap = |e: Expr| {
            if matches!(e, Expr::Binary { .. }) {
                Expr::group(e)
            } else {
                e
            }
        };
        let (a, b, c, d) = (wrap(a), wrap(b), wrap(c), wrap(d));
        steps.push(Step::note(
            Item::Equation(
                Expr::over(a.clone(), b.clone()),
                Expr::over(c.clone(), d.clone()),
            ),
            "Write the ratios as fractions",
        ));
        l = Expr::times(a, d);
        r = Expr::times(c, b);
        steps.push(Step::note(
            Item::Equation(l.clone(), r.clone()),
            "Cross-multiply (a/b = c/d means a * d = c * b)",
        ));
    }

    // A proportion is checked in its cross-multiplied form.
    let (check_l, check_r) = if proportion {
        (l.clone(), r.clone())
    } else {
        (lhs.clone(), rhs.clone())
    };
    let diff = Poly::from_expr(&Expr::minus(Expr::group(l.clone()), Expr::group(r.clone())));
    let degree = diff.as_ref().map(|p| p.degree_in(&var));
    let others_present = diff
        .as_ref()
        .is_some_and(|p| p.variables().iter().any(|v| *v != var));
    // Other letters besides the unknown (pi and e are constants, not letters).
    let free_others = lhs
        .variables()
        .into_iter()
        .chain(rhs.variables())
        .any(|n| n != var && n != "pi" && n != "e");
    if others_present || (diff.is_none() && free_others) {
        // `pi` is a constant, but the polynomial code needs a letter for it.
        let literal = diff.clone().or_else(|| {
            let rename = |e: &Expr| Expr::group(e.substitute("pi", &Expr::var("pi_")));
            Poly::from_expr(&Expr::minus(rename(&l), rename(&r)))
        });
        if let Some(p) = &literal
            && let Some(solution) = solve_literal(steps.clone(), lhs, rhs, p, &var, st)
        {
            return Ok(solution);
        }
        // A letter in a denominator (`v = d / t` for t): cross-multiply first.
        if literal.is_none() {
            let (ln, ld) = to_fraction(&l);
            let (rn, rd) = to_fraction(&r);
            let (cl, cr) = (cross(ln, rd), cross(rn, ld));
            let rename = |e: &Expr| Expr::group(e.substitute("pi", &Expr::var("pi_")));
            if let Some(p) = Poly::from_expr(&Expr::minus(rename(&cl), rename(&cr))) {
                let mut cleared = steps.clone();
                cleared.push(Step::note(
                    Item::Equation(cl, cr),
                    "Multiply both sides by the denominators to remove the fractions",
                ));
                if let Some(solution) = solve_literal(cleared, lhs, rhs, &p, &var, st) {
                    return Ok(solution);
                }
            }
        }
        if let Some(solution) = solve_by_inversion(lhs, rhs, var_name(&var), st) {
            return Ok(solution);
        }
        return Err(EvalError::Unsupported(format!(
            "the equation contains other unknowns besides {var}, and it is not a polynomial in {var} of degree 1 or 2; this version can only rearrange those for a variable"
        )));
    }

    let (roots, notices) = match degree {
        Some(0 | 1) => match solve_linear(&mut steps, l, r, &var, rules)? {
            Linear::Value(x) => (vec![Root::Rational(x)], Vec::new()),
            outcome => {
                let identity = outcome == Linear::Identity;
                steps.push(Step::note(
                    Item::Text(if identity {
                        "Both sides are always equal.".into()
                    } else {
                        "The two sides are never equal.".into()
                    }),
                    if identity {
                        "The equation is an identity"
                    } else {
                        "The equation is a contradiction"
                    },
                ));
                let answer = if identity {
                    Answer::Items(vec![Item::Text(format!(
                        "Every value of {var} is a solution"
                    ))])
                } else {
                    Answer::Items(vec![Item::Text("No solution".into())])
                };
                let verification = Verification::Verified(
                    if identity {
                        "after the unknown cancels, both sides are the same number"
                    } else {
                        "after the unknown cancels, the sides are different numbers"
                    }
                    .into(),
                );
                return Ok(steps_solution(
                    &format!("Solve for {var}"),
                    Item::Equation(lhs.clone(), rhs.clone()),
                    steps,
                    answer,
                    verification,
                    st.fractions,
                ));
            }
        },
        Some(2) => solve_quadratic(&mut steps, l, r, &var, rules, st)?,
        Some(_) => solve_polynomial(&mut steps, l, r, &var, rules, st)?,
        None => solve_numerically(&mut steps, &l, &r, &var, st)?,
    };
    // A double root (x^2 = 0) is one solution.
    let roots = {
        let mut unique: Vec<Root> = Vec::new();
        for root in roots {
            if !unique.contains(&root) {
                unique.push(root);
            }
        }
        unique
    };

    let verification = verify_roots(&check_l, &check_r, &var, &roots, st.angle);
    let mut items: Vec<Item> = Vec::new();
    for root in &roots {
        let name = var.clone();
        match root {
            Root::Numeric(x) => items.push(Item::Approx {
                label: Some(name),
                value: *x,
                unit: None,
            }),
            Root::Rational(_) => items.push(Item::Equation(var_expr(&var), root.to_expr())),
            Root::Surd { .. } => {
                items.push(Item::Equation(var_expr(&var), root.to_expr()));
                items.push(Item::Approx {
                    label: Some(var.clone()),
                    value: root.to_f64(),
                    unit: None,
                });
            }
        }
    }
    if items.is_empty() {
        items.push(Item::Text("No real solutions".into()));
    }
    let mut solution = steps_solution(
        &format!("Solve for {var}"),
        Item::Equation(lhs.clone(), rhs.clone()),
        steps,
        Answer::Items(items),
        verification,
        st.fractions,
    );
    solution.notices = notices;
    solution.evidence = evidence_lines(&check_l, &check_r, &var, &roots, st.fractions);
    Ok(solution)
}

/// Substitution of each exact root into the equation, written out for the verification.
fn evidence_lines(l: &Expr, r: &Expr, var: &str, roots: &[Root], fractions: bool) -> Vec<String> {
    let (Some(pl), Some(pr)) = (Poly::from_expr(l), Poly::from_expr(r)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for root in roots {
        let Root::Rational(x) = root else { continue };
        let values = BTreeMap::from([(var.to_string(), x.clone())]);
        let (Some(lv), Some(rv)) = (pl.eval(&values), pr.eval(&values)) else {
            continue;
        };
        let with = Expr::Num(x.clone());
        if roots.len() > 1 {
            out.push(format!("{var} = {}", rational_text(x, fractions)));
        }
        out.push(format!(
            "{} = {}",
            expr_text(&l.substitute(var, &with), fractions),
            expr_text(&r.substitute(var, &with), fractions)
        ));
        out.push(format!(
            "{} = {} [ok]",
            rational_text(&lv, fractions),
            rational_text(&rv, fractions)
        ));
    }
    out
}

fn coefficient_of(e: &Expr, var: &str, k: u32) -> BigRational {
    Poly::from_expr(e).map_or_else(BigRational::zero, |p| {
        p.coeff_in(var, k).as_constant().unwrap_or_default()
    })
}

fn has_var(e: &Expr, var: &str) -> bool {
    e.contains_var(var)
}

/// `c(inner) = r` where `r` has no unknown: returns `(c, inner)`.
fn leading_factor(l: &Expr, r: &Expr, var: &str) -> Option<(BigRational, Expr)> {
    if has_var(r, var) {
        return None;
    }
    match l {
        Expr::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } => match (&**lhs, &**rhs) {
            (Expr::Num(c), Expr::Group(inner)) | (Expr::Group(inner), Expr::Num(c))
                if !c.is_zero() && !c.is_one() =>
            {
                Some((c.clone(), (**inner).clone()))
            }
            _ => None,
        },
        _ => None,
    }
}

#[derive(Debug, PartialEq)]
enum Linear {
    Value(BigRational),
    /// The unknown cancelled and both sides are equal.
    Identity,
    /// The unknown cancelled and the sides differ.
    Contradiction,
}

/// Solves a linear equation, narrating each balancing operation.
fn solve_linear(
    steps: &mut Vec<Step>,
    mut l: Expr,
    mut r: Expr,
    var: &str,
    rules: Rules,
) -> Result<Linear, EvalError> {
    let fractions = rules.fractions;
    // 2(x + 3) = 14: divide by the outer factor first.
    if let Some((c, inner)) = leading_factor(&l, &r, var) {
        let rr = if matches!(r, Expr::Binary { .. }) {
            Expr::group(r.clone())
        } else {
            r.clone()
        };
        l = inner;
        r = Expr::over(rr, Expr::Num(c.clone()));
        steps.push(Step::note(
            Item::Equation(l.clone(), r.clone()),
            format!("Divide both sides by {}", fr(&c, fractions)),
        ));
    }
    (l, r) = simplify_sides(steps, l, r, rules);

    let (al, ar) = (coefficient_of(&l, var, 1), coefficient_of(&r, var, 1));
    if al.is_zero() && !ar.is_zero() {
        std::mem::swap(&mut l, &mut r);
        steps.push(Step::note(
            Item::Equation(l.clone(), r.clone()),
            "Swap the sides so the unknown is on the left",
        ));
    }
    // Unknown on both sides: move it left.
    let right_coefficient = coefficient_of(&r, var, 1);
    if !right_coefficient.is_zero() {
        let term = monomial_expr(
            &BTreeMap::from([(var.to_string(), 1)]),
            &right_coefficient.abs(),
        );
        let (op, verb) = if right_coefficient.is_positive() {
            (BinOp::Sub, "Subtract")
        } else {
            (BinOp::Add, "Add")
        };
        l = Expr::binary(op, l, term.clone());
        r = Expr::binary(op, r, term.clone());
        steps.push(Step::note(
            Item::Equation(l.clone(), r.clone()),
            format!(
                "{verb} {} {} both sides",
                expr_text(&term, fractions),
                if op == BinOp::Sub { "from" } else { "to" }
            ),
        ));
        (l, r) = simplify_sides(steps, l, r, rules);
    }
    // Constant on the left: move it right.
    let constant = coefficient_of(&l, var, 0);
    if !constant.is_zero() && has_var(&l, var) {
        let (op, verb) = if constant.is_positive() {
            (BinOp::Sub, "Subtract")
        } else {
            (BinOp::Add, "Add")
        };
        let k = Expr::Num(constant.abs());
        l = Expr::binary(op, l, k.clone());
        r = Expr::binary(op, r, k.clone());
        steps.push(Step::note(
            Item::Equation(l.clone(), r.clone()),
            format!(
                "{verb} {} {} both sides",
                expr_text(&k, fractions),
                if op == BinOp::Sub { "from" } else { "to" }
            ),
        ));
        (l, r) = simplify_sides(steps, l, r, rules);
    }
    // Divide by the coefficient.
    let a = coefficient_of(&l, var, 1);
    if a.is_zero() {
        let (lc, rc) = (
            Poly::from_expr(&l).and_then(|p| p.as_constant()),
            Poly::from_expr(&r).and_then(|p| p.as_constant()),
        );
        return Ok(if lc == rc {
            Linear::Identity
        } else {
            Linear::Contradiction
        });
    }
    if !a.is_one() {
        l = var_expr(var);
        let (note, new_r) = if a == -BigRational::one() {
            (
                "Multiply both sides by -1".to_string(),
                Expr::negated(r.clone()),
            )
        } else {
            (
                format!("Divide both sides by {}", fr(&a, fractions)),
                Expr::over(r.clone(), Expr::Num(a.clone())),
            )
        };
        r = new_r;
        steps.push(Step::note(Item::Equation(l.clone(), r.clone()), note));
        (l, r) = simplify_sides(steps, l, r, rules);
    }
    let _ = l;
    Poly::from_expr(&r)
        .and_then(|p| p.as_constant())
        .map(Linear::Value)
        .ok_or_else(|| EvalError::Invalid("could not isolate the unknown".into()))
}

/// Moves everything to the left: `l - r = 0`, in standard form.
fn standard_zero_form(steps: &mut Vec<Step>, l: Expr, r: Expr, rules: Rules) -> Expr {
    let zero = matches!(&r, Expr::Num(n) if n.is_zero());
    let mut left = l;
    if !zero {
        let wrapped = if matches!(r, Expr::Binary { .. }) {
            Expr::group(r.clone())
        } else {
            r.clone()
        };
        left = Expr::minus(left, wrapped);
        steps.push(Step::note(
            Item::Equation(left.clone(), Expr::int(0)),
            format!(
                "Subtract {} from both sides so one side is 0",
                expr_text(&r, rules.fractions)
            ),
        ));
    }
    let (l2, _) = simplify_sides(steps, left, Expr::int(0), rules);
    l2
}

pub(super) fn solve_quadratic(
    steps: &mut Vec<Step>,
    l: Expr,
    r: Expr,
    var: &str,
    rules: Rules,
    st: &Settings,
) -> Result<(Vec<Root>, Vec<String>), EvalError> {
    let left = standard_zero_form(steps, l, r, rules);
    quadratic_from_zero_form(steps, left, var, rules, st)
}

/// Solves `left = 0` for a quadratic `left`.
fn quadratic_from_zero_form(
    steps: &mut Vec<Step>,
    mut left: Expr,
    var: &str,
    rules: Rules,
    st: &Settings,
) -> Result<(Vec<Root>, Vec<String>), EvalError> {
    let fractions = rules.fractions;
    let x = var_expr(var);
    let env = Env {
        angle: st.angle,
        auto: false,
    };
    let mut poly =
        Poly::from_expr(&left).ok_or_else(|| EvalError::Invalid("expected a polynomial".into()))?;
    let mut cs = poly
        .coefficients(var)
        .ok_or_else(|| EvalError::Invalid("expected one unknown".into()))?;

    // Clear fractions so a, b and c are whole numbers.
    let (ints, lcm) = super::poly::clear_denominators(&cs);
    if !lcm.is_one() {
        let scale = BigRational::from_integer(lcm.clone());
        left = Expr::times(Expr::Num(scale.clone()), Expr::group(left));
        steps.push(Step::note(
            Item::Equation(left.clone(), Expr::int(0)),
            format!("Multiply both sides by {lcm} to clear the fractions"),
        ));
        left = simplify_sides(steps, left, Expr::int(0), rules).0;
        poly = Poly::from_expr(&left).expect("polynomial");
        cs = poly.coefficients(var).expect("univariate");
        let _ = ints;
    }
    let (c, b, a) = (
        cs[0].to_integer(),
        cs.get(1).cloned().unwrap_or_default().to_integer(),
        cs[2].to_integer(),
    );
    let (ar, br, cr) = (
        BigRational::from_integer(a.clone()),
        BigRational::from_integer(b.clone()),
        BigRational::from_integer(c.clone()),
    );
    steps.push(Step::note(
        Item::Text(format!("a = {a}, b = {b}, c = {c}")),
        "Match the form a*x^2 + b*x + c = 0".replace("x", var),
    ));

    let mut roots: Vec<Root> = Vec::new();
    let mut notices: Vec<String> = Vec::new();

    if c.is_zero() {
        // x(ax + b) = 0
        let inner = Expr::group(poly_linear_expr(&ar, &br, var));
        let factored = Expr::times(x.clone(), inner.clone());
        steps.push(Step::note(
            Item::Equation(factored, Expr::int(0)),
            format!("Factor out {var}"),
        ));
        steps.push(Step::note(
            Item::Text(format!(
                "{var} = 0   or   {} = 0",
                expr_text(&poly_linear_expr(&ar, &br, var), fractions)
            )),
            "A product is zero when one of its factors is zero",
        ));
        let Linear::Value(second) = solve_linear(
            steps,
            poly_linear_expr(&ar, &br, var),
            Expr::int(0),
            var,
            rules,
        )?
        else {
            return Err(EvalError::Invalid("unexpected degenerate factor".into()));
        };
        roots.push(Root::Rational(BigRational::zero()));
        roots.push(Root::Rational(second));
    } else if b.is_zero() {
        // a x^2 + c = 0
        let mut l = left.clone();
        let mut r = Expr::int(0);
        let k = Expr::Num(cr.abs());
        let (op, verb, prep) = if cr.is_positive() {
            (BinOp::Sub, "Subtract", "from")
        } else {
            (BinOp::Add, "Add", "to")
        };
        l = Expr::binary(op, l, k.clone());
        r = Expr::binary(op, r, k.clone());
        steps.push(Step::note(
            Item::Equation(l.clone(), r.clone()),
            format!("{verb} {} {prep} both sides", expr_text(&k, fractions)),
        ));
        (l, r) = simplify_sides(steps, l, r, rules);
        if !ar.is_one() {
            l = Expr::power(x.clone(), Expr::int(2));
            r = Expr::over(r, Expr::Num(ar.clone()));
            steps.push(Step::note(
                Item::Equation(l.clone(), r.clone()),
                format!("Divide both sides by {}", fr(&ar, fractions)),
            ));
            (l, r) = simplify_sides(steps, l, r, rules);
        }
        let _ = l;
        let q = Poly::from_expr(&r)
            .and_then(|p| p.as_constant())
            .ok_or_else(|| EvalError::Invalid("could not isolate the square".into()))?;
        if q.is_negative() {
            steps.push(Step::note(
                Item::Text(format!(
                    "{var}^2 = {} is negative, and no real number squares to a negative.",
                    fr(&q, fractions)
                )),
                "A square cannot be negative",
            ));
            let (k, m) = split_square(&(q.abs().numer() * q.abs().denom()));
            notices.push(format!(
                "Complex solutions: {var} = +/- {}",
                imaginary(&k, &m, q.abs().denom())
            ));
        } else {
            let (k, m) = split_square(&(q.numer() * q.denom()));
            let root = if m.is_one() {
                Root::Rational(BigRational::new(k, q.denom().clone()))
            } else {
                Root::Surd {
                    p: BigRational::zero(),
                    q: BigRational::new(k, q.denom().clone()),
                    m,
                }
            };
            steps.push(Step::note(
                Item::Text(format!(
                    "{var} = +/- {}",
                    expr_text(&root.to_expr(), fractions)
                )),
                "Take the square root of both sides (there are two roots, + and -)",
            ));
            roots.push(negate_root(&root));
            roots.push(root);
            roots.sort_by(|a, b| a.to_f64().total_cmp(&b.to_f64()));
            roots.dedup();
        }
    } else {
        steps.push(Step::note(
            Item::Text(format!("{var} = (-b +/- sqrt(b^2 - 4ac)) / (2a)")),
            "Use the quadratic formula",
        ));
        let d_label = Expr::var("D");
        let disc_expr = Expr::minus(
            Expr::power(Expr::Num(br.clone()), Expr::int(2)),
            Expr::times(
                Expr::times(Expr::int(4), Expr::Num(ar.clone())),
                Expr::Num(cr.clone()),
            ),
        );
        let d = arithmetic_steps(
            steps,
            &d_label,
            disc_expr,
            "Compute the discriminant D = b^2 - 4ac",
            &env,
        )?;
        let two_a = Expr::times(Expr::int(2), Expr::Num(ar.clone()));
        if d.is_zero() {
            let expr = Expr::over(Expr::Num(-br.clone()), two_a);
            let v = arithmetic_steps(
                steps,
                &x,
                expr,
                "D = 0, so there is exactly one solution: x = -b / (2a)",
                &env,
            )?;
            roots.push(Root::Rational(v));
        } else if d.is_negative() {
            steps.push(Step::note(
                Item::Text(format!(
                    "D = {} is negative, so there are no real solutions.",
                    fr(&d, fractions)
                )),
                "Check the sign of the discriminant",
            ));
            let (k, m) = split_square(&d.abs().to_integer());
            // x = -b/2a +/- (sqrt(-D) / 2|a|) i, with the square factors taken out of sqrt(-D)
            let two_a = BigRational::from_integer(BigInt::from(2)) * &ar;
            let re = -&br / &two_a;
            let coefficient = BigRational::new(k, BigInt::one()) / two_a.abs();
            let coefficient_text = if coefficient.is_one() {
                String::new()
            } else if coefficient.is_integer() {
                fr(&coefficient, fractions)
            } else {
                format!("({})", fr(&coefficient, fractions))
            };
            let imaginary_part = if m.is_one() {
                format!("{coefficient_text}i")
            } else {
                format!("{coefficient_text}sqrt({m}) i")
            };
            let real_part = if re.is_zero() {
                String::new()
            } else {
                format!("{} ", fr(&re, fractions))
            };
            notices.push(format!(
                "Complex solutions: {var} = {real_part}+/- {imaginary_part}"
            ));
        } else {
            let (k, m) = split_square(&d.to_integer());
            if m.is_one() {
                for (sign, name) in [(1, format!("{var}1")), (-1, format!("{var}2"))] {
                    let op = if sign == 1 { BinOp::Add } else { BinOp::Sub };
                    let numerator = Expr::group(Expr::binary(
                        op,
                        Expr::Num(-br.clone()),
                        Expr::call("sqrt", vec![Expr::Num(d.clone())]),
                    ));
                    let label = Expr::var(&name);
                    let v = arithmetic_steps(
                        steps,
                        &label,
                        Expr::over(numerator, two_a.clone()),
                        if sign == 1 {
                            "D > 0, so there are two solutions; first with +"
                        } else {
                            "Second solution with -"
                        },
                        &env,
                    )?;
                    roots.push(Root::Rational(v));
                }
                roots.sort_by(|a, b| a.to_f64().total_cmp(&b.to_f64()));
            } else {
                if !k.is_one() {
                    steps.push(Step::note(
                        Item::Equation(
                            Expr::call("sqrt", vec![Expr::Num(d.clone())]),
                            Expr::times(
                                Expr::Num(BigRational::from_integer(k.clone())),
                                Expr::call(
                                    "sqrt",
                                    vec![Expr::Num(BigRational::from_integer(m.clone()))],
                                ),
                            ),
                        ),
                        "D is not a perfect square; simplify the radical",
                    ));
                } else {
                    steps.push(Step::note(
                        Item::Text(format!(
                            "sqrt({d}) is irrational, so the solutions are irrational."
                        )),
                        "D is not a perfect square",
                    ));
                }
                let two_a_value = BigRational::from_integer(BigInt::from(2)) * &ar;
                let p = -&br / &two_a_value;
                let q = BigRational::from_integer(k) / &two_a_value;
                let plus = Root::Surd {
                    p: p.clone(),
                    q: q.clone(),
                    m: m.clone(),
                };
                let minus = Root::Surd { p, q: -q, m };
                let (hi, lo) = if plus.to_f64() >= minus.to_f64() {
                    (plus, minus)
                } else {
                    (minus, plus)
                };
                steps.push(Step::note(
                    Item::Equation(x.clone(), hi.to_expr()),
                    "Substitute into the formula and reduce the fraction (root with +)",
                ));
                steps.push(Step::note(
                    Item::Equation(x.clone(), lo.to_expr()),
                    "Root with -",
                ));
                roots.push(lo);
                roots.push(hi);
            }
        }
    }
    Ok((roots, notices))
}

/// The imaginary part of a complex root: `i`, or `i * radical` (written as `radical * i`).
fn imaginary(k: &BigInt, m: &BigInt, denom: &BigInt) -> String {
    let radical = complex_radical(k, m, denom);
    if radical == "1" {
        "i".into()
    } else {
        format!("{radical} * i")
    }
}

fn complex_radical(k: &BigInt, m: &BigInt, denom: &BigInt) -> String {
    let radical = if m.is_one() {
        k.to_string()
    } else if k.is_one() {
        format!("sqrt({m})")
    } else {
        format!("{k} * sqrt({m})")
    };
    if denom.is_one() {
        radical
    } else {
        format!("({radical}) / {denom}")
    }
}

fn negate_root(r: &Root) -> Root {
    match r {
        Root::Rational(x) => Root::Rational(-x),
        Root::Surd { p, q, m } => Root::Surd {
            p: -p,
            q: -q,
            m: m.clone(),
        },
        Root::Numeric(x) => Root::Numeric(-x),
    }
}

fn poly_linear_expr(a: &BigRational, b: &BigRational, var: &str) -> Expr {
    Poly::from_coefficients(var, &[b.clone(), a.clone()]).to_expr(Some(var))
}

pub(super) fn solve_polynomial(
    steps: &mut Vec<Step>,
    l: Expr,
    r: Expr,
    var: &str,
    rules: Rules,
    st: &Settings,
) -> Result<(Vec<Root>, Vec<String>), EvalError> {
    let fractions = rules.fractions;
    let left = standard_zero_form(steps, l, r, rules);
    let poly = Poly::from_expr(&left).expect("polynomial");
    let mut notices = Vec::new();
    steps.push(Step::section(
        "Factor",
        Item::Equation(left.clone(), Expr::int(0)),
    ));
    let factored = factor_polynomial(steps, &poly, var, fractions)?;
    let mut roots: Vec<Root> = Vec::new();
    if factored.x_power >= 1 {
        roots.push(Root::Rational(BigRational::zero()));
    }
    steps.push(Step::note(
        Item::Text("Set each factor equal to zero and solve".into()),
        "A product is zero when one of its factors is zero",
    ));
    for (factor, _) in &factored.factors {
        let cs = factor.coefficients(var).expect("univariate");
        match factor.degree_in(var) {
            1 => {
                let root = -&cs[0] / &cs[1];
                steps.push(Step::note(
                    Item::Equation(var_expr(var), Expr::Num(root.clone())),
                    format!(
                        "{} = 0 gives {var} = {}",
                        expr_text(&factor.to_expr(Some(var)), fractions),
                        fr(&root, fractions)
                    ),
                ));
                roots.push(Root::Rational(root));
            }
            2 => {
                steps.push(Step::section(
                    "Quadratic",
                    Item::Equation(factor.to_expr(Some(var)), Expr::int(0)),
                ));
                let (found, complex) =
                    quadratic_from_zero_form(steps, factor.to_expr(Some(var)), var, rules, st)?;
                roots.extend(found);
                notices.extend(complex);
            }
            _ => {
                let f = |x: f64| {
                    float_eval(
                        &factor.to_expr(Some(var)),
                        &BTreeMap::from([(var.to_string(), x)]),
                        &Env {
                            angle: st.angle,
                            auto: false,
                        },
                    )
                };
                let found = find_roots(&f, -SCAN_RANGE, SCAN_RANGE, SCAN_SAMPLES);
                steps.push(Step::note(
                    Item::Text(format!(
                        "{} has no rational roots and is not quadratic: roots are approximated numerically.",
                        expr_text(&factor.to_expr(Some(var)), fractions)
                    )),
                    "Numerical root finding",
                ));
                for (i, root) in found.iter().enumerate() {
                    if i < SHOWN_NUMERIC_ROOTS {
                        steps.push(Step::note(
                            Item::Text(root.log.join("\n")),
                            format!(
                                "Refine root {} with Newton's method (bisection as a safeguard)",
                                i + 1
                            ),
                        ));
                    }
                    roots.push(Root::Numeric(root.root));
                }
                notices.push("Roots of the higher-degree factor are numerical approximations; complex roots are not searched.".into());
            }
        }
    }
    roots.sort_by(|a, b| a.to_f64().total_cmp(&b.to_f64()));
    roots.dedup_by(|a, b| a == b);
    if !factored.complete {
        notices.push("A higher-degree factor may factor further over the rationals; only rational roots, quadratics and numerical roots were searched.".into());
    }
    Ok((roots, notices))
}

/// A formula with several letters, rearranged for one of them: `v = u + a*t` for `t` gives
/// `t = (v - u) / a`. Works when the equation is a polynomial of degree 1 or 2 in the unknown.
fn solve_literal(
    mut steps: Vec<Step>,
    lhs: &Expr,
    rhs: &Expr,
    diff: &Poly,
    var: &str,
    st: &Settings,
) -> Option<crate::solution::Solution> {
    let degree = diff.degree_in(var);
    // Only the highest power and a constant term: r^2 = A / pi, r^3 = 3V / (4 pi).
    let pure_power = degree >= 2 && (1..degree).all(|k| diff.coeff_in(var, k).is_zero());
    if !(1..=2).contains(&degree) && !pure_power {
        return None;
    }
    let coefficient = |k: u32| diff.coeff_in(var, k);
    let sum_wrapped = |e: Expr| {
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
    };
    let quotient = |top: &Poly, bottom: &Poly, sqrt: Option<(bool, &Expr)>| {
        // Lead with a positive denominator: (u - v) / (-a) reads better as (v - u) / a.
        let flip = bottom
            .ordered_terms(None)
            .first()
            .is_some_and(|(_, c)| c.is_negative());
        let (top, bottom) = if flip {
            (top.neg(), bottom.neg())
        } else {
            (top.clone(), bottom.clone())
        };
        let top = match sqrt {
            None => top.to_expr(None),
            Some((plus, root)) if top.is_zero() => {
                if plus {
                    root.clone()
                } else {
                    Expr::negated(root.clone())
                }
            }
            Some((plus, root)) => {
                if plus {
                    Expr::plus(top.to_expr(None), root.clone())
                } else {
                    Expr::minus(top.to_expr(None), root.clone())
                }
            }
        };
        let bottom = &bottom;
        let denominator = bottom.to_expr(None);
        if bottom
            .as_constant()
            .is_some_and(|c| c == BigRational::one())
        {
            top
        } else if matches!(denominator, Expr::Binary { .. } | Expr::Neg(_)) {
            Expr::over(sum_wrapped(top), Expr::group(denominator))
        } else {
            Expr::over(sum_wrapped(top), denominator)
        }
    };
    steps.push(Step::note(
        Item::Equation(diff.to_expr(Some(var)), Expr::int(0)),
        format!("Move everything to one side; the other letters are treated as known numbers, and {var} is the unknown"),
    ));
    let solutions: Vec<Expr> = if pure_power {
        let (a, c) = (coefficient(degree), coefficient(0));
        steps.push(Step::note(
            Item::Equation(
                Expr::power(Expr::var(var), Expr::int(i64::from(degree))),
                quotient(&c.neg(), &a, None),
            ),
            format!("Only {var}^{degree} contains {var}: divide by its coefficient"),
        ));
        let ratio = quotient(&c.neg(), &a, None);
        let root = if degree == 2 {
            Expr::call("sqrt", vec![ratio])
        } else {
            Expr::call("root", vec![ratio, Expr::int(i64::from(degree))])
        };
        if degree.is_multiple_of(2) {
            vec![root.clone(), Expr::negated(root)]
        } else {
            vec![root]
        }
    } else if degree == 1 {
        let (a, b) = (coefficient(1), coefficient(0));
        steps.push(Step::note(
            Item::Equation(
                Expr::times(sum_wrapped(a.to_expr(None)), Expr::var(var)),
                b.neg().to_expr(None),
            ),
            format!(
                "Collect the terms with {var}: ({}) * {var} + ({}) = 0",
                expr_text(&a.to_expr(None), true),
                expr_text(&b.to_expr(None), true)
            ),
        ));
        vec![quotient(&b.neg(), &a, None)]
    } else {
        let (a, b, c) = (coefficient(2), coefficient(1), coefficient(0));
        let four = BigRational::from_integer(4.into());
        let discriminant = b.mul(&b).sub(&a.mul(&c).scale(&four));
        steps.push(Step::note(
            Item::Equation(Expr::var("discriminant"), discriminant.to_expr(None)),
            "Quadratic formula: the discriminant is b^2 - 4ac",
        ));
        let root = Expr::call("sqrt", vec![discriminant.to_expr(None)]);
        let two_a = a.scale(&BigRational::from_integer(2.into()));
        [true, false]
            .iter()
            .map(|plus| quotient(&b.neg(), &two_a, Some((*plus, &root))))
            .collect()
    };
    Some(finish_literal(
        steps,
        lhs,
        rhs,
        solutions,
        &diff.variables(),
        var,
        st,
    ))
}

/// Verifies rearranged solutions by sample substitution and builds the solution.
fn finish_literal(
    steps: Vec<Step>,
    lhs: &Expr,
    rhs: &Expr,
    solutions: Vec<Expr>,
    letters: &[String],
    var: &str,
    st: &Settings,
) -> crate::solution::Solution {
    let solutions: Vec<Expr> = solutions
        .iter()
        .map(|e| e.substitute("pi_", &Expr::var("pi")))
        .collect();
    // Check by substituting sample numbers for every other letter.
    let others: Vec<String> = letters
        .iter()
        .filter(|v| *v != var && *v != "pi_" && *v != "pi" && *v != "e")
        .cloned()
        .collect();
    let env = Env {
        angle: st.angle,
        auto: false,
    };
    let mut agreed = 0;
    let mut failed = None;
    for round in 0..3 {
        let mut values: BTreeMap<String, f64> = others
            .iter()
            .enumerate()
            .map(|(i, name)| (name.clone(), 1.3 + 0.9 * i as f64 + 0.4 * f64::from(round)))
            .collect();
        for solution in &solutions {
            let Some(x) = float_eval(solution, &values, &env).filter(|x| x.is_finite()) else {
                continue;
            };
            values.insert(var.to_string(), x);
            if let (Some(a), Some(b)) = (
                float_eval(lhs, &values, &env),
                float_eval(rhs, &values, &env),
            ) {
                if (a - b).abs() <= 1e-7 * (1.0 + a.abs().max(b.abs())) {
                    agreed += 1;
                } else {
                    failed = Some((a, b));
                }
            }
            values.remove(var);
        }
    }
    let verification = match (failed, agreed) {
        (Some((a, b)), _) => Verification::Failed(format!(
            "substituting sample numbers gives {a} on the left and {b} on the right"
        )),
        (None, 0) => {
            Verification::Unverified("no sample numbers gave a real solution to check".into())
        }
        (None, n) => Verification::ApproximatelyChecked(format!(
            "substituting sample numbers for the other letters makes both sides equal ({n} checks)"
        )),
    };
    let items = solutions
        .into_iter()
        .map(|e| Item::Equation(var_expr(var), e))
        .collect();
    let mut solution = steps_solution(
        &format!("Solve for {var}"),
        Item::Equation(lhs.clone(), rhs.clone()),
        steps,
        Answer::Items(items),
        verification,
        st.fractions,
    );
    solution.notices.push(format!(
        "{var} was found in terms of the other letters; the answer assumes any denominator is not zero."
    ));
    solution
}

/// Rearranges an equation where the unknown appears once, by undoing each operation in turn:
/// `T = 2 pi sqrt(L / g)` for `L` gives `L = g (T / (2 pi))^2`.
fn solve_by_inversion(
    lhs: &Expr,
    rhs: &Expr,
    var: &str,
    st: &Settings,
) -> Option<crate::solution::Solution> {
    let count = |e: &Expr| {
        let n = std::cell::Cell::new(0);
        e.any(|x| {
            if matches!(x, Expr::Ident(v) if v == var) {
                n.set(n.get() + 1);
            }
            false
        });
        n.get()
    };
    let (cl, cr) = (count(lhs), count(rhs));
    if cl + cr != 1 {
        return None;
    }
    let (mut inside, outside) = if cl == 1 {
        (lhs.clone(), rhs.clone())
    } else {
        (rhs.clone(), lhs.clone())
    };
    let wrap = |e: Expr| {
        if matches!(e, Expr::Binary { .. } | Expr::Neg(_)) {
            Expr::group(e)
        } else {
            e
        }
    };
    let mut targets = vec![outside];
    let mut steps: Vec<Step> = Vec::new();
    let has = |e: &Expr| count(e) == 1;
    loop {
        let current = match &inside {
            Expr::Group(g) => (**g).clone(),
            other => other.clone(),
        };
        let (next, text): (Expr, &str);
        let mut update: Vec<Expr> = Vec::new();
        match &current {
            Expr::Ident(n) if n == var => break,
            Expr::Binary {
                op: BinOp::Add,
                lhs: a,
                rhs: b,
            } => {
                let (keep, drop) = if has(a) { (a, b) } else { (b, a) };
                update = targets
                    .iter()
                    .map(|t| Expr::minus(t.clone(), wrap((**drop).clone())))
                    .collect();
                next = (**keep).clone();
                text = "Subtract the other term from both sides";
            }
            Expr::Binary {
                op: BinOp::Sub,
                lhs: a,
                rhs: b,
            } => {
                if has(a) {
                    update = targets
                        .iter()
                        .map(|t| Expr::plus(t.clone(), (**b).clone()))
                        .collect();
                    next = (**a).clone();
                    text = "Add the subtracted term to both sides";
                } else {
                    // a - b = t, so b = a - t.
                    update = targets
                        .iter()
                        .map(|t| Expr::minus(wrap((**a).clone()), wrap(t.clone())))
                        .collect();
                    next = (**b).clone();
                    text = "Move the term with the unknown to the other side";
                }
            }
            Expr::Binary {
                op: BinOp::Mul,
                lhs: a,
                rhs: b,
            } => {
                let (keep, drop) = if has(a) { (a, b) } else { (b, a) };
                update = targets
                    .iter()
                    .map(|t| Expr::over(wrap(t.clone()), wrap((**drop).clone())))
                    .collect();
                next = (**keep).clone();
                text = "Divide both sides by the other factor";
            }
            Expr::Binary {
                op: BinOp::Div,
                lhs: a,
                rhs: b,
            } => {
                if has(a) {
                    update = targets
                        .iter()
                        .map(|t| Expr::times(wrap(t.clone()), wrap((**b).clone())))
                        .collect();
                    next = (**a).clone();
                    text = "Multiply both sides by the denominator";
                } else {
                    update = targets
                        .iter()
                        .map(|t| Expr::over(wrap((**a).clone()), wrap(t.clone())))
                        .collect();
                    next = (**b).clone();
                    text = "Swap the unknown denominator with the other side";
                }
            }
            Expr::Binary {
                op: BinOp::Pow,
                lhs: a,
                rhs: n,
            } if has(a) && count(n) == 0 => {
                let even = matches!(&**n, Expr::Num(k) if k.is_integer() && (k.to_integer() % BigInt::from(2)).is_zero());
                let two = matches!(&**n, Expr::Num(k) if *k == BigRational::from_integer(2.into()));
                for t in &targets {
                    let root = if two {
                        Expr::call("sqrt", vec![t.clone()])
                    } else {
                        Expr::call("root", vec![t.clone(), (**n).clone()])
                    };
                    update.push(root.clone());
                    if even {
                        update.push(Expr::negated(root));
                    }
                }
                next = (**a).clone();
                text = "Take the root of both sides";
            }
            Expr::Binary {
                op: BinOp::Pow,
                lhs: a,
                rhs: n,
            } if has(n) && count(a) == 0 => {
                update = targets
                    .iter()
                    .map(|t| {
                        let top = Expr::call("ln", vec![t.clone()]);
                        if matches!(&**a, Expr::Ident(name) if name == "e") {
                            top
                        } else {
                            Expr::over(top, Expr::call("ln", vec![(**a).clone()]))
                        }
                    })
                    .collect();
                next = (**n).clone();
                text = "Take the logarithm of both sides";
            }
            Expr::Call { name, args } if args.len() == 1 && has(&args[0]) => {
                match name.as_str() {
                    "sqrt" => {
                        update = targets
                            .iter()
                            .map(|t| Expr::power(wrap(t.clone()), Expr::int(2)))
                            .collect();
                        text = "Square both sides";
                    }
                    "ln" => {
                        update = targets
                            .iter()
                            .map(|t| Expr::power(Expr::var("e"), wrap(t.clone())))
                            .collect();
                        text = "Raise e to both sides";
                    }
                    "log" => {
                        update = targets
                            .iter()
                            .map(|t| Expr::power(Expr::int(10), wrap(t.clone())))
                            .collect();
                        text = "Raise 10 to both sides";
                    }
                    _ => return None,
                }
                next = args[0].clone();
            }
            Expr::Neg(a) => {
                update = targets
                    .iter()
                    .map(|t| Expr::negated(wrap(t.clone())))
                    .collect();
                next = (**a).clone();
                text = "Multiply both sides by -1";
            }
            _ => return None,
        }
        targets = update;
        inside = next;
        steps.push(Step::note(
            Item::Equation(inside.clone(), targets[0].clone()),
            text,
        ));
        if steps.len() > 12 {
            return None;
        }
    }
    let mut letters: Vec<String> = lhs.variables().into_iter().chain(rhs.variables()).collect();
    letters.sort();
    letters.dedup();
    Some(finish_literal(steps, lhs, rhs, targets, &letters, var, st))
}

fn solve_numerically(
    steps: &mut Vec<Step>,
    l: &Expr,
    r: &Expr,
    var: &str,
    st: &Settings,
) -> Result<(Vec<Root>, Vec<String>), EvalError> {
    let diff = Expr::minus(Expr::group(l.clone()), Expr::group(r.clone()));
    let env = Env {
        angle: st.angle,
        auto: false,
    };
    let f = |x: f64| float_eval(&diff, &BTreeMap::from([(var.to_string(), x)]), &env);
    // Angles in degrees repeat every 360, so look at one full turn each way.
    let uses_trig = diff.any(
        |e| matches!(e, Expr::Call { name, .. } if ["sin", "cos", "tan"].contains(&name.as_str())),
    );
    let range = if st.angle == Angle::Degrees && uses_trig {
        360.0
    } else {
        SCAN_RANGE
    };
    if f(0.5).is_none() && f(1.5).is_none() {
        return Err(EvalError::Unsupported(
            "this equation uses functions or syntax that cannot be evaluated numerically".into(),
        ));
    }
    // An expression that is undefined everywhere (such as `x/0`) has no roots to find.
    let defined_somewhere = (0..=100)
        .map(|i| -range + 2.0 * range * f64::from(i) / 100.0 + 0.0137)
        .any(|x| f(x).is_some_and(f64::is_finite));
    if !defined_somewhere {
        return Err(EvalError::Domain(
            "the equation is undefined for every value of the unknown (for example, it divides by zero)"
                .into(),
        ));
    }
    steps.push(Step::note(
        Item::Equation(diff.clone(), Expr::int(0)),
        format!("This is not a polynomial equation, so move everything to one side and find the roots of f({var}) numerically"),
    ));
    steps.push(Step::note(
        Item::Text(format!(
            "Scan f({var}) from {} to {} at {} points and look for sign changes.",
            -range,
            range,
            SCAN_SAMPLES + 1
        )),
        "Bracket the roots",
    ));
    let mut found = find_roots(&f, -range, range, SCAN_SAMPLES);
    let mut range = range;
    // Nothing nearby: roots such as `log(x) = 2` (x = 100) lie farther out.
    if found.is_empty() && !uses_trig {
        let wide = 1.0e6;
        let farther = find_roots(&f, -wide, wide, SCAN_SAMPLES * 10);
        if !farther.is_empty() {
            found = farther;
            range = wide;
            steps.push(Step::note(
                Item::Text(format!("No roots between -{SCAN_RANGE} and {SCAN_RANGE}; widen the scan to -{wide} to {wide}.")),
                "Widen the search",
            ));
        }
    }
    for (i, root) in found.iter().take(SHOWN_NUMERIC_ROOTS).enumerate() {
        steps.push(Step::note(
            Item::Text(root.log.join("\n")),
            format!(
                "Refine root {} with Newton's method (bisection as a safeguard)",
                i + 1
            ),
        ));
    }
    let roots: Vec<Root> = found
        .iter()
        .map(|r| snap_root(&f, r.root).unwrap_or(Root::Numeric(r.root)))
        .collect();
    let all_exact = roots.iter().all(|r| !matches!(r, Root::Numeric(_)));
    let mut notices = vec![
        if all_exact {
            format!("Roots were searched for in [{}, {}]; each one was recognised as an exact fraction because it makes the equation zero.", -range, range)
        } else {
            format!("Numerical solution: roots were searched for in [{}, {}] and are approximations.", -range, range)
        },
        "Roots where the function touches zero without changing sign, and complex roots, are not found.".into(),
    ];
    if found.len() > SHOWN_NUMERIC_ROOTS {
        notices.push(format!(
            "Iterations are shown for the first {SHOWN_NUMERIC_ROOTS} of {} roots.",
            found.len()
        ));
    }
    if st.angle == Angle::Degrees && diff.any(|e| matches!(e, Expr::Call { name, .. } if ["sin", "cos", "tan"].contains(&name.as_str()))) {
        notices.push("Trigonometric functions use degrees (change with /angle).".into());
    }
    Ok((roots, notices))
}

/// A numeric root that is really a small fraction (such as 9 or 3/2): the fraction makes the
/// function zero to floating-point precision, so it is reported exactly.
fn snap_root(f: &impl Fn(f64) -> Option<f64>, x: f64) -> Option<Root> {
    for q in 1..=12i64 {
        let p = (x * q as f64).round();
        let candidate = p / q as f64;
        if (x - candidate).abs() > 1e-9 * (1.0 + x.abs()) || p.abs() > 1e9 {
            continue;
        }
        if f(candidate).is_some_and(|v| v.abs() < 1e-12) {
            return Some(Root::Rational(BigRational::new(
                BigInt::from(p as i64),
                BigInt::from(q),
            )));
        }
    }
    None
}

fn verify_roots(lhs: &Expr, rhs: &Expr, var: &str, roots: &[Root], angle: Angle) -> Verification {
    if roots.is_empty() {
        return Verification::Unverified(
            "no real solutions were found, so there is nothing to substitute".into(),
        );
    }
    let diff = Poly::from_expr(&Expr::minus(
        Expr::group(lhs.clone()),
        Expr::group(rhs.clone()),
    ));
    // Exact: substitute into the original equation.
    if let Some(p) = &diff
        && let Some(coeffs) = p.coefficients(var)
        && roots.iter().all(|r| !matches!(r, Root::Numeric(_)))
    {
        return if roots.iter().all(|r| is_exact_root(&coeffs, r)) {
            Verification::Verified(format!(
                "substituting each solution into the original equation gives left side = right side exactly ({} checked)",
                roots.len()
            ))
        } else {
            Verification::Failed("a solution does not satisfy the original equation".into())
        };
    }
    // Numeric residual.
    let env = Env { angle, auto: false };
    let diff_expr = Expr::minus(Expr::group(lhs.clone()), Expr::group(rhs.clone()));
    let mut worst = 0.0f64;
    for root in roots {
        let x = root.to_f64();
        match float_eval(&diff_expr, &BTreeMap::from([(var.to_string(), x)]), &env) {
            Some(v) => worst = worst.max(v.abs() / (1.0 + x.abs())),
            None => {
                return Verification::Unverified(
                    "the equation could not be evaluated at the solution".into(),
                );
            }
        }
    }
    if worst < 1e-8 {
        Verification::ApproximatelyChecked(if worst == 0.0 {
            "substituting the solutions gives a residual of 0 within floating-point precision"
                .to_string()
        } else {
            format!("substituting the solutions leaves a residual of at most {worst:.1e}")
        })
    } else {
        Verification::Failed(format!(
            "substituting a solution leaves a residual of {worst:.1e}"
        ))
    }
}

/// Re-exported for the system and physics engines.
pub fn rewrite_to_standard(steps: &mut Vec<Step>, e: &Expr, fractions: bool) -> Expr {
    let rules = Rules {
        expand: true,
        fractions,
    };
    push_rewrites(steps, e, rules, &Item::Expr, "")
}

/// Two equations in two unknowns where one is linear in one unknown, by substitution:
/// `x^2 + y^2 = 25; x = 3` or `y = x^2; y = x + 2`.
pub fn solve_by_substitution(
    equations: &[(Expr, Expr)],
    st: &Settings,
) -> Option<crate::solution::Solution> {
    use crate::solution::{Answer, Item, Step, Verification};
    if equations.len() != 2 {
        return None;
    }
    let mut names: Vec<String> = Vec::new();
    for (l, r) in equations {
        for v in l.variables().into_iter().chain(r.variables()) {
            if v != "pi" && v != "e" && !names.contains(&v) {
                names.push(v);
            }
        }
    }
    names.sort();
    if names.len() != 2 {
        return None;
    }
    let diffs: Vec<Poly> = equations
        .iter()
        .map(|(l, r)| Poly::from_expr(&Expr::minus(Expr::group(l.clone()), Expr::group(r.clone()))))
        .collect::<Option<_>>()?;
    // Pick an equation and an unknown it is linear in, preferring the simplest expression.
    let mut pick: Option<(usize, usize, BigRational)> = None;
    for (i, d) in diffs.iter().enumerate() {
        for (j, v) in names.iter().enumerate() {
            if d.degree_in(v) == 1
                && let Some(c) = d.coeff_in(v, 1).as_constant()
                && !c.is_zero()
            {
                let other = &names[1 - j];
                let score = d.degree_in(other);
                if pick
                    .as_ref()
                    .is_none_or(|(pi, pj, _)| score < diffs[*pi].degree_in(&names[1 - *pj]))
                {
                    pick = Some((i, j, c));
                }
            }
        }
    }
    let (i, j, c) = pick?;
    let (v, w) = (names[j].clone(), names[1 - j].clone());
    let rest = diffs[i]
        .coeff_in(&v, 0)
        .neg()
        .scale(&(BigRational::one() / c));
    let v_expr = rest.to_expr(None);
    let (l2, r2) = &equations[1 - i];
    let (l2, r2) = (
        l2.substitute(&v, &Expr::group(v_expr.clone())),
        r2.substitute(&v, &Expr::group(v_expr.clone())),
    );
    let mut steps = vec![
        Step::note(
            Item::Equation(Expr::var(&v), v_expr.clone()),
            format!("Solve equation {} for {v}", i + 1),
        ),
        Step::note(
            Item::Equation(l2.clone(), r2.clone()),
            format!("Substitute that into equation {}; only {w} is left", 2 - i),
        ),
    ];
    let sub = solve_equation(&l2, &r2, Some(&w), st).ok()?;
    steps.extend(sub.steps.iter().cloned());
    let Answer::Items(items) = &sub.answer else {
        return None;
    };
    let roots: Vec<Expr> = items
        .iter()
        .filter_map(|it| match it {
            Item::Equation(Expr::Ident(n), e) if *n == w => Some(e.clone()),
            _ => None,
        })
        .collect();
    if roots.is_empty() {
        return Some(crate::solution::Solution {
            answer: Answer::Items(vec![Item::Text("No real solutions".into())]),
            steps,
            title: Some("Solve the system".into()),
            input: Item::Text(
                equations
                    .iter()
                    .map(|(l, r)| {
                        format!(
                            "{} = {}",
                            expr_text(l, st.fractions),
                            expr_text(r, st.fractions)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(";  "),
            ),
            ..sub
        });
    }
    let env = Env {
        angle: st.angle,
        auto: false,
    };
    let mut pairs: Vec<(Expr, Expr)> = Vec::new();
    let mut worst: f64 = 0.0;
    for root in &roots {
        let value = v_expr.substitute(&w, &Expr::group(root.clone()));
        let reduced = super::arithmetic::simplify(&value, &env).ok()?;
        let exact = match reduced.answer {
            Answer::Value(x) => x.as_rational().map(|r| Expr::Num(r.clone()))?,
            Answer::Symbolic { exact, .. } => exact,
            _ => return None,
        };
        // Check both original equations numerically.
        let vals = |e: &Expr| float_eval(e, &std::collections::BTreeMap::new(), &env);
        for (l, r) in equations {
            let sub_all = |e: &Expr| {
                e.substitute(&w, &Expr::group(root.clone()))
                    .substitute(&v, &Expr::group(exact.clone()))
            };
            let (a, b) = (vals(&sub_all(l))?, vals(&sub_all(r))?);
            worst = worst.max((a - b).abs() / (1.0 + a.abs().max(b.abs())));
        }
        pairs.push((root.clone(), exact));
    }
    let fractions = st.fractions;
    steps.push(Step::note(
        Item::Text(
            pairs
                .iter()
                .map(|(wr, vr)| {
                    format!(
                        "{w} = {}  gives  {v} = {}",
                        expr_text(wr, fractions),
                        expr_text(vr, fractions)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        format!("Put each {w} back into the equation for {v}"),
    ));
    let answer = Answer::Items(
        pairs
            .iter()
            .map(|(wr, vr)| {
                let (first, second) = if names[0] == v { (vr, wr) } else { (wr, vr) };
                let mut line = format!(
                    "{} = {},  {} = {}",
                    names[0],
                    expr_text(first, fractions),
                    names[1],
                    expr_text(second, fractions)
                );
                if !(matches!(first, Expr::Num(_)) && matches!(second, Expr::Num(_)))
                    && let (Some(a), Some(b)) = (
                        float_eval(first, &std::collections::BTreeMap::new(), &env),
                        float_eval(second, &std::collections::BTreeMap::new(), &env),
                    )
                {
                    line.push_str(&format!(
                        "   ({} ≈ {a:.6}, {} ≈ {b:.6})",
                        names[0], names[1]
                    ));
                }
                Item::Text(line)
            })
            .collect(),
    );
    let verification = if worst < 1e-9 {
        Verification::ApproximatelyChecked(format!(
            "every solution was put into both original equations; both sides agree to within {:.0e}",
            worst.max(1e-12)
        ))
    } else {
        Verification::Failed("a solution does not satisfy both equations".into())
    };
    Some(super::algebra::steps_solution(
        "Solve the system",
        Item::Text(
            equations
                .iter()
                .map(|(l, r)| format!("{} = {}", expr_text(l, fractions), expr_text(r, fractions)))
                .collect::<Vec<_>>()
                .join(";  "),
        ),
        steps,
        answer,
        verification,
        fractions,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{ParseOptions, parse};
    use crate::solution::{Op, Solution};

    fn solve_text(input: &str) -> Solution {
        let e = parse(
            input,
            ParseOptions {
                shorthand: true,
                units: false,
            },
        )
        .unwrap();
        let Expr::Eq(l, r) = e else {
            panic!("not an equation")
        };
        solve_equation(
            &l,
            &r,
            None,
            &Settings {
                fractions: true,
                angle: Angle::Degrees,
            },
        )
        .unwrap()
    }

    fn answers(s: &Solution) -> Vec<String> {
        let Answer::Items(items) = &s.answer else {
            panic!("items expected")
        };
        items
            .iter()
            .map(|i| match i {
                Item::Equation(l, r) => format!("{} = {}", expr_text(l, true), expr_text(r, true)),
                Item::Approx { value, .. } => format!("~{value:.4}"),
                Item::Text(t) => t.clone(),
                other => panic!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn solves_the_worked_example() {
        let s = solve_text("2(x + 3) = 14");
        assert_eq!(answers(&s), ["x = 4"]);
        assert!(matches!(s.verification, Verification::Verified(_)));
        let notes: Vec<String> = s
            .steps
            .iter()
            .filter_map(|st| match &st.op {
                Op::Note(n) => Some(n.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(notes[0], "Divide both sides by 2");
        assert!(
            notes.iter().any(|n| n == "Subtract 3 from both sides"),
            "{notes:?}"
        );
        // Every step is a single transformation shown as an equation.
        assert!(
            s.steps
                .iter()
                .all(|st| matches!(st.item, Item::Equation(..) | Item::Text(_)))
        );
        let equations: Vec<String> = s
            .steps
            .iter()
            .filter_map(|st| match &st.item {
                Item::Equation(l, r) => {
                    Some(format!("{} = {}", expr_text(l, true), expr_text(r, true)))
                }
                _ => None,
            })
            .collect();
        assert_eq!(equations[0], "x + 3 = 14 / 2");
        assert!(
            equations.contains(&"x + 3 = 7".to_string()),
            "{equations:?}"
        );
        assert_eq!(equations.last().unwrap(), "x = 4");
    }

    #[test]
    fn solves_linear_equations_of_all_shapes() {
        for (eq, expected) in [
            ("3x + 5 = 20", "x = 5"),
            ("5x - 4 = 2x + 8", "x = 4"),
            ("x/2 + 1 = 4", "x = 6"),
            ("7 = 2x + 1", "x = 3"),
            ("-x = 5", "x = -5"),
            ("2x + 1 = 4", "x = 3/2"),
            ("3(x - 1) = 2(x + 4)", "x = 11"),
            ("0.5x = 3", "x = 6"),
            ("4 - x = 10", "x = -6"),
        ] {
            let s = solve_text(eq);
            assert_eq!(answers(&s), [expected], "{eq}");
            assert!(
                matches!(s.verification, Verification::Verified(_)),
                "{eq}: {:?}",
                s.verification
            );
        }
    }

    #[test]
    fn identities_and_contradictions() {
        assert_eq!(
            answers(&solve_text("x + 1 = x + 1")),
            ["Every value of x is a solution"]
        );
        assert_eq!(answers(&solve_text("x + 1 = x + 2")), ["No solution"]);
        assert_eq!(
            answers(&solve_text("2x + 3 = 2x + 3")),
            ["Every value of x is a solution"]
        );
    }

    #[test]
    fn solves_proportions() {
        let s = solve_text("3:4 = x:20");
        assert_eq!(answers(&s), ["x = 15"]);
        assert!(
            s.steps
                .iter()
                .any(|st| matches!(&st.op, Op::Note(n) if n.contains("Cross-multiply")))
        );
        assert_eq!(answers(&solve_text("x/20 = 3/4")), ["x = 15"]);
    }

    #[test]
    fn solves_quadratics() {
        assert_eq!(answers(&solve_text("x^2 - 5x + 6 = 0")), ["x = 2", "x = 3"]);
        assert_eq!(
            answers(&solve_text("2x^2 - 3x + 1 = 0")),
            ["x = 1/2", "x = 1"]
        );
        assert_eq!(answers(&solve_text("x^2 = 9")), ["x = -3", "x = 3"]);
        assert_eq!(answers(&solve_text("x^2 + 2x = 0")), ["x = 0", "x = -2"]);
        assert_eq!(answers(&solve_text("x^2 - 2x + 1 = 0")), ["x = 1"]);
        let s = solve_text("x^2 - x - 1 = 0");
        assert_eq!(answers(&s)[0], "x = (1 - sqrt(5)) / 2");
        assert!(
            matches!(s.verification, Verification::Verified(_)),
            "{:?}",
            s.verification
        );
        let s = solve_text("x^2 = 8");
        assert_eq!(answers(&s)[0], "x = -2sqrt(2)");
        let s = solve_text("x^2 + 1 = 0");
        assert_eq!(answers(&s), ["No real solutions"]);
        assert!(s.notices.iter().any(|n| n.contains("Complex")));
        let s = solve_text("x^2 + 2x + 5 = 0");
        assert!(
            s.notices.iter().any(|n| n.contains("Complex")),
            "{:?}",
            s.notices
        );
    }

    #[test]
    fn quadratic_working_shows_discriminant_steps() {
        let s = solve_text("2x^2 - 3x + 1 = 0");
        let notes: Vec<String> = s
            .steps
            .iter()
            .filter_map(|st| match &st.op {
                Op::Note(n) => Some(n.clone()),
                _ => None,
            })
            .collect();
        assert!(notes.iter().any(|n| n.contains("quadratic formula")));
        assert!(notes.iter().any(|n| n.contains("discriminant")));
        // The arithmetic of the discriminant is recorded as real operations.
        assert!(s.steps.iter().any(|st| matches!(st.op, Op::Binary { .. })));
    }

    #[test]
    fn solves_higher_degree_polynomials() {
        assert_eq!(
            answers(&solve_text("x^3 - 6x^2 + 11x - 6 = 0")),
            ["x = 1", "x = 2", "x = 3"]
        );
        assert_eq!(
            answers(&solve_text("x^3 = x")),
            ["x = -1", "x = 0", "x = 1"]
        );
        let s = solve_text("x^3 - 2 = 0");
        let a = answers(&s);
        assert_eq!(a.len(), 1);
        assert!(a[0].starts_with("~1.2599"), "{a:?}");
        assert!(matches!(
            s.verification,
            Verification::ApproximatelyChecked(_)
        ));
        assert_eq!(
            answers(&solve_text("x^4 - 5x^2 + 4 = 0")),
            ["x = -2", "x = -1", "x = 1", "x = 2"]
        );
    }

    #[test]
    fn solves_transcendental_equations_numerically() {
        let s = solve_text("cos(x) = x");
        let Answer::Items(items) = &s.answer else {
            panic!()
        };
        // Degrees: cos(x) = x has a root near 0.9998.
        assert_eq!(items.len(), 1);
        assert!(matches!(&items[0], Item::Approx { value, .. } if (*value - 0.99985).abs() < 1e-3));
        assert!(matches!(
            s.verification,
            Verification::ApproximatelyChecked(_)
        ));
        assert!(s.notices.iter().any(|n| n.contains("degrees")));
        let radians = {
            let e = parse(
                "cos(x) = x",
                ParseOptions {
                    shorthand: true,
                    units: false,
                },
            )
            .unwrap();
            let Expr::Eq(l, r) = e else { panic!() };
            solve_equation(
                &l,
                &r,
                None,
                &Settings {
                    fractions: true,
                    angle: Angle::Radians,
                },
            )
            .unwrap()
        };
        let Answer::Items(items) = &radians.answer else {
            panic!()
        };
        assert!(
            matches!(&items[0], Item::Approx { value, .. } if (*value - 0.7390851332).abs() < 1e-8)
        );
        let s = solve_text("e^x = 2");
        let Answer::Items(items) = &s.answer else {
            panic!()
        };
        assert!(
            matches!(&items[0], Item::Approx { value, .. } if (*value - 2f64.ln()).abs() < 1e-8)
        );
    }

    #[test]
    fn rejects_ambiguous_or_unsupported_equations() {
        let e = parse(
            "x + y = 3",
            ParseOptions {
                shorthand: true,
                units: false,
            },
        )
        .unwrap();
        let Expr::Eq(l, r) = e else { panic!() };
        let st = Settings {
            fractions: true,
            angle: Angle::Degrees,
        };
        assert!(solve_equation(&l, &r, None, &st).is_err());
        let e = parse("3 = 3", ParseOptions::default()).unwrap();
        let Expr::Eq(l, r) = e else { panic!() };
        assert!(solve_equation(&l, &r, None, &st).is_err());
    }

    #[test]
    fn split_square_extracts_square_factors() {
        assert_eq!(
            split_square(&BigInt::from(72)),
            (BigInt::from(6), BigInt::from(2))
        );
        assert_eq!(
            split_square(&BigInt::from(49)),
            (BigInt::from(7), BigInt::one())
        );
        assert_eq!(
            split_square(&BigInt::from(5)),
            (BigInt::one(), BigInt::from(5))
        );
    }
}
