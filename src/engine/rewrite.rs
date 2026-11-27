//! Step-by-step algebraic rewriting: simplify and expand.
//!
//! Each call to [`step`] applies exactly one algebraic rule at the leftmost,
//! innermost place it applies and says which rule it used. Every rule is an
//! identity, so the result is always equal to the input; callers repeat
//! until no rule applies.

use std::collections::BTreeMap;

use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::expr::{BinOp, Expr};
use crate::render::{expr_text, rational_text};
use crate::value::pow_exact;

use super::poly::Poly;

/// Largest exponent folded numerically.
const MAX_FOLD_EXPONENT: i64 = 1000;
/// Largest power of a sum that is expanded.
const MAX_EXPAND_POWER: i64 = 50;

#[derive(Debug, Clone, Copy)]
pub struct Rules {
    /// Multiply out products and powers of sums.
    pub expand: bool,
    /// Write non-integers as fractions in notes.
    pub fractions: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ctx {
    /// The result may be a bare sum (inside parentheses, a sum, or at the root).
    Free,
    /// A sum must be parenthesised here.
    Wrap,
}

type Rewrite = Option<(Expr, String)>;

/// Applies one rule, or returns `None` when the expression is fully simplified.
pub fn step(expr: &Expr, rules: Rules) -> Rewrite {
    rw(expr, Ctx::Free, true, rules).or_else(|| standard_form(expr, rules))
}

/// Runs [`step`] until it stops, with a safety limit against runaway rewriting.
pub fn run(expr: &Expr, rules: Rules) -> (Vec<(Expr, String)>, Expr) {
    let mut out = Vec::new();
    let mut cur = expr.clone();
    for _ in 0..10_000 {
        match step(&cur, rules) {
            Some((next, note)) => {
                out.push((next.clone(), note));
                cur = next;
            }
            None => break,
        }
    }
    (out, cur)
}

fn t(e: &Expr, rules: Rules) -> String {
    expr_text(e, rules.fractions)
}

fn n(r: &BigRational, rules: Rules) -> String {
    let text = rational_text(r, rules.fractions);
    if r.is_negative() {
        format!("({text})")
    } else {
        text
    }
}

fn is_sum(e: &Expr) -> bool {
    matches!(
        e,
        Expr::Binary {
            op: BinOp::Add | BinOp::Sub,
            ..
        }
    )
}

fn is_num(e: &Expr, v: i64) -> bool {
    matches!(e, Expr::Num(x) if *x == BigRational::from_integer(v.into()))
}

fn place(sum: Expr, ctx: Ctx) -> Expr {
    if ctx == Ctx::Wrap {
        Expr::group(sum)
    } else {
        sum
    }
}

/// Flattens `a + b - c` into signed terms (`true` means subtracted).
pub fn sum_terms(e: &Expr) -> Vec<(bool, Expr)> {
    fn go(e: &Expr, neg: bool, out: &mut Vec<(bool, Expr)>) {
        match e {
            Expr::Binary {
                op: BinOp::Add,
                lhs,
                rhs,
            } => {
                go(lhs, neg, out);
                go(rhs, neg, out);
            }
            Expr::Binary {
                op: BinOp::Sub,
                lhs,
                rhs,
            } => {
                go(lhs, neg, out);
                go(rhs, !neg, out);
            }
            other => out.push((neg, other.clone())),
        }
    }
    let mut out = Vec::new();
    go(e, false, &mut out);
    out
}

/// A term with its sign flipped.
fn negate_term(t: Expr) -> Expr {
    match t {
        Expr::Num(c) => Expr::Num(-c),
        Expr::Neg(inner) => *inner,
        Expr::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } if matches!(&*lhs, Expr::Num(_)) => {
            let Expr::Num(c) = *lhs else { unreachable!() };
            if c == -BigRational::one() {
                *rhs
            } else {
                Expr::times(Expr::Num(-c), *rhs)
            }
        }
        other => Expr::negated(other),
    }
}

pub fn build_sum(terms: &[(bool, Expr)]) -> Expr {
    let mut iter = terms.iter();
    let Some((neg, first)) = iter.next() else {
        return Expr::int(0);
    };
    let mut acc = if *neg {
        negate_term(first.clone())
    } else {
        first.clone()
    };
    for (neg, term) in iter {
        acc = Expr::binary(
            if *neg { BinOp::Sub } else { BinOp::Add },
            acc,
            term.clone(),
        );
    }
    acc
}

