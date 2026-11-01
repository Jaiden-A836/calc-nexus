//! Algebra: simplify, expand and factor, with the working shown step by step.

use std::collections::BTreeMap;

use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::config::Angle;
use crate::error::EvalError;
use crate::expr::{BinOp, Expr};
use crate::render::{expr_text, rational_text};
use crate::solution::{Answer, Item, Layout, Op, Solution, Step, Verification};
use crate::verify::{close, float_eval};

use super::arithmetic::Env;
use super::poly::{Poly, clear_denominators, divide, monomial_expr};
use super::rewrite::{Rules, run as rewrite_run};

pub type SolveResult = Result<Solution, EvalError>;

/// Largest constant term whose divisors are searched for rational roots.
const MAX_ROOT_SEARCH: u64 = 10_000_000_000_000;

/// Builds a stepwise solution.
pub fn steps_solution(
    title: &str,
    input: Item,
    steps: Vec<Step>,
    answer: Answer,
    verification: Verification,
    fractions: bool,
) -> Solution {
    Solution {
        layout: Layout::Steps,
        title: Some(title.to_string()),
        input,
        fractions,
        steps,
        answer,
        verification,
        notices: Vec::new(),
        evidence: Vec::new(),
    }
}

/// Appends rewriting steps for an expression, wrapping each as an item.
pub fn push_rewrites(
    steps: &mut Vec<Step>,
    start: &Expr,
    rules: Rules,
    wrap: &dyn Fn(Expr) -> Item,
    prefix: &str,
) -> Expr {
    let before = expr_text(start, rules.fractions);
    let (rewrites, last) = rewrite_run(start, rules);
    let mut shown = before;
    for (expr, note) in rewrites {
        let text = expr_text(&expr, rules.fractions);
        // A rule that only reshuffles internals without changing the text is applied silently.
        if text != shown {
            steps.push(Step::note(wrap(expr), format!("{prefix}{note}")));
            shown = text;
        }
    }
    last
}

/// Appends the steps of an arithmetic reduction as `label = expression` lines,
/// skipping a step whose text did not change (such as `15 ÷ 4` becoming `15/4`).
pub fn push_reduction(
    steps: &mut Vec<Step>,
    label: &Expr,
    start: &Expr,
    reduced: Vec<Step>,
    fractions: bool,
) {
    let mut shown = expr_text(start, fractions);
    for s in reduced {
        if let Item::Expr(e) = s.item {
            let text = expr_text(&e, fractions);
            if text != shown {
                steps.push(Step {
                    item: Item::Equation(label.clone(), e),
                    op: s.op,
                });
                shown = text;
            }
        }
    }
}

/// Rewrites both sides of an equation until no rule applies.
pub fn simplify_sides(
    steps: &mut Vec<Step>,
    mut l: Expr,
    mut r: Expr,
    rules: Rules,
) -> (Expr, Expr) {
    let mut shown = (
        expr_text(&l, rules.fractions),
        expr_text(&r, rules.fractions),
    );
    for _ in 0..10_000 {
        let (next_l, next_r, note) = if let Some((nl, note)) = super::rewrite::step(&l, rules) {
            (nl, r.clone(), format!("Left side: {note}"))
        } else if let Some((nr, note)) = super::rewrite::step(&r, rules) {
            (l.clone(), nr, format!("Right side: {note}"))
        } else {
            break;
        };
        let now = (
            expr_text(&next_l, rules.fractions),
            expr_text(&next_r, rules.fractions),
        );
        if now != shown {
            steps.push(Step::note(
                Item::Equation(next_l.clone(), next_r.clone()),
                note,
            ));
            shown = now;
        }
        l = next_l;
        r = next_r;
    }
    (l, r)
}

