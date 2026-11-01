//! Inequalities in one unknown: `2x + 3 < 7`, `x^2 - 5x + 6 >= 0`, `1/x > 2`.
//!
//! Linear inequalities are rearranged (flipping the sign when dividing by a negative number).
//! Polynomial inequalities find the real roots of `lhs - rhs`, then test one exact point in each
//! region. Anything else is scanned numerically and the result is labelled as an approximation.

use std::collections::BTreeMap;

use num_rational::BigRational;
use num_traits::{One, Signed, Zero};

use crate::config::Notation;
use crate::error::EvalError;
use crate::expr::{Expr, Rel};
use crate::render::{expr_text, format_float, rational_text};
use crate::solution::{Answer, Item, Step, Verification};
use crate::verify::float_eval;

use super::algebra::{SolveResult, steps_solution};
use super::arithmetic::Env;
use super::equation::{Root, Settings, choose_variable, solve_polynomial, solve_quadratic};
use super::poly::Poly;
use super::rewrite::Rules;

const SCAN_RANGE: f64 = 50.0;
const SCAN_SAMPLES: usize = 5000;

/// One end of an interval: how to write it, its value, and whether it belongs to the set.
#[derive(Debug, Clone)]
struct End {
    text: String,
    value: f64,
    closed: bool,
}

/// A connected piece of the solution; `None` means unbounded on that side.
#[derive(Debug, Clone)]
struct Interval {
    lo: Option<End>,
    hi: Option<End>,
}

impl Interval {
    fn contains(&self, x: f64) -> bool {
        let above = self
            .lo
            .as_ref()
            .is_none_or(|e| if e.closed { x >= e.value } else { x > e.value });
        let below = self
            .hi
            .as_ref()
            .is_none_or(|e| if e.closed { x <= e.value } else { x < e.value });
        above && below
    }

    /// `(-∞, 2]`, `[1, 5)`, `{3}`
    fn notation(&self) -> String {
        match (&self.lo, &self.hi) {
            (Some(l), Some(h)) if l.closed && h.closed && l.text == h.text => {
                format!("{{{}}}", l.text)
            }
            _ => {
                let open = match &self.lo {
                    Some(e) if e.closed => "[",
                    _ => "(",
                };
                let close = match &self.hi {
                    Some(e) if e.closed => "]",
                    _ => ")",
                };
                format!(
                    "{open}{}, {}{close}",
                    self.lo.as_ref().map_or("−∞", |e| e.text.as_str()),
                    self.hi.as_ref().map_or("∞", |e| e.text.as_str())
                )
            }
        }
    }

    /// `x <= 2`, `1 < x < 5`, `x = 3`
    fn inequality(&self, var: &str) -> String {
        let sign = |e: &End| if e.closed { "<=" } else { "<" };
        match (&self.lo, &self.hi) {
            (None, None) => format!("{var} is any real number"),
            (Some(l), Some(h)) if l.closed && h.closed && l.text == h.text => {
                format!("{var} = {}", l.text)
            }
            (Some(l), Some(h)) => format!("{} {} {var} {} {}", l.text, sign(l), sign(h), h.text),
            (Some(l), None) => format!("{var} {} {}", if l.closed { ">=" } else { ">" }, l.text),
            (None, Some(h)) => format!("{var} {} {}", sign(h), h.text),
        }
    }
}

fn union_text(set: &[Interval]) -> String {
    if set.is_empty() {
        return "∅ (no real solutions)".into();
    }
    set.iter()
        .map(Interval::notation)
        .collect::<Vec<_>>()
        .join(" ∪ ")
}

fn inequality_text(set: &[Interval], var: &str) -> String {
    match set {
        [] => "No real value of the unknown satisfies it".into(),
        [only] if only.lo.is_none() && only.hi.is_none() => {
            format!("{var} can be any real number")
        }
        _ => set
            .iter()
            .map(|i| i.inequality(var))
            .collect::<Vec<_>>()
            .join(" or "),
    }
}

fn answer(set: &[Interval], var: &str) -> Answer {
    Answer::Items(vec![
        Item::Text(inequality_text(set, var)),
        Item::Text(format!("Interval notation: {}", union_text(set))),
    ])
}