/// The positive form of a term that carries a minus sign, if it does.
fn negative_term(t: &Expr) -> Option<Expr> {
    match t {
        Expr::Num(c) if c.is_negative() => Some(Expr::Num(-c)),
        Expr::Group(inner) => match &**inner {
            Expr::Num(c) if c.is_negative() => Some(Expr::Num(-c)),
            _ => None,
        },
        Expr::Neg(inner) => Some((**inner).clone()),
        Expr::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } => match &**lhs {
            Expr::Num(c) if c.is_negative() => Some(if *c == -BigRational::one() {
                (**rhs).clone()
            } else {
                Expr::times(Expr::Num(-c), (**rhs).clone())
            }),
            _ => None,
        },
        _ => None,
    }
}

fn mul_factors(e: &Expr, out: &mut Vec<Expr>) {
    match e {
        Expr::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } => {
            mul_factors(lhs, out);
            mul_factors(rhs, out);
        }
        other => out.push(other.clone()),
    }
}

fn build_product(factors: Vec<Expr>) -> Expr {
    let mut iter = factors.into_iter();
    let first = iter.next().unwrap_or_else(|| Expr::int(1));
    iter.fold(first, Expr::times)
}

fn rw(e: &Expr, ctx: Ctx, root: bool, rules: Rules) -> Rewrite {
    match e {
        Expr::Group(inner) => {
            if let Some((next, note)) = rw(inner, Ctx::Free, false, rules) {
                return Some((Expr::group(next), note));
            }
        }
        Expr::Neg(inner) => {
            if let Some((next, note)) = rw(inner, Ctx::Wrap, false, rules) {
                return Some((Expr::negated(next), note));
            }
        }
        Expr::Binary { op, lhs, rhs } => {
            let (lc, rc) = match op {
                BinOp::Add => (Ctx::Free, Ctx::Free),
                BinOp::Sub => (Ctx::Free, Ctx::Wrap),
                _ => (Ctx::Wrap, Ctx::Wrap),
            };
            if let Some((next, note)) = rw(lhs, lc, false, rules) {
                return Some((Expr::binary(*op, next, (**rhs).clone()), note));
            }
            if let Some((next, note)) = rw(rhs, rc, false, rules) {
                return Some((Expr::binary(*op, (**lhs).clone(), next), note));
            }
        }
        Expr::Call { name, args } => {
            for (i, arg) in args.iter().enumerate() {
                if let Some((next, note)) = rw(arg, Ctx::Free, false, rules) {
                    let mut new_args = args.clone();
                    new_args[i] = next;
                    return Some((
                        Expr::Call {
                            name: name.clone(),
                            args: new_args,
                        },
                        note,
                    ));
                }
            }
        }
        _ => {}
    }
    node_rule(e, ctx, root, rules)
}

fn node_rule(e: &Expr, ctx: Ctx, root: bool, rules: Rules) -> Rewrite {
    parentheses(e, root, rules)
        .or_else(|| fold_numbers(e, rules))
        .or_else(|| identity(e))
        .or_else(|| divide_coefficient(e, rules))
        .or_else(|| normalize_product(e, rules))
        .or_else(|| power_rules(e, rules))
        .or_else(|| {
            if rules.expand {
                expand(e, ctx, rules)
            } else {
                None
            }
        })
        .or_else(|| combine_like_terms(e, rules))
}