/// Checks `original == result` as polynomials (exact) or by sampling (numeric).
pub fn verify_equivalent(original: &Expr, result: &Expr, angle: Angle) -> Verification {
    if let (Some(a), Some(b)) = (Poly::from_expr(original), Poly::from_expr(result)) {
        return if a == b {
            Verification::Verified("both sides expand to the same polynomial".into())
        } else {
            Verification::Failed("the result is not equal to the original as a polynomial".into())
        };
    }
    let mut vars: Vec<String> = original.variables();
    for v in result.variables() {
        if !vars.contains(&v) {
            vars.push(v);
        }
    }
    let env = Env { angle, auto: false };
    let mut checked = 0;
    for k in 0..7 {
        let point: BTreeMap<String, f64> = vars
            .iter()
            .enumerate()
            .map(|(i, v)| (v.clone(), 0.37 + 0.91 * (k as f64) + 0.53 * (i as f64)))
            .collect();
        if let (Some(a), Some(b)) = (
            float_eval(original, &point, &env),
            float_eval(result, &point, &env),
        ) {
            if !a.is_finite() || !b.is_finite() {
                continue;
            }
            if !close(a, b) {
                return Verification::Failed(format!(
                    "the two forms differ at {point:?}: {a} vs {b}"
                ));
            }
            checked += 1;
        }
    }
    if checked >= 3 {
        Verification::ApproximatelyChecked(format!(
            "original and result agree at {checked} sample points"
        ))
    } else {
        Verification::Unverified("no independent check was possible for this expression".into())
    }
}

pub fn simplify_command(arg: &Expr, expand: bool, fractions: bool, angle: Angle) -> SolveResult {
    if !expand && let Some(cancelled) = cancel_common_factors(arg, fractions, angle) {
        return Ok(cancelled);
    }
    let rules = Rules { expand, fractions };
    let mut steps = Vec::new();
    let last = push_rewrites(&mut steps, arg, rules, &Item::Expr, "");
    let title = if expand { "Expand" } else { "Simplify" };
    let verification = verify_equivalent(arg, &last, angle);
    let mut solution = steps_solution(
        title,
        Item::Expr(arg.clone()),
        steps,
        Answer::Items(vec![Item::Expr(last.clone())]),
        verification,
        fractions,
    );
    if !expand
        && Poly::from_expr(&last).is_some_and(|p| p.total_degree() > 1)
        && last.any(|e| matches!(e, Expr::Group(_)))
    {
        solution
            .notices
            .push("Use expand(...) to multiply out the remaining parentheses.".into());
    }
    Ok(solution)
}