fn sign_word(x: &BigRational) -> &'static str {
    if x.is_positive() {
        "positive"
    } else if x.is_negative() {
        "negative"
    } else {
        "zero"
    }
}

fn holds_exact(rel: Rel, value: &BigRational) -> bool {
    match rel {
        Rel::Lt => value.is_negative(),
        Rel::Le => !value.is_positive(),
        Rel::Gt => value.is_positive(),
        Rel::Ge => !value.is_negative(),
    }
}

/// Solves `lhs rel rhs` for the unknown.
pub fn solve_inequality(
    lhs: &Expr,
    rel: Rel,
    rhs: &Expr,
    hint: Option<&str>,
    st: &Settings,
) -> SolveResult {
    let var = choose_variable(lhs, rhs, hint)?;
    let fractions = st.fractions;
    let shown = |e: &Expr| expr_text(e, fractions);
    let input = Item::Text(format!("{} {} {}", shown(lhs), rel.symbol(), shown(rhs)));
    let difference = Expr::minus(Expr::group(lhs.clone()), Expr::group(rhs.clone()));
    let poly = Poly::from_expr(&difference);
    let polynomial = poly
        .as_ref()
        .filter(|p| p.variables().iter().all(|v| *v == var));
    let title = format!("Solve the inequality for {var}");
    let mut steps: Vec<Step> = Vec::new();

    let Some(p) = polynomial else {
        return numeric(lhs, rel, rhs, &var, st, input, title);
    };
    let coefficients = p.coefficients(&var).unwrap_or_default();
    let degree = p.degree_in(&var);

    steps.push(Step::note(
        Item::Text(format!(
            "{} {} 0",
            shown(&p.to_expr(Some(&var))),
            rel.symbol()
        )),
        "Move everything to one side",
    ));

    // Nothing depends on the unknown: the statement is simply true or false.
    if degree == 0 {
        let c = coefficients
            .first()
            .cloned()
            .unwrap_or_else(BigRational::zero);
        let true_everywhere = holds_exact(rel, &c);
        steps.push(Step::note(
            Item::Text(format!(
                "{} {} 0 is {}",
                rational_text(&c, fractions),
                rel.symbol(),
                if true_everywhere { "true" } else { "false" }
            )),
            "The unknown cancels out",
        ));
        let set = if true_everywhere {
            vec![Interval { lo: None, hi: None }]
        } else {
            Vec::new()
        };
        return Ok(steps_solution(
            &title,
            input,
            steps,
            answer(&set, &var),
            Verification::Verified(
                "after the unknown cancels, the statement does not depend on it".into(),
            ),
            fractions,
        ));
    }

    // Boundary points: where the difference is zero.
    let (roots, notices, linear) = if degree == 1 {
        let (a, b) = (coefficients[1].clone(), coefficients[0].clone());
        let boundary = -&b / &a;
        if !b.is_zero() {
            steps.push(Step::note(
                Item::Text(format!(
                    "{} {} {}",
                    shown(
                        &Poly::from_coefficients(&var, &[BigRational::zero(), a.clone()])
                            .to_expr(Some(&var))
                    ),
                    rel.symbol(),
                    rational_text(&-&b, fractions)
                )),
                if b.is_positive() {
                    format!("Subtract {} from both sides", rational_text(&b, fractions))
                } else {
                    format!("Add {} to both sides", rational_text(&-&b, fractions))
                },
            ));
        }
        let new_rel = if a.is_negative() { rel.flipped() } else { rel };
        if !a.is_one() {
            steps.push(Step::note(
                Item::Text(format!(
                    "{var} {} {}",
                    new_rel.symbol(),
                    rational_text(&boundary, fractions)
                )),
                if a.is_negative() {
                    format!(
                        "Divide both sides by {}. It is negative, so the inequality sign flips",
                        rational_text(&a, fractions)
                    )
                } else {
                    format!("Divide both sides by {}", rational_text(&a, fractions))
                },
            ));
        }
        (vec![Root::Rational(boundary)], Vec::new(), true)
    } else {
        steps.push(Step::note(
            Item::Text(format!("Solve {} = 0", shown(&p.to_expr(Some(&var))))),
            "Find the boundary points: where the two sides are equal",
        ));
        let rules = Rules {
            expand: true,
            fractions,
        };
        let zero = Expr::int(0);
        let (mut roots, notices) = if degree == 2 {
            solve_quadratic(&mut steps, p.to_expr(Some(&var)), zero, &var, rules, st)?
        } else {
            solve_polynomial(&mut steps, p.to_expr(Some(&var)), zero, &var, rules, st)?
        };
        roots.sort_by(|a, b| a.to_f64().total_cmp(&b.to_f64()));
        roots.dedup_by(|a, b| (a.to_f64() - b.to_f64()).abs() < 1e-9);
        (roots, notices, false)
    };

    // Test one exact point in every region between the boundary points.
    let values: Vec<f64> = roots.iter().map(Root::to_f64).collect();
    let mut tests: Vec<BigRational> = Vec::new();
    let sample = |x: f64| BigRational::from_float(x).unwrap_or_else(BigRational::zero);
    if values.is_empty() {
        tests.push(BigRational::zero());
    } else {
        tests.push(sample(values[0].floor() - 1.0));
        for pair in values.windows(2) {
            tests.push(sample((pair[0] + pair[1]) / 2.0));
        }
        tests.push(sample(values[values.len() - 1].ceil() + 1.0));
    }
    let at = |x: &BigRational| {
        p.eval(&BTreeMap::from([(var.clone(), x.clone())]))
            .unwrap_or_else(BigRational::zero)
    };
    let region_truth: Vec<bool> = tests.iter().map(|t| holds_exact(rel, &at(t))).collect();
    if !linear {
        let mut lines = Vec::new();
        for (i, t) in tests.iter().enumerate() {
            let region = match (i.checked_sub(1).and_then(|j| roots.get(j)), roots.get(i)) {
                (None, Some(h)) => format!("{var} < {}", shown(&h.to_expr())),
                (Some(l), Some(h)) => {
                    format!("{} < {var} < {}", shown(&l.to_expr()), shown(&h.to_expr()))
                }
                (Some(l), None) => format!("{var} > {}", shown(&l.to_expr())),
                (None, None) => format!("all real {var}"),
            };
            let value = at(t);
            lines.push(format!(
                "{region}: test {var} = {}, the expression is {} ({})",
                rational_text(t, fractions),
                sign_word(&value),
                if region_truth[i] { "keep" } else { "reject" }
            ));
        }
        steps.push(Step::note(
            Item::Text(lines.join("\n")),
            "The boundary points split the number line into regions; the sign is the same throughout a region, so test one point in each",
        ));
    }

    // Join the regions (and the boundary points that count) that satisfy the inequality.
    let included_boundary = !rel.is_strict();
    let end = |root: &Root, closed: bool| End {
        text: shown(&root.to_expr()).replace('-', "−"),
        value: root.to_f64(),
        closed,
    };
    let mut elements: Vec<bool> = Vec::new(); // region, root, region, root, ..., region
    for (i, truth) in region_truth.iter().enumerate() {
        elements.push(*truth);
        if i < roots.len() {
            elements.push(included_boundary);
        }
    }
    let mut set: Vec<Interval> = Vec::new();
    let mut i = 0;
    while i < elements.len() {
        if !elements[i] {
            i += 1;
            continue;
        }
        let first = i;
        while i + 1 < elements.len() && elements[i + 1] {
            i += 1;
        }
        let last = i;
        i += 1;
        let lo = if first == 0 {
            None
        } else if first % 2 == 1 {
            Some(end(&roots[first / 2], true))
        } else {
            Some(end(&roots[first / 2 - 1], false))
        };
        let hi = if last == elements.len() - 1 {
            None
        } else if last % 2 == 1 {
            Some(end(&roots[last / 2], true))
        } else {
            Some(end(&roots[last / 2], false))
        };
        set.push(Interval { lo, hi });
    }
    steps.push(Step::note(
        Item::Text(union_text(&set)),
        if included_boundary {
            "Keep the regions that satisfy the inequality; the boundary points are included because the sign allows equality"
        } else {
            "Keep the regions that satisfy the inequality; the boundary points are excluded because the sign is strict"
        },
    ));

    let verification = verify_polynomial(lhs, rel, rhs, &var, &roots, &set, st);
    let mut solution = steps_solution(
        &title,
        input,
        steps,
        answer(&set, &var),
        verification,
        fractions,
    );
    // Complex roots of the boundary equation say nothing about where a real inequality holds.
    solution.notices = notices
        .into_iter()
        .filter(|n| !n.starts_with("Complex solutions"))
        .collect();
    if roots.iter().any(|r| matches!(r, Root::Numeric(_))) {
        solution.notices.push(
            "Some boundary points were found numerically, so the interval ends are approximations."
                .into(),
        );
    }
    Ok(solution)
}