fn parentheses(e: &Expr, root: bool, _rules: Rules) -> Rewrite {
    match e {
        Expr::Group(inner) => {
            let atomic = match &**inner {
                Expr::Num(c) => !c.is_negative(),
                Expr::Ident(_) | Expr::Call { .. } | Expr::Group(_) => true,
                _ => false,
            };
            if atomic || root {
                return Some(((**inner).clone(), "Remove the parentheses".into()));
            }
            None
        }
        Expr::Binary {
            op: op @ (BinOp::Add | BinOp::Sub),
            lhs,
            rhs,
        } => {
            let sub = *op == BinOp::Sub;
            if let Some(positive) = negative_term(rhs) {
                let flipped = if sub { BinOp::Add } else { BinOp::Sub };
                let note = if sub {
                    "Subtracting a negative term is adding"
                } else {
                    "Adding a negative term is subtracting"
                };
                return Some((
                    Expr::binary(flipped, (**lhs).clone(), positive),
                    note.into(),
                ));
            }
            if let Expr::Group(s) = &**rhs
                && is_sum(s)
            {
                let mut acc = (**lhs).clone();
                for (neg, term) in sum_terms(s) {
                    let minus = neg != sub;
                    acc = Expr::binary(if minus { BinOp::Sub } else { BinOp::Add }, acc, term);
                }
                let note = if sub {
                    "Distribute the minus sign over the parentheses"
                } else {
                    "Remove the parentheses"
                };
                return Some((acc, note.into()));
            }
            if let Expr::Group(s) = &**lhs
                && is_sum(s)
            {
                return Some((
                    Expr::binary(*op, (**s).clone(), (**rhs).clone()),
                    "Remove the parentheses".into(),
                ));
            }
            None
        }
        Expr::Binary {
            op: BinOp::Div | BinOp::Mul,
            lhs,
            rhs,
        } if matches!(&**lhs, Expr::Group(g) if matches!(&**g, Expr::Num(c) if c.is_negative())) => {
            let Expr::Group(g) = &**lhs else {
                unreachable!()
            };
            let Expr::Binary { op, .. } = e else {
                unreachable!()
            };
            Some((
                Expr::binary(*op, (**g).clone(), (**rhs).clone()),
                "Remove the unnecessary parentheses".into(),
            ))
        }
        Expr::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } => {
            let product = |g: &Expr| matches!(g, Expr::Group(m) if matches!(&**m, Expr::Binary { op: BinOp::Mul, .. }));
            if product(rhs) {
                let Expr::Group(m) = &**rhs else { return None };
                return Some((
                    Expr::times((**lhs).clone(), (**m).clone()),
                    "Remove the parentheses around a product".into(),
                ));
            }
            if product(lhs) {
                let Expr::Group(m) = &**lhs else { return None };
                return Some((
                    Expr::times((**m).clone(), (**rhs).clone()),
                    "Remove the parentheses around a product".into(),
                ));
            }
            None
        }
        _ => None,
    }
}

fn fold_numbers(e: &Expr, rules: Rules) -> Rewrite {
    match e {
        Expr::Neg(inner) => {
            let Expr::Num(c) = &**inner else { return None };
            Some((Expr::Num(-c), format!("Negate {}", n(c, rules))))
        }
        Expr::Binary { op, lhs, rhs } => {
            let (Expr::Num(a), Expr::Num(b)) = (&**lhs, &**rhs) else {
                return None;
            };
            let (result, sym) = match op {
                BinOp::Add => (a + b, "+"),
                BinOp::Sub => (a - b, "-"),
                BinOp::Mul => (a * b, "*"),
                BinOp::Div if b.is_zero() => return None,
                BinOp::Div => (a / b, "/"),
                BinOp::Pow => {
                    let k = b.is_integer().then(|| b.to_integer().to_i64()).flatten()?;
                    if k.abs() > MAX_FOLD_EXPONENT {
                        return None;
                    }
                    (pow_exact(a, k).ok()?, "^")
                }
            };
            let shown = rational_text(&result, rules.fractions);
            let text = if *op == BinOp::Pow {
                format!(
                    "{}^{} = {shown}",
                    n(a, rules),
                    rational_text(b, rules.fractions)
                )
            } else {
                format!("{} {sym} {} = {shown}", n(a, rules), n(b, rules))
            };
            Some((Expr::Num(result), text))
        }
        _ => None,
    }
}