/// `numerator / denominator` of polynomials in one variable: factor both and cancel the
/// factors they share. `None` when the input is not such a fraction or nothing cancels.
fn cancel_common_factors(arg: &Expr, fractions: bool, angle: Angle) -> Option<Solution> {
    fn strip(e: &Expr) -> &Expr {
        match e {
            Expr::Group(inner) => strip(inner),
            other => other,
        }
    }
    let Expr::Binary {
        op: BinOp::Div,
        lhs,
        rhs,
    } = strip(arg)
    else {
        return None;
    };
    let (num, den) = (Poly::from_expr(lhs)?, Poly::from_expr(rhs)?);
    let mut vars = num.variables();
    vars.extend(den.variables());
    vars.sort();
    vars.dedup();
    let [var] = vars.as_slice() else {
        return None;
    };
    if num.is_zero() || den.degree_in(var) == 0 {
        return None;
    }
    let mut scratch = Vec::new();
    let mut fnum = factor_polynomial(&mut scratch, &num, var, fractions).ok()?;
    let mut fden = factor_polynomial(&mut scratch, &den, var, fractions).ok()?;

    // The factors both sides share, as (factor, how many times).
    let mut cancelled: Vec<(Expr, Option<Expr>)> = Vec::new(); // (factor, point where it is zero)
    let shared_x = fnum.x_power.min(fden.x_power);
    if shared_x > 0 {
        cancelled.push((Expr::var(var), Some(Expr::int(0))));
    }
    fnum.x_power -= shared_x;
    fden.x_power -= shared_x;
    for (p, num_mult) in &mut fnum.factors {
        if let Some((_, den_mult)) = fden.factors.iter_mut().find(|(q, _)| q == p) {
            let k = (*num_mult).min(*den_mult);
            *num_mult -= k;
            *den_mult -= k;
            let factor = p.to_expr(Some(var));
            let zero = match p.coefficients(var).as_deref() {
                Some([c0, c1]) => Some(Expr::Num(-c0 / c1)),
                _ => None,
            };
            cancelled.push((factor, zero));
        }
    }
    if cancelled.is_empty() {
        return None;
    }
    fnum.factors.retain(|(_, m)| *m > 0);
    fden.factors.retain(|(_, m)| *m > 0);
    // Fold the numeric parts into one constant on top.
    let (cn, cd) = (fnum.constant.clone(), fden.constant.clone());
    let ratio = cn / cd;
    let (mut top, mut bottom) = (fnum.clone(), fden.clone());
    top.constant = ratio;
    bottom.constant = BigRational::one();

    let full_num = factor_polynomial(&mut Vec::new(), &num, var, fractions).ok()?;
    let full_den = factor_polynomial(&mut Vec::new(), &den, var, fractions).ok()?;
    let (num_text, den_text) = (
        product_expr(&full_num, var, true),
        product_expr(&full_den, var, true),
    );
    let mut steps = vec![
        Step::note(
            Item::Equation(lhs.as_ref().clone(), num_text.clone()),
            "Factor the numerator",
        ),
        Step::note(
            Item::Equation(rhs.as_ref().clone(), den_text.clone()),
            "Factor the denominator",
        ),
        Step::note(
            Item::Expr(Expr::binary(
                BinOp::Div,
                Expr::group(num_text),
                Expr::group(den_text),
            )),
            "Write the fraction with both parts factored",
        ),
    ];
    let names: Vec<String> = cancelled
        .iter()
        .map(|(f, _)| expr_text(&Expr::group(f.clone()), fractions))
        .collect();
    let top_expr = product_expr(&top, var, true);
    let bottom_expr = product_expr(&bottom, var, true);
    // Independent exact check: a/b = c/d exactly when a*d = c*b.
    let exact = match (Poly::from_expr(&top_expr), Poly::from_expr(&bottom_expr)) {
        (Some(c), Some(d)) => Some(num.mul(&d) == c.mul(&den)),
        _ => None,
    };
    let bottom_empty = bottom.x_power == 0 && bottom.factors.is_empty();
    let result = if bottom_empty {
        top_expr
    } else {
        Expr::binary(
            BinOp::Div,
            wrap_product(top_expr),
            wrap_product(bottom_expr),
        )
    };
    steps.push(Step::note(
        Item::Expr(result.clone()),
        format!("Cancel the common factor {}", names.join(" and ")),
    ));
    let verification = match exact {
        Some(true) => Verification::Verified(
            "cross-multiplying gives identical polynomials: numerator × new denominator = new numerator × denominator"
                .into(),
        ),
        Some(false) => {
            Verification::Failed("the simplified fraction is not equal to the original".into())
        }
        None => verify_equivalent(arg, &result, angle),
    };
    let mut solution = steps_solution(
        "Simplify",
        Item::Expr(arg.clone()),
        steps,
        Answer::Items(vec![Item::Expr(result)]),
        verification,
        fractions,
    );
    let points: Vec<String> = cancelled
        .iter()
        .map(|(f, zero)| match zero {
            None => format!("{} = 0", expr_text(f, fractions)),
            Some(point) => format!("{var} = {}", expr_text(point, fractions)),
        })
        .collect();
    solution.notices.push(format!(
        "The result equals the original everywhere the original is defined; the original is undefined where {}.",
        points.join(" or ")
    ));
    Some(solution)
}

/// Parenthesises a part of a fraction unless it is a single number, name or power.
fn wrap_product(e: Expr) -> Expr {
    match e {
        Expr::Num(_) | Expr::Ident(_) => e,
        Expr::Binary {
            op: BinOp::Pow,
            ref lhs,
            ..
        } if matches!(**lhs, Expr::Ident(_) | Expr::Group(_)) => e,
        other => Expr::group(other),
    }
}