/// Tests the original inequality, not the rearranged one: exactly at rational points, and by
/// floating point on a scan across the number line. Both must agree with the interval set.
fn verify_polynomial(
    lhs: &Expr,
    rel: Rel,
    rhs: &Expr,
    var: &str,
    roots: &[Root],
    set: &[Interval],
    st: &Settings,
) -> Verification {
    let env = Env {
        angle: st.angle,
        auto: false,
    };
    let evaluate = |x: f64| -> Option<(f64, f64)> {
        let vars = BTreeMap::from([(var.to_string(), x)]);
        Some((float_eval(lhs, &vars, &env)?, float_eval(rhs, &vars, &env)?))
    };
    let member = |x: f64| set.iter().any(|i| i.contains(x));
    let values: Vec<f64> = roots.iter().map(Root::to_f64).collect();
    let (lo, hi) = values
        .iter()
        .fold((0.0f64, 0.0f64), |(l, h), v| (l.min(*v), h.max(*v)));
    let (start, stop) = (lo - 3.0, hi + 3.0);
    let mut checked = 0;
    for i in 0..=400 {
        let x = start + (stop - start) * f64::from(i) / 400.0;
        // Points within rounding distance of a boundary are not informative.
        if values.iter().any(|v| (v - x).abs() < 1e-6) {
            continue;
        }
        let Some((l, r)) = evaluate(x) else { continue };
        let scale = 1e-9 * (1.0 + l.abs().max(r.abs()));
        if (l - r).abs() < scale {
            continue;
        }
        checked += 1;
        if rel.holds(l, r) != member(x) {
            return Verification::Failed(format!(
                "the original inequality and the answer disagree at {} = {}",
                var,
                format_float(x, 10, Notation::Standard)
            ));
        }
    }
    // Boundary points that are exact rationals are tested exactly.
    let exact = Poly::from_expr(lhs).zip(Poly::from_expr(rhs));
    let mut exact_roots = 0;
    if let Some((pl, pr)) = &exact {
        for root in roots {
            let Root::Rational(x) = root else { continue };
            let vars = BTreeMap::from([(var.to_string(), x.clone())]);
            let (Some(l), Some(r)) = (pl.eval(&vars), pr.eval(&vars)) else {
                continue;
            };
            if l != r {
                return Verification::Failed(
                    "a boundary point does not make the two sides equal".into(),
                );
            }
            exact_roots += 1;
        }
    }
    if checked == 0 {
        return Verification::Unverified("no test point could be evaluated".into());
    }
    let boundary = if exact_roots > 0 {
        format!("; {exact_roots} boundary point(s) made the two sides exactly equal")
    } else {
        String::new()
    };
    Verification::ApproximatelyChecked(format!(
        "the original inequality was tested at {checked} points spread over the line, and each agrees with the answer{boundary}"
    ))
}