fn identity(e: &Expr) -> Rewrite {
    let r = |expr: Expr, note: &str| Some((expr, note.to_string()));
    match e {
        Expr::Neg(inner) => match &**inner {
            Expr::Neg(x) => r((**x).clone(), "Two minus signs cancel"),
            _ => None,
        },
        Expr::Binary { op, lhs, rhs } => {
            let (l, rr) = ((**lhs).clone(), (**rhs).clone());
            match op {
                BinOp::Add if is_num(&rr, 0) => r(l, "Adding 0 changes nothing"),
                BinOp::Add if matches!(rr, Expr::Neg(_)) => {
                    let Expr::Neg(x) = rr else { return None };
                    r(
                        Expr::binary(BinOp::Sub, l, *x),
                        "Adding a negative is subtracting",
                    )
                }
                BinOp::Mul if matches!(rr, Expr::Neg(_)) => {
                    let Expr::Neg(x) = rr else { return None };
                    r(
                        Expr::negated(Expr::binary(BinOp::Mul, l, *x)),
                        "Move the minus sign to the front",
                    )
                }
                BinOp::Div if l == rr && !is_num(&rr, 0) => r(
                    Expr::int(1),
                    "Anything divided by itself is 1 (when it is not 0)",
                ),
                BinOp::Add if is_num(&l, 0) => r(rr, "Adding 0 changes nothing"),
                BinOp::Sub if is_num(&rr, 0) => r(l, "Subtracting 0 changes nothing"),
                BinOp::Sub if is_num(&l, 0) => {
                    r(Expr::negated(rr), "0 minus a term is its negative")
                }
                BinOp::Mul if is_num(&rr, 1) => r(l, "Multiplying by 1 changes nothing"),
                BinOp::Mul if is_num(&l, 1) => r(rr, "Multiplying by 1 changes nothing"),
                BinOp::Mul if is_num(&l, 0) || is_num(&rr, 0) => {
                    r(Expr::int(0), "Anything times 0 is 0")
                }
                BinOp::Div if is_num(&rr, 1) => r(l, "Dividing by 1 changes nothing"),
                BinOp::Div if is_num(&l, 0) && matches!(rr, Expr::Num(ref d) if !d.is_zero()) => {
                    r(Expr::int(0), "0 divided by a non-zero number is 0")
                }
                BinOp::Pow if is_num(&rr, 1) => r(l, "A power of 1 changes nothing"),
                BinOp::Pow if is_num(&rr, 0) && !is_num(&l, 0) => {
                    r(Expr::int(1), "Any non-zero value to the power 0 is 1")
                }
                BinOp::Pow if is_num(&l, 1) => r(Expr::int(1), "1 to any power is 1"),
                _ => None,
            }
        }
        _ => None,
    }
}

/// `2x / 2` becomes `x`: divide the numeric coefficient.
fn divide_coefficient(e: &Expr, rules: Rules) -> Rewrite {
    let Expr::Binary {
        op: BinOp::Div,
        lhs,
        rhs,
    } = e
    else {
        return None;
    };
    let Expr::Num(d) = &**rhs else { return None };
    if d.is_zero() {
        return None;
    }
    let mut factors = Vec::new();
    mul_factors(lhs, &mut factors);
    let Some(Expr::Num(c)) = factors.first().cloned() else {
        return None;
    };
    if factors.len() < 2 {
        return None;
    }
    let q = &c / d;
    let rest = build_product(factors[1..].to_vec());
    let result = if q.is_one() {
        rest
    } else {
        Expr::times(Expr::Num(q.clone()), rest)
    };
    Some((
        result,
        format!(
            "Divide the coefficient: {} / {} = {}",
            n(&c, rules),
            n(d, rules),
            n(&q, rules)
        ),
    ))
}

fn power_parts(f: &Expr) -> (Expr, Option<BigRational>) {
    match f {
        Expr::Binary {
            op: BinOp::Pow,
            lhs,
            rhs,
        } => match &**rhs {
            Expr::Num(k) => ((**lhs).clone(), Some(k.clone())),
            _ => (f.clone(), None),
        },
        other => (other.clone(), Some(BigRational::one())),
    }
}