// ----- factoring -----------------------------------------------------------

#[derive(Debug, Clone)]
pub struct Factored {
    pub constant: BigRational,
    /// `x^k`, if the polynomial has a factor of the variable.
    pub x_power: u32,
    /// Distinct primitive factors with multiplicity.
    pub factors: Vec<(Poly, u32)>,
    /// False when an unsearched higher-degree factor may remain reducible.
    pub complete: bool,
}

fn product_expr(f: &Factored, var: &str, bare: bool) -> Expr {
    let mut parts: Vec<Expr> = Vec::new();
    if f.x_power >= 1 {
        parts.push(if f.x_power == 1 {
            Expr::var(var)
        } else {
            Expr::power(Expr::var(var), Expr::int(i64::from(f.x_power)))
        });
    }
    for (p, mult) in &f.factors {
        let single_term = p.terms().count() == 1;
        let base = if single_term {
            p.to_expr(Some(var))
        } else {
            Expr::group(p.to_expr(Some(var)))
        };
        parts.push(if *mult == 1 {
            base
        } else {
            Expr::power(Expr::group(base), Expr::int(i64::from(*mult)))
        });
        if *mult > 1 && !single_term {
            // (x + 1)^2 rather than ((x + 1))^2
            let last = parts.pop().expect("just pushed");
            let Expr::Binary { op, lhs, rhs } = last else {
                unreachable!()
            };
            let Expr::Group(inner) = *lhs else {
                unreachable!()
            };
            parts.push(Expr::binary(op, *inner, *rhs));
        }
    }
    if bare
        && parts.len() == 1
        && f.constant.is_one()
        && let Some(Expr::Group(inner)) = parts.first()
    {
        return (**inner).clone();
    }
    let mut body = parts.into_iter();
    let first = body.next();
    let rest = first.map(|f0| body.fold(f0, Expr::times));
    match (rest, f.constant.is_one(), f.constant == -BigRational::one()) {
        (None, _, _) => Expr::Num(f.constant.clone()),
        (Some(r), true, _) => r,
        (Some(r), _, true) => Expr::negated(r),
        (Some(r), _, _) => Expr::times(Expr::Num(f.constant.clone()), r),
    }
}

fn int_poly(var: &str, coeffs: &[BigInt]) -> Poly {
    let rationals: Vec<_> = coeffs
        .iter()
        .map(|c| BigRational::from_integer(c.clone()))
        .collect();
    Poly::from_coefficients(var, &rationals)
}

fn divisors(n: &BigInt) -> Option<Vec<BigInt>> {
    let n = n.abs().to_u64().filter(|n| *n <= MAX_ROOT_SEARCH)?;
    if n == 0 {
        return None;
    }
    let mut small = Vec::new();
    let mut large = Vec::new();
    let mut d = 1u64;
    while d * d <= n {
        if n % d == 0 {
            small.push(BigInt::from(d));
            if d != n / d {
                large.push(BigInt::from(n / d));
            }
        }
        d += 1;
    }
    large.reverse();
    small.extend(large);
    Some(small)
}

/// Candidate rational roots `p/q`, nearest to zero first, negatives before positives.
fn root_candidates(constant: &BigInt, leading: &BigInt) -> Option<Vec<BigRational>> {
    let (ps, qs) = (divisors(constant)?, divisors(leading)?);
    let mut out: Vec<BigRational> = Vec::new();
    for p in &ps {
        for q in &qs {
            for sign in [-1, 1] {
                let r = BigRational::new(p * sign, q.clone());
                if !out.contains(&r) {
                    out.push(r);
                }
            }
        }
    }
    out.sort_by(|a, b| a.abs().cmp(&b.abs()).then_with(|| a.cmp(b)));
    Some(out)
}

fn trim_zeros(mut c: Vec<BigRational>) -> Vec<BigRational> {
    while c.last().is_some_and(Zero::is_zero) {
        c.pop();
    }
    c
}