/// Anything that is not a polynomial: scan for where the inequality holds.
fn numeric(
    lhs: &Expr,
    rel: Rel,
    rhs: &Expr,
    var: &str,
    st: &Settings,
    input: Item,
    title: String,
) -> SolveResult {
    let env = Env {
        angle: st.angle,
        auto: false,
    };
    let eval = |x: f64| -> Option<(f64, f64)> {
        let vars = BTreeMap::from([(var.to_string(), x)]);
        let l = float_eval(lhs, &vars, &env).filter(|v| v.is_finite())?;
        let r = float_eval(rhs, &vars, &env).filter(|v| v.is_finite())?;
        Some((l, r))
    };
    if eval(0.5).is_none() && eval(1.5).is_none() && eval(-2.5).is_none() {
        return Err(EvalError::Unsupported(
            "this inequality uses functions or syntax that cannot be evaluated numerically".into(),
        ));
    }
    let holds = |x: f64| eval(x).is_some_and(|(l, r)| rel.holds(l, r));
    let step = 2.0 * SCAN_RANGE / SCAN_SAMPLES as f64;
    let xs: Vec<f64> = (0..=SCAN_SAMPLES)
        .map(|i| -SCAN_RANGE + step * i as f64 + 0.000_137)
        .collect();
    let truth: Vec<bool> = xs.iter().map(|x| holds(*x)).collect();

    // The edge between a point where it holds and one where it does not.
    let refine = |mut yes: f64, mut no: f64| -> f64 {
        for _ in 0..60 {
            let mid = (yes + no) / 2.0;
            if holds(mid) {
                yes = mid;
            } else {
                no = mid;
            }
        }
        (yes + no) / 2.0
    };
    // Edges are rounded to 10 decimals so that a pole found by bisection reads as 0, not 4e-22.
    let describe = |x: f64| {
        let x = (x * 1e10).round() / 1e10;
        End {
            text: format_float(x, 8, Notation::Standard),
            value: x,
            closed: false,
        }
    };
    // An interval that runs to the edge of the scanned range is cut off there, not unbounded.
    let range_edge = |x: f64| End {
        text: format!(
            "{}*",
            format_float(x, 8, Notation::Standard).replace('-', "−")
        ),
        value: x,
        closed: true,
    };
    // An edge belongs to the set when the sign allows equality and the two sides meet there.
    let closed_at = |x: f64| {
        !rel.is_strict()
            && eval(x).is_some_and(|(l, r)| (l - r).abs() < 1e-7 * (1.0 + l.abs().max(r.abs())))
    };
    let mut set: Vec<Interval> = Vec::new();
    let mut i = 0;
    while i < xs.len() {
        if !truth[i] {
            i += 1;
            continue;
        }
        let first = i;
        while i + 1 < xs.len() && truth[i + 1] {
            i += 1;
        }
        let last = i;
        i += 1;
        let lo = Some(if first > 0 {
            let x = refine(xs[first], xs[first - 1]);
            End {
                closed: closed_at(x),
                ..describe(x)
            }
        } else {
            range_edge(-SCAN_RANGE)
        });
        let hi = Some(if last + 1 < xs.len() {
            let x = refine(xs[last], xs[last + 1]);
            End {
                closed: closed_at(x),
                ..describe(x)
            }
        } else {
            range_edge(SCAN_RANGE)
        });
        set.push(Interval { lo, hi });
    }
    let steps = vec![
        Step::note(
            Item::Text(format!(
                "Scan the inequality at {} points from {} to {}, then narrow each edge by bisection.",
                SCAN_SAMPLES + 1,
                -SCAN_RANGE,
                SCAN_RANGE
            )),
            "This is not a polynomial inequality, so it is solved numerically",
        ),
        Step::note(
            Item::Text(union_text(&set)),
            "The set of values where the inequality holds",
        ),
    ];

    // Check at the midpoints between the scan points, which the scan never visited.
    let mut checked = 0;
    for pair in xs.windows(2).step_by(7) {
        let x = (pair[0] + pair[1]) / 2.0;
        let Some((l, r)) = eval(x) else { continue };
        if (l - r).abs() < 1e-9 * (1.0 + l.abs().max(r.abs())) {
            continue;
        }
        checked += 1;
        if rel.holds(l, r) != set.iter().any(|iv| iv.contains(x)) {
            return Ok(steps_solution(
                &title,
                input,
                steps,
                answer(&set, var),
                Verification::Failed(format!(
                    "the answer disagrees with the inequality at {var} = {}",
                    format_float(x, 8, Notation::Standard)
                )),
                st.fractions,
            ));
        }
    }
    let mut solution = steps_solution(
        &title,
        input,
        steps,
        answer(&set, var),
        Verification::ApproximatelyChecked(format!(
            "{checked} points between the scan points agree with the answer"
        )),
        st.fractions,
    );
    solution.notices.push(format!(
        "Numerical solution: values were searched for in [{}, {}]; the interval ends are approximations, and anything outside that range was not examined.",
        -SCAN_RANGE, SCAN_RANGE
    ));
    if truth[0] || truth[truth.len() - 1] {
        solution.notices.push(
            "An end written with a trailing asterisk, such as 50*, is the edge of the searched range, not a boundary: the solution may continue beyond it."
                .into(),
        );
    }
    Ok(solution)
}