fn normalize_product(e: &Expr, rules: Rules) -> Rewrite {
    let Expr::Binary { op: BinOp::Mul, .. } = e else {
        return None;
    };
    let mut factors = Vec::new();
    mul_factors(e, &mut factors);

    // A division by a number inside a product: x^3/3 becomes (1/3) x^3.
    if let Some(pos) = factors.iter().position(|f| matches!(f, Expr::Binary { op: BinOp::Div, rhs, .. } if matches!(&**rhs, Expr::Num(d) if !d.is_zero())))
        && factors.len() > 1
    {
        let Expr::Binary { lhs, rhs, .. } = factors[pos].clone() else { unreachable!() };
        let Expr::Num(d) = *rhs else { unreachable!() };
        let note = format!("Treat the division by {} as a fraction coefficient", n(&d, rules));
        factors[pos] = *lhs;
        factors.insert(0, Expr::Num(d.recip()));
        return Some((build_product(factors), note));
    }
    // Several numbers: multiply them into one coefficient at the front.
    let numbers: Vec<&BigRational> = factors.iter().filter_map(Expr::as_num).collect();
    if numbers.len() >= 2 {
        let product = numbers.iter().fold(BigRational::one(), |acc, x| acc * *x);
        let listed = numbers
            .iter()
            .map(|x| n(x, rules))
            .collect::<Vec<_>>()
            .join(" * ");
        let mut rest: Vec<Expr> = factors
            .iter()
            .filter(|f| f.as_num().is_none())
            .cloned()
            .collect();
        rest.insert(0, Expr::Num(product.clone()));
        return Some((
            build_product(rest),
            format!("Multiply the numbers: {listed} = {}", n(&product, rules)),
        ));
    }
    // One number that is not first: write the coefficient first.
    if let Some(pos) = factors.iter().position(|f| f.as_num().is_some())
        && pos > 0
    {
        let c = factors.remove(pos);
        factors.insert(0, c);
        return Some((build_product(factors), "Write the coefficient first".into()));
    }
    // Standard order: numbers, then variables, then functions and groups.
    let rank = |f: &Expr| match f {
        Expr::Num(_) => 0,
        Expr::Ident(_) => 1,
        Expr::Binary {
            op: BinOp::Pow,
            lhs,
            ..
        } if matches!(&**lhs, Expr::Ident(_)) => 1,
        _ => 2,
    };
    let mut ordered = factors.clone();
    ordered.sort_by_key(rank);
    if ordered != factors {
        return Some((
            build_product(ordered),
            "Write the factors in a standard order (numbers, variables, functions)".into(),
        ));
    }
    // Same base twice: add the exponents.
    for i in 0..factors.len() {
        for j in (i + 1)..factors.len() {
            let (bi, ei) = power_parts(&factors[i]);
            let (bj, ej) = power_parts(&factors[j]);
            let mergeable = match &bi {
                Expr::Ident(_) | Expr::Call { .. } => true,
                Expr::Group(_) => !rules.expand,
                _ => false,
            };
            if let (true, Some(ei), Some(ej)) = (mergeable, ei, ej)
                && bi.strip_groups() == bj.strip_groups()
            {
                let sum = &ei + &ej;
                let merged = if sum.is_zero() {
                    Expr::int(1)
                } else if sum.is_one() {
                    bi.clone()
                } else {
                    Expr::power(bi.clone(), Expr::Num(sum.clone()))
                };
                let note = format!(
                    "Same base, add the exponents: {}^{} * {}^{} = {}^{}",
                    t(&bi, rules),
                    rational_text(&ei, rules.fractions),
                    t(&bi, rules),
                    rational_text(&ej, rules.fractions),
                    t(&bi, rules),
                    rational_text(&sum, rules.fractions)
                );
                let mut out = factors.clone();
                out[i] = merged;
                out.remove(j);
                return Some((build_product(out), note));
            }
        }
    }
    None
}

fn power_rules(e: &Expr, rules: Rules) -> Rewrite {
    let Expr::Binary {
        op: BinOp::Pow,
        lhs,
        rhs,
    } = e
    else {
        return None;
    };
    let Expr::Num(k) = &**rhs else { return None };
    let inner = match &**lhs {
        Expr::Group(g) => &**g,
        other => other,
    };
    // (x^a)^k = x^(a k)
    if let Expr::Binary {
        op: BinOp::Pow,
        lhs: base,
        rhs: exp,
    } = inner
        && let Expr::Num(a) = &**exp
    {
        let product = a * k;
        return Some((
            Expr::power((**base).clone(), Expr::Num(product.clone())),
            format!(
                "Power of a power: multiply the exponents {} * {} = {}",
                n(a, rules),
                n(k, rules),
                n(&product, rules)
            ),
        ));
    }
    // (a b)^k = a^k b^k
    if matches!(&**lhs, Expr::Group(_))
        && matches!(inner, Expr::Binary { op: BinOp::Mul, .. })
        && k.is_integer()
        && *k >= BigRational::from_integer(2.into())
    {
        let mut factors = Vec::new();
        mul_factors(inner, &mut factors);
        let powered = factors
            .into_iter()
            .map(|f| {
                let base = if matches!(f, Expr::Binary { op: BinOp::Pow, .. }) {
                    Expr::group(f)
                } else {
                    f
                };
                Expr::power(base, Expr::Num(k.clone()))
            })
            .collect();
        return Some((
            build_product(powered),
            "Apply the power to each factor".into(),
        ));
    }
    None
}