fn horner(coeffs: &[BigRational], x: &BigRational) -> BigRational {
    coeffs
        .iter()
        .rev()
        .fold(BigRational::zero(), |acc, c| acc * x + c)
}

/// Factors `p` over the rationals, recording each step. `p` must be in one variable.
pub fn factor_polynomial(
    steps: &mut Vec<Step>,
    p: &Poly,
    var: &str,
    fractions: bool,
) -> Result<Factored, EvalError> {
    let coeffs = p.coefficients(var).ok_or_else(|| {
        EvalError::Unsupported("factor works on polynomials in one variable".into())
    })?;
    let coeffs = trim_zeros(coeffs);
    if coeffs.len() < 2 {
        return Err(EvalError::Invalid(
            "there is nothing to factor in a constant".into(),
        ));
    }
    let mut result = Factored {
        constant: BigRational::one(),
        x_power: 0,
        factors: Vec::new(),
        complete: true,
    };
    let show = |f: &Factored, rest: &Poly| -> Expr {
        let rest_expr =
            if rest.total_degree() == 0 && rest.as_constant().is_some_and(|c| c.is_one()) {
                None
            } else {
                Some(Expr::group(rest.to_expr(Some(var))))
            };
        let head = product_expr(f, var, false);
        let head_empty = f.x_power == 0 && f.factors.is_empty() && f.constant.is_one();
        match (head_empty, rest_expr) {
            (true, Some(r)) => r,
            (false, Some(r)) => Expr::times(head, r),
            (_, None) => head,
        }
    };

    // 1. Common numeric factor (with the sign making the leading coefficient positive).
    let (ints, lcm) = clear_denominators(&coeffs);
    let content = ints.iter().fold(BigInt::zero(), |g, c| g.gcd(c));
    let sign = if ints.last().is_some_and(Signed::is_negative) {
        -BigInt::one()
    } else {
        BigInt::one()
    };
    let divisor = &content * &sign;
    let primitive: Vec<BigInt> = ints.iter().map(|c| c / &divisor).collect();
    let constant = BigRational::new(divisor, lcm);
    let mut q = int_poly(var, &primitive);
    if !constant.is_one() {
        result.constant = constant.clone();
        let rest = Expr::group(q.to_expr(Some(var)));
        let item = Item::Expr(if constant == -BigRational::one() {
            Expr::negated(rest)
        } else {
            Expr::times(Expr::Num(constant.clone()), rest)
        });
        let what = if constant.is_negative() && constant.abs().is_one() {
            "the minus sign".to_string()
        } else {
            format!("the common factor {}", rational_text(&constant, fractions))
        };
        steps.push(Step::note(item, format!("Factor out {what}")));
    }

    // 2. Powers of the variable.
    let mut cs: Vec<BigRational> = q.coefficients(var).expect("univariate");
    let low = cs.iter().take_while(|c| c.is_zero()).count();
    if low > 0 {
        cs.drain(..low);
        result.x_power = low as u32;
        q = Poly::from_coefficients(var, &cs);
        steps.push(Step::note(
            Item::Expr(show(&result, &q)),
            format!(
                "Factor out {}",
                if low == 1 {
                    var.to_string()
                } else {
                    format!("{var}^{low}")
                }
            ),
        ));
    }

    // 3. Rational roots, nearest to zero first.
    let mut searched_fully = true;
    while q.degree_in(var) >= 2 {
        let cs = q.coefficients(var).expect("univariate");
        let ints = clear_denominators(&cs).0;
        let (constant_term, leading) = (&ints[0], ints.last().expect("non-empty"));
        let Some(candidates) = root_candidates(constant_term, leading) else {
            searched_fully = false;
            break;
        };
        let Some(root) = candidates.into_iter().find(|r| horner(&cs, r).is_zero()) else {
            break;
        };
        // Primitive linear factor (qx - p) with q > 0.
        let linear = Poly::from_coefficients(
            var,
            &[
                -BigRational::from_integer(root.numer().clone()),
                BigRational::from_integer(root.denom().clone()),
            ],
        );
        let (quotient, remainder) =
            divide(&cs, &linear.coefficients(var).expect("univariate")).expect("non-zero divisor");
        debug_assert!(remainder.is_empty());
        match result.factors.iter_mut().find(|(f, _)| *f == linear) {
            Some((_, m)) => *m += 1,
            None => result.factors.push((linear.clone(), 1)),
        }
        q = Poly::from_coefficients(var, &quotient);
        let value = rational_text(&root, fractions);
        let paren = if root.is_negative() {
            format!("({value})")
        } else {
            value.clone()
        };
        let note = format!(
            "Rational root test: P({value}) = 0, so {} is a factor; divide it out",
            expr_text(&Expr::group(linear.to_expr(Some(var))), fractions)
        );
        let _ = paren;
        // Show the factors so far with the remaining quotient.
        let mut shown = result.clone();
        shown.factors.sort_by(|a, b| {
            a.0.ordered_terms(Some(var))
                .len()
                .cmp(&b.0.ordered_terms(Some(var)).len())
        });
        steps.push(Step::note(Item::Expr(show(&shown, &q)), note));
    }
    // What remains: a linear factor, an irreducible quadratic, or an unsearched higher-degree factor.
    let remaining_degree = q.degree_in(var);
    if remaining_degree >= 1 {
        let cs = q.coefficients(var).expect("univariate");
        let ints = clear_denominators(&cs).0;
        let g = ints.iter().fold(BigInt::zero(), |g, c| g.gcd(c));
        let sign = if ints.last().is_some_and(Signed::is_negative) {
            -BigInt::one()
        } else {
            BigInt::one()
        };
        let d = &g * &sign;
        let prim: Vec<BigInt> = ints.iter().map(|c| c / &d).collect();
        let prim_poly = int_poly(var, &prim);
        // Any leftover scaling goes into the constant.
        let scale = BigRational::new(d, clear_denominators(&cs).1);
        result.constant *= scale;
        match result.factors.iter_mut().find(|(f, _)| *f == prim_poly) {
            Some((_, m)) => *m += 1,
            None => result.factors.push((prim_poly, 1)),
        }
        if remaining_degree >= 3 || (remaining_degree >= 2 && !searched_fully) {
            result.complete = false;
        }
    } else if let Some(c) = q.as_constant() {
        result.constant *= c;
    }
    result.factors.sort_by_key(|(f, _)| f.degree_in(var));

    // 4. Combine repeated factors into powers (shown only if it changes the display).
    if result.factors.iter().any(|(_, m)| *m > 1) {
        steps.push(Step::note(
            Item::Expr(product_expr(&result, var, true)),
            "Combine repeated factors into powers",
        ));
    } else if let Some(last) = steps.last_mut()
        && !matches!(last.op, Op::Section(_))
    {
        let final_expr = product_expr(&result, var, true);
        if last.item != Item::Expr(final_expr.clone()) {
            steps.push(Step::note(
                Item::Expr(final_expr),
                "Write the remaining factor as it is",
            ));
        }
    } else {
        steps.push(Step::note(
            Item::Expr(product_expr(&result, var, true)),
            "No common factor or rational root was found",
        ));
    }
    Ok(result)
}