fn expand(e: &Expr, ctx: Ctx, rules: Rules) -> Rewrite {
    match e {
        Expr::Binary {
            op: BinOp::Pow,
            lhs,
            rhs,
        } => {
            let (Expr::Group(s), Expr::Num(k)) = (&**lhs, &**rhs) else {
                return None;
            };
            if !is_sum(s) || !k.is_integer() || *k < BigRational::from_integer(2.into()) {
                return None;
            }
            let k = k.to_integer().to_i64()?;
            if k > MAX_EXPAND_POWER {
                return None;
            }
            let rest = if k == 2 {
                (**lhs).clone()
            } else {
                Expr::power((**lhs).clone(), Expr::int(k - 1))
            };
            Some((
                Expr::times((**lhs).clone(), rest),
                format!("Write the power as a product: {}^{k}", t(lhs, rules)),
            ))
        }
        Expr::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } => {
            if let Expr::Group(s) = &**lhs
                && is_sum(s)
            {
                let terms = sum_terms(s);
                let parts: Vec<(bool, Expr)> = terms
                    .into_iter()
                    .map(|(neg, term)| (neg, Expr::times(term, (**rhs).clone())))
                    .collect();
                return Some((
                    place(build_sum(&parts), ctx),
                    format!("Distribute {} over {}", t(rhs, rules), t(lhs, rules)),
                ));
            }
            if let Expr::Group(s) = &**rhs
                && is_sum(s)
            {
                let terms = sum_terms(s);
                let parts: Vec<(bool, Expr)> = terms
                    .into_iter()
                    .map(|(neg, term)| (neg, Expr::times((**lhs).clone(), term)))
                    .collect();
                return Some((
                    place(build_sum(&parts), ctx),
                    format!("Distribute {} over {}", t(lhs, rules), t(rhs, rules)),
                ));
            }
            None
        }
        Expr::Neg(inner) => {
            let Expr::Group(s) = &**inner else {
                return None;
            };
            if !is_sum(s) {
                return None;
            }
            let parts: Vec<(bool, Expr)> = sum_terms(s)
                .into_iter()
                .map(|(neg, term)| (!neg, term))
                .collect();
            Some((
                place(build_sum(&parts), ctx),
                "Distribute the minus sign".into(),
            ))
        }
        Expr::Binary {
            op: BinOp::Div,
            lhs,
            rhs,
        } => {
            let (Expr::Group(s), Expr::Num(_)) = (&**lhs, &**rhs) else {
                return None;
            };
            if !is_sum(s) {
                return None;
            }
            let parts: Vec<(bool, Expr)> = sum_terms(s)
                .into_iter()
                .map(|(neg, term)| (neg, Expr::over(term, (**rhs).clone())))
                .collect();
            Some((
                place(build_sum(&parts), ctx),
                format!("Divide each term by {}", t(rhs, rules)),
            ))
        }
        _ => None,
    }
}

/// Coefficient and the non-numeric factors of a term.
fn term_parts(e: &Expr) -> (BigRational, Vec<Expr>) {
    match e {
        Expr::Num(c) => (c.clone(), Vec::new()),
        Expr::Neg(inner) => {
            let (c, f) = term_parts(inner);
            (-c, f)
        }
        Expr::Group(inner) if !is_sum(inner) => term_parts(inner),
        Expr::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } => {
            let ((c1, mut f1), (c2, f2)) = (term_parts(lhs), term_parts(rhs));
            f1.extend(f2);
            (c1 * c2, f1)
        }
        Expr::Binary {
            op: BinOp::Div,
            lhs,
            rhs,
        } => match &**rhs {
            Expr::Num(d) if !d.is_zero() => {
                let (c, f) = term_parts(lhs);
                (c / d, f)
            }
            _ => (BigRational::one(), vec![e.clone()]),
        },
        other => (BigRational::one(), vec![other.clone()]),
    }
}

/// Canonical key of the non-numeric part: sorted (base, exponent) pairs.
fn term_key(factors: &[Expr]) -> Vec<(String, BigRational)> {
    let mut map: BTreeMap<String, BigRational> = BTreeMap::new();
    for f in factors {
        let (base, exp) = power_parts(f);
        match exp {
            Some(k) => {
                *map.entry(format!("{:?}", base.strip_groups()))
                    .or_insert_with(BigRational::zero) += k
            }
            None => {
                map.insert(format!("{:?}", f.strip_groups()), BigRational::one());
            }
        }
    }
    map.into_iter().collect()
}

fn build_term(c: &BigRational, factors: &[Expr]) -> Expr {
    if factors.is_empty() {
        return Expr::Num(c.clone());
    }
    let product = build_product(factors.to_vec());
    if c.is_one() {
        product
    } else {
        Expr::times(Expr::Num(c.clone()), product)
    }
}

/// A term split into coefficient, factors and the canonical key of the factors.
type KeyedTerm = (BigRational, Vec<Expr>, Vec<(String, BigRational)>);

fn combine_like_terms(e: &Expr, rules: Rules) -> Rewrite {
    if !is_sum(e) {
        return None;
    }
    let terms = sum_terms(e);
    let keyed: Vec<KeyedTerm> = terms
        .iter()
        .map(|(neg, term)| {
            let (c, f) = term_parts(term);
            let key = term_key(&f);
            (if *neg { -c } else { c }, f, key)
        })
        .collect();
    for i in 0..keyed.len() {
        let group: Vec<usize> = (i..keyed.len())
            .filter(|j| keyed[*j].2 == keyed[i].2)
            .collect();
        if group.len() < 2 || group[0] != i {
            continue;
        }
        let total = group
            .iter()
            .fold(BigRational::zero(), |acc, j| acc + &keyed[*j].0);
        let originals = group
            .iter()
            .map(|j| {
                let (neg, term) = &terms[*j];
                let text = t(term, rules);
                (neg, text)
            })
            .enumerate()
            .map(|(k, (neg, text))| match (k, neg) {
                (0, false) => text,
                (0, true) => format!("-{text}"),
                (_, false) => format!(" + {text}"),
                (_, true) => format!(" - {text}"),
            })
            .collect::<String>();
        let combined = build_term(&total.abs(), &keyed[i].1);
        let shown = if total.is_zero() {
            "0".to_string()
        } else {
            t(&build_term(&total, &keyed[i].1), rules)
        };
        let mut out: Vec<(bool, Expr)> = Vec::new();
        for (j, (neg, term)) in terms.iter().enumerate() {
            if j == i {
                if !total.is_zero() {
                    out.push((total.is_negative(), combined.clone()));
                }
            } else if !group.contains(&j) {
                out.push((*neg, term.clone()));
            }
        }
        let result = if out.is_empty() {
            Expr::int(0)
        } else {
            build_sum(&out)
        };
        let kind = if keyed[i].1.is_empty() {
            "Combine the numbers"
        } else {
            "Combine like terms"
        };
        return Some((result, format!("{kind}: {originals} = {shown}")));
    }
    None
}

/// Reorders the terms of a sum of monomials into descending powers, keeping each term as written.
fn standard_form(e: &Expr, rules: Rules) -> Rewrite {
    let _ = rules;
    if !is_sum(e) {
        return None;
    }
    let terms = sum_terms(e);
    let mut keyed = Vec::new();
    for (neg, term) in &terms {
        let poly = Poly::from_expr(term)?;
        let (monomial, _) = poly.terms().next().map(|(m, c)| (m.clone(), c.clone()))?;
        if poly.terms().count() != 1 {
            return None;
        }
        keyed.push((monomial, (*neg, term.clone())));
    }
    let variables: Vec<String> = {
        let mut v: Vec<String> = keyed.iter().flat_map(|(m, _)| m.keys().cloned()).collect();
        v.sort();
        v.dedup();
        v
    };
    let main = variables
        .iter()
        .max_by_key(|v| {
            keyed
                .iter()
                .map(|(m, _)| m.get(*v).copied().unwrap_or(0))
                .max()
                .unwrap_or(0)
        })
        .cloned();
    let key = |m: &super::poly::Monomial| {
        (
            main.as_ref().map_or(0, |v| m.get(v).copied().unwrap_or(0)),
            m.values().sum::<u32>(),
        )
    };
    let mut sorted = keyed.clone();
    sorted.sort_by(|(a, _), (b, _)| key(b).cmp(&key(a)).then_with(|| a.cmp(b)));
    if sorted
        .iter()
        .map(|(_, t)| t)
        .eq(keyed.iter().map(|(_, t)| t))
    {
        return None;
    }
    let ordered: Vec<(bool, Expr)> = sorted.into_iter().map(|(_, t)| t).collect();
    Some((
        build_sum(&ordered),
        "Write in standard form (highest power first)".into(),
    ))
}

/// Number of whole steps needed is unbounded; this helper just exposes a safe `i64` read.
pub fn to_i64(r: &BigRational) -> Option<i64> {
    r.is_integer().then(|| r.to_integer().to_i64()).flatten()
}