pub fn factored_expr(f: &Factored, var: &str) -> Expr {
    product_expr(f, var, true)
}

pub fn factor_command(arg: &Expr, fractions: bool, angle: Angle) -> SolveResult {
    let poly = Poly::from_expr(arg).ok_or_else(|| {
        EvalError::Unsupported("factor works on polynomials with rational coefficients".into())
    })?;
    let vars = poly.variables();
    let mut steps = Vec::new();
    let (answer_expr, notices): (Expr, Vec<String>) = match vars.as_slice() {
        [] => {
            return Err(EvalError::Invalid(
                "there is nothing to factor in a constant".into(),
            ));
        }
        [var] => {
            let before = steps.len();
            let f = factor_polynomial(&mut steps, &poly, var, fractions)?;
            let mut notes = Vec::new();
            if !f.complete {
                notes.push("A higher-degree factor with no rational root remains; it may factor further into polynomials of lower degree, which this version does not search for.".to_string());
            }
            if steps.len() == before + 1
                && f.factors.len() == 1
                && f.factors[0].1 == 1
                && f.constant.is_one()
                && f.x_power == 0
            {
                steps.clear();
                steps.push(Step::note(
                    Item::Expr(factored_expr(&f, var)),
                    "No rational root or common factor exists",
                ));
                notes.push("This polynomial is irreducible over the rational numbers (or has no rational factors).".to_string());
            }
            (factored_expr(&f, var), notes)
        }
        _ => {
            let (expr, note) = factor_common(&mut steps, &poly, fractions)?;
            (expr, vec![note])
        }
    };
    let product = Poly::from_expr(&answer_expr);
    let verification = match product {
        Some(p) if p == poly => Verification::Verified(
            "expanding the factors gives back the original polynomial".into(),
        ),
        _ => Verification::Failed(
            "the factors do not multiply back to the original polynomial".into(),
        ),
    };
    let _ = angle;
    let mut solution = steps_solution(
        "Factor",
        Item::Expr(arg.clone()),
        steps,
        Answer::Items(vec![Item::Expr(answer_expr)]),
        verification,
        fractions,
    );
    solution.notices = notices;
    Ok(solution)
}