/// Greatest common divisor of two integers.
pub fn gcd(a: &BigInt, b: &BigInt) -> BigInt {
    use num_integer::Integer;
    a.gcd(b)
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

    fn rules(expand: bool) -> Rules {
        Rules {
            expand,
            fractions: true,
        }
    }

    fn finish(s: &str, expand: bool) -> (Vec<String>, Expr) {
        let (steps, last) = run(&p(s), rules(expand));
        (steps.into_iter().map(|(_, n)| n).collect(), last)
    }

    fn same(a: &Expr, b: &str) -> bool {
        Poly::from_expr(a) == Poly::from_expr(&p(b))
    }

    #[test]
    fn every_rewrite_preserves_the_polynomial() {
        for s in [
            "2x + 3x",
            "(x + 1)^2",
            "(x + 1)(x - 1)",
            "(x + 2)(x + 3)(x - 1)",
            "3(x - 2) - 2(x + 5)",
            "(2x - 3)^3",
            "x(x + 1) - x^2",
            "-(a + b)(a - b)",
            "(x + y)^2 - (x - y)^2",
            "2x * 3x",
            "(x/2 + 1)(x/3 - 1)",
            "5 - (x - 3) + 2(x + 1)",
            "x*x*x + x^2*x",
        ] {
            let original = Poly::from_expr(&p(s)).unwrap();
            let (steps, last) = run(&p(s), rules(true));
            // Intermediate expressions must all be equal to the input.
            let mut cur = p(s);
            for _ in &steps {
                cur = match step(&cur, rules(true)) {
                    Some((next, _)) => next,
                    None => break,
                };
                assert_eq!(
                    Poly::from_expr(&cur).as_ref(),
                    Some(&original),
                    "{s}: {cur:?}"
                );
            }
            assert_eq!(Poly::from_expr(&last), Some(original), "{s}");
        }
    }

    #[test]
    fn expands_known_products() {
        assert!(same(&finish("(x + 1)^2", true).1, "x^2 + 2x + 1"));
        let (_, last) = finish("(x + 2)(x + 3)", true);
        assert_eq!(expr_text(&last, true), "x^2 + 5x + 6");
        let (_, last) = finish("3(x - 2) - 2(x + 5)", true);
        assert_eq!(expr_text(&last, true), "x - 16");
    }

    #[test]
    fn steps_are_single_rules_with_notes() {
        let (notes, _) = finish("2(x + 3)", true);
        assert!(
            notes[0].starts_with("Distribute 2 over (x + 3)"),
            "{notes:?}"
        );
        assert!(
            notes
                .iter()
                .any(|n| n.contains("Multiply the numbers") || n.contains("2 * 3"))
        );
        let (notes, last) = finish("2x + 3x + 4", false);
        assert_eq!(expr_text(&last, true), "5x + 4");
        assert_eq!(notes.len(), 1);
        assert!(notes[0].contains("Combine like terms: 2x + 3x = 5x"));
    }

    #[test]
    fn simplify_does_not_expand() {
        let (_, last) = finish("(x + 1)(x + 2)", false);
        assert_eq!(expr_text(&last, true), "(x + 1)(x + 2)");
        let (_, last) = finish("(x + 1)(x + 1)", false);
        assert_eq!(expr_text(&last, true), "(x + 1)^2");
    }

    #[test]
    fn identities_and_cancellation() {
        assert_eq!(expr_text(&finish("x + 0", false).1, true), "x");
        assert_eq!(expr_text(&finish("1 * x^1", false).1, true), "x");
        assert_eq!(expr_text(&finish("x - x", false).1, true), "0");
        assert_eq!(expr_text(&finish("2x/2", false).1, true), "x");
        assert_eq!(expr_text(&finish("x * x", false).1, true), "x^2");
        assert_eq!(expr_text(&finish("(x^2)^3", false).1, true), "x^6");
        assert_eq!(expr_text(&finish("(2x)^2", false).1, true), "4x^2");
        assert_eq!(expr_text(&finish("x^2 + 1 - x^2", false).1, true), "1");
    }

    #[test]
    fn standard_form_orders_terms() {
        let (notes, last) = finish("3 - x + 2x^2", false);
        assert_eq!(expr_text(&last, true), "2x^2 - x + 3");
        assert!(notes.iter().any(|n| n.contains("standard form")));
    }

    #[test]
    fn non_polynomial_expressions_are_left_alone_but_simplified() {
        let (_, last) = finish("sin(x) + sin(x)", false);
        assert_eq!(expr_text(&last, true), "2sin(x)");
        let (_, last) = finish("sqrt(x) * 1", false);
        assert_eq!(expr_text(&last, true), "sqrt(x)");
    }
}