/// Multi-variable polynomials: only the common numeric and monomial factor is extracted.
fn factor_common(
    steps: &mut Vec<Step>,
    poly: &Poly,
    fractions: bool,
) -> Result<(Expr, String), EvalError> {
    let vars = poly.variables();
    let coefficients: Vec<BigRational> = poly.terms().map(|(_, c)| c.clone()).collect();
    let (ints, lcm) = clear_denominators(&coefficients);
    let content = ints.iter().fold(BigInt::zero(), |g, c| g.gcd(c));
    let first_negative = poly
        .ordered_terms(None)
        .first()
        .is_some_and(|(_, c)| c.is_negative());
    let divisor = if first_negative { -content } else { content };
    let numeric = BigRational::new(divisor, lcm);
    let mut mono = super::poly::Monomial::new();
    for v in &vars {
        let min = poly
            .terms()
            .map(|(m, _)| m.get(v).copied().unwrap_or(0))
            .min()
            .unwrap_or(0);
        if min > 0 {
            mono.insert(v.clone(), min);
        }
    }
    let factor = Poly::constant(numeric.clone()).mul(
        &Poly::from_expr(&super::poly::monomial_expr(&mono, &BigRational::one()))
            .expect("monomial"),
    );
    let divisor_expr = super::poly::monomial_expr(&mono, &numeric);
    if numeric.is_one() && mono.is_empty() {
        steps.push(Step::note(
            Item::Expr(poly.to_expr(None)),
            "No common factor was found",
        ));
        return Ok((
            poly.to_expr(None),
            "Only common factors are extracted from polynomials in several variables.".into(),
        ));
    }
    // Divide each term by the common factor.
    let mut rest = Poly::zero();
    for (m, c) in poly.terms() {
        let mut rm = m.clone();
        for (v, e) in &mono {
            let entry = rm.get_mut(v).expect("variable present in every term");
            *entry -= e;
            if *entry == 0 {
                rm.remove(v);
            }
        }
        rest = rest.add(&Poly::from_expr(&monomial_expr(&rm, &(c / &numeric))).expect("monomial"));
    }
    let _ = factor;
    let result = Expr::times(divisor_expr.clone(), Expr::group(rest.to_expr(None)));
    steps.push(Step::note(
        Item::Expr(result.clone()),
        format!(
            "Factor out the common factor {}",
            expr_text(&divisor_expr, fractions)
        ),
    ));
    Ok((
        result,
        "Only common factors are extracted from polynomials in several variables.".into(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{ParseOptions, parse};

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

    fn answer_text(s: &Solution) -> String {
        match &s.answer {
            Answer::Items(items) => match &items[0] {
                Item::Expr(e) => expr_text(e, true),
                other => panic!("unexpected {other:?}"),
            },
            other => panic!("unexpected {other:?}"),
        }
    }

    fn factor(s: &str) -> String {
        let sol = factor_command(&p(s), true, Angle::Degrees).unwrap();
        assert!(
            matches!(sol.verification, Verification::Verified(_)),
            "{s}: {:?}",
            sol.verification
        );
        answer_text(&sol)
    }

    #[test]
    fn factors_quadratics() {
        assert_eq!(factor("x^2 - 9"), "(x + 3)(x - 3)");
        assert_eq!(factor("x^2 + 5x + 6"), "(x + 2)(x + 3)");
        assert_eq!(factor("x^2 - 5x + 6"), "(x - 2)(x - 3)");
        assert_eq!(factor("2x^2 + 7x + 3"), "(2x + 1)(x + 3)");
        assert_eq!(factor("x^2 + 2x + 1"), "(x + 1)^2");
    }

    #[test]
    fn factors_higher_degree_and_common_factors() {
        assert_eq!(factor("x^3 - x"), "x(x + 1)(x - 1)");
        assert_eq!(factor("x^3 - 6x^2 + 11x - 6"), "(x - 1)(x - 2)(x - 3)");
        assert_eq!(factor("2x^2 + 4x"), "2x(x + 2)");
        assert_eq!(factor("-x^2 + 4"), "-(x + 2)(x - 2)");
        assert_eq!(factor("6x^2 + 12x + 6"), "6(x + 1)^2");
        assert_eq!(factor("x^2/2 - 2"), "(1/2)(x + 2)(x - 2)");
    }

    #[test]
    fn reports_irreducible_polynomials() {
        let sol = factor_command(&p("x^2 + 1"), true, Angle::Degrees).unwrap();
        assert_eq!(answer_text(&sol), "x^2 + 1");
        assert!(sol.notices.iter().any(|n| n.contains("irreducible")));
        let sol = factor_command(&p("x^4 + 4"), true, Angle::Degrees).unwrap();
        assert!(
            sol.notices.iter().any(|n| n.contains("may factor further")),
            "{:?}",
            sol.notices
        );
    }

    #[test]
    fn multivariable_extracts_common_factors_only() {
        assert_eq!(factor("2x^2 y + 4x y^2"), "2xy(x + 2y)");
        assert_eq!(factor("a b + a c"), "a(b + c)");
    }

    #[test]
    fn factor_rejects_non_polynomials() {
        assert!(factor_command(&p("sin(x)"), true, Angle::Degrees).is_err());
        assert!(factor_command(&p("5"), true, Angle::Degrees).is_err());
    }

    #[test]
    fn factor_steps_are_explained() {
        let sol = factor_command(&p("2x^2 + 4x"), true, Angle::Degrees).unwrap();
        let notes: Vec<_> = sol
            .steps
            .iter()
            .filter_map(|s| match &s.op {
                Op::Note(n) => Some(n.clone()),
                _ => None,
            })
            .collect();
        assert!(notes[0].contains("common factor 2"), "{notes:?}");
        assert!(notes.iter().any(|n| n.starts_with("Factor out x")));
    }

    #[test]
    fn simplify_and_expand_commands() {
        let sol = simplify_command(&p("2x + 3x - x"), false, true, Angle::Degrees).unwrap();
        assert_eq!(answer_text(&sol), "4x");
        assert!(matches!(sol.verification, Verification::Verified(_)));
        let sol = simplify_command(&p("(x + 1)(x - 1)"), true, true, Angle::Degrees).unwrap();
        assert_eq!(answer_text(&sol), "x^2 - 1");
        let sol = simplify_command(&p("sin(x) + sin(x)"), false, true, Angle::Degrees).unwrap();
        assert_eq!(answer_text(&sol), "2sin(x)");
        assert!(matches!(
            sol.verification,
            Verification::ApproximatelyChecked(_)
        ));
    }
}
