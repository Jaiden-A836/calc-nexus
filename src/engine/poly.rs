//! Multivariate polynomials with exact rational coefficients.
//!
//! Used as an independent normal form: rewriting steps are checked against
//! polynomial arithmetic, and equation solvers read coefficients from it.

use std::collections::BTreeMap;

use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::expr::{BinOp, Expr};
use crate::value::MAX_EXPONENT;

/// Variable exponents of one term, such as `x^2 y`.
pub type Monomial = BTreeMap<String, u32>;

#[derive(Debug, Clone, PartialEq)]
pub struct Poly {
    terms: BTreeMap<Monomial, BigRational>,
}

/// Largest total degree accepted when expanding powers.
const MAX_DEGREE: u32 = 200;

impl Poly {
    pub fn zero() -> Self {
        Poly {
            terms: BTreeMap::new(),
        }
    }

    pub fn constant(c: BigRational) -> Self {
        let mut p = Poly::zero();
        if !c.is_zero() {
            p.terms.insert(Monomial::new(), c);
        }
        p
    }

    pub fn var(name: &str) -> Self {
        let mut m = Monomial::new();
        m.insert(name.to_string(), 1);
        Poly {
            terms: BTreeMap::from([(m, BigRational::one())]),
        }
    }

    pub fn is_zero(&self) -> bool {
        self.terms.is_empty()
    }

    pub fn terms(&self) -> impl Iterator<Item = (&Monomial, &BigRational)> {
        self.terms.iter()
    }

    pub fn as_constant(&self) -> Option<BigRational> {
        match self.terms.len() {
            0 => Some(BigRational::zero()),
            1 => self.terms.get(&Monomial::new()).cloned(),
            _ => None,
        }
    }

    pub fn variables(&self) -> Vec<String> {
        let mut out: Vec<String> = self.terms.keys().flat_map(|m| m.keys().cloned()).collect();
        out.sort();
        out.dedup();
        out
    }

    pub fn degree_in(&self, var: &str) -> u32 {
        self.terms
            .keys()
            .map(|m| m.get(var).copied().unwrap_or(0))
            .max()
            .unwrap_or(0)
    }

    pub fn total_degree(&self) -> u32 {
        self.terms
            .keys()
            .map(|m| m.values().sum())
            .max()
            .unwrap_or(0)
    }

    fn insert(&mut self, m: Monomial, c: BigRational) {
        if c.is_zero() {
            return;
        }
        let entry = self
            .terms
            .entry(m.clone())
            .or_insert_with(BigRational::zero);
        *entry += c;
        if entry.is_zero() {
            self.terms.remove(&m);
        }
    }

    pub fn add(&self, other: &Poly) -> Poly {
        let mut out = self.clone();
        for (m, c) in &other.terms {
            out.insert(m.clone(), c.clone());
        }
        out
    }

    pub fn neg(&self) -> Poly {
        Poly {
            terms: self.terms.iter().map(|(m, c)| (m.clone(), -c)).collect(),
        }
    }

    pub fn sub(&self, other: &Poly) -> Poly {
        self.add(&other.neg())
    }

    pub fn scale(&self, k: &BigRational) -> Poly {
        let mut out = Poly::zero();
        for (m, c) in &self.terms {
            out.insert(m.clone(), c * k);
        }
        out
    }

    pub fn mul(&self, other: &Poly) -> Poly {
        let mut out = Poly::zero();
        for (m1, c1) in &self.terms {
            for (m2, c2) in &other.terms {
                let mut m = m1.clone();
                for (v, e) in m2 {
                    *m.entry(v.clone()).or_insert(0) += e;
                }
                out.insert(m, c1 * c2);
            }
        }
        out
    }

    /// Derivative with respect to `var`.
    pub fn derivative(&self, var: &str) -> Poly {
        let mut out = Poly::zero();
        for (m, c) in &self.terms {
            let e = m.get(var).copied().unwrap_or(0);
            if e == 0 {
                continue;
            }
            let mut rest = m.clone();
            if e == 1 {
                rest.remove(var);
            } else {
                rest.insert(var.to_string(), e - 1);
            }
            out.insert(rest, c * BigRational::from_integer(e.into()));
        }
        out
    }

    pub fn pow(&self, n: u32) -> Option<Poly> {
        if n > 0 && self.total_degree().saturating_mul(n) > MAX_DEGREE {
            return None;
        }
        let mut out = Poly::constant(BigRational::one());
        for _ in 0..n {
            out = out.mul(self);
        }
        Some(out)
    }

    /// Coefficient of `var^k` as a polynomial in the other variables.
    pub fn coeff_in(&self, var: &str, k: u32) -> Poly {
        let mut out = Poly::zero();
        for (m, c) in &self.terms {
            if m.get(var).copied().unwrap_or(0) == k {
                let mut rest = m.clone();
                rest.remove(var);
                out.insert(rest, c.clone());
            }
        }
        out
    }

    /// Coefficients of a univariate polynomial, lowest degree first.
    pub fn coefficients(&self, var: &str) -> Option<Vec<BigRational>> {
        if self.variables().iter().any(|v| v != var) {
            return None;
        }
        let degree = self.degree_in(var);
        Some(
            (0..=degree)
                .map(|k| self.coeff_in(var, k).as_constant().unwrap_or_default())
                .collect(),
        )
    }

    pub fn from_coefficients(var: &str, coeffs: &[BigRational]) -> Poly {
        let mut out = Poly::zero();
        for (k, c) in coeffs.iter().enumerate() {
            let mut m = Monomial::new();
            if k > 0 {
                m.insert(var.to_string(), k as u32);
            }
            out.insert(m, c.clone());
        }
        out
    }

    pub fn eval(&self, values: &BTreeMap<String, BigRational>) -> Option<BigRational> {
        let mut total = BigRational::zero();
        for (m, c) in &self.terms {
            let mut term = c.clone();
            for (v, e) in m {
                let x = values.get(v)?;
                term *= crate::value::pow_exact(x, i64::from(*e)).ok()?;
            }
            total += term;
        }
        Some(total)
    }

    /// Parses a polynomial expression. Returns `None` for anything else
    /// (functions, division by variables, negative or symbolic exponents).
    pub fn from_expr(e: &Expr) -> Option<Poly> {
        Some(match e {
            Expr::Num(n) => Poly::constant(n.clone()),
            Expr::Ident(n) if !crate::mode::is_constant(n) => Poly::var(n),
            Expr::Group(i) => Poly::from_expr(i)?,
            Expr::Neg(i) => Poly::from_expr(i)?.neg(),
            Expr::Binary { op, lhs, rhs } => match op {
                BinOp::Add => Poly::from_expr(lhs)?.add(&Poly::from_expr(rhs)?),
                BinOp::Sub => Poly::from_expr(lhs)?.sub(&Poly::from_expr(rhs)?),
                BinOp::Mul => Poly::from_expr(lhs)?.mul(&Poly::from_expr(rhs)?),
                BinOp::Div => {
                    let d = Poly::from_expr(rhs)?
                        .as_constant()
                        .filter(|d| !d.is_zero())?;
                    Poly::from_expr(lhs)?.scale(&d.recip())
                }
                BinOp::Pow => {
                    let n = Poly::from_expr(rhs)?.as_constant()?;
                    if !n.is_integer()
                        || n.is_negative()
                        || n > BigRational::from_integer(MAX_EXPONENT.into())
                    {
                        return None;
                    }
                    Poly::from_expr(lhs)?.pow(n.to_integer().to_u32()?)?
                }
            },
            _ => return None,
        })
    }

    /// Terms in display order: descending degree in `main` (if any), then
    /// total degree, then variable names.
    pub fn ordered_terms(&self, main: Option<&str>) -> Vec<(&Monomial, &BigRational)> {
        let mut terms: Vec<_> = self.terms.iter().collect();
        terms.sort_by(|(a, _), (b, _)| {
            let key = |m: &Monomial| {
                let main_deg = main.map_or(0, |v| m.get(v).copied().unwrap_or(0));
                (main_deg, m.values().sum::<u32>())
            };
            key(b).cmp(&key(a)).then_with(|| a.cmp(b))
        });
        terms
    }

    /// A sum in standard form, such as `2x^2 - 3x + 1`.
    pub fn to_expr(&self, main: Option<&str>) -> Expr {
        let terms = self.ordered_terms(main);
        if terms.is_empty() {
            return Expr::int(0);
        }
        let mut out: Option<Expr> = None;
        for (m, c) in terms {
            let negative = c.is_negative();
            out = Some(match out {
                None => monomial_expr(m, c),
                Some(acc) => {
                    let op = if negative { BinOp::Sub } else { BinOp::Add };
                    Expr::binary(op, acc, monomial_expr(m, &c.abs()))
                }
            });
        }
        out.expect("at least one term")
    }
}

/// `c * x^a * y^b` with the coefficient first and `1`/`x^1` omitted.
pub fn monomial_expr(m: &Monomial, c: &BigRational) -> Expr {
    let mut factors: Vec<Expr> = m
        .iter()
        .map(|(v, e)| {
            if *e == 1 {
                Expr::var(v)
            } else {
                Expr::power(Expr::var(v), Expr::int(i64::from(*e)))
            }
        })
        .collect();
    if factors.is_empty() {
        return Expr::Num(c.clone());
    }
    let mut out = factors.remove(0);
    for f in factors {
        out = Expr::times(out, f);
    }
    if c.is_one() {
        out
    } else if *c == -BigRational::one() {
        Expr::negated(out)
    } else {
        Expr::times(Expr::Num(c.clone()), out)
    }
}

/// Polynomial division with remainder over the rationals, in one variable.
pub fn divide(
    num: &[BigRational],
    den: &[BigRational],
) -> Option<(Vec<BigRational>, Vec<BigRational>)> {
    let trim = |v: &[BigRational]| {
        let mut v = v.to_vec();
        while v.last().is_some_and(Zero::is_zero) {
            v.pop();
        }
        v
    };
    let den = trim(den);
    let mut rem = trim(num);
    let lead = den.last()?.clone();
    if rem.len() < den.len() {
        return Some((Vec::new(), rem));
    }
    let mut quot = vec![BigRational::zero(); rem.len() - den.len() + 1];
    while rem.len() >= den.len() && !rem.is_empty() {
        let shift = rem.len() - den.len();
        let factor = rem.last()? / &lead;
        for (i, d) in den.iter().enumerate() {
            rem[shift + i] -= &factor * d;
        }
        quot[shift] = factor;
        rem = trim(&rem);
    }
    Some((trim(&quot), rem))
}

/// Least common multiple of denominators, to clear fractions.
pub fn clear_denominators(coeffs: &[BigRational]) -> (Vec<BigInt>, BigInt) {
    use num_integer::Integer;
    let lcm = coeffs
        .iter()
        .fold(BigInt::one(), |acc, c| acc.lcm(c.denom()));
    (
        coeffs
            .iter()
            .map(|c| (c * BigRational::from_integer(lcm.clone())).to_integer())
            .collect(),
        lcm,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{ParseOptions, parse};

    fn poly(s: &str) -> Poly {
        let e = parse(
            s,
            ParseOptions {
                shorthand: true,
                units: false,
            },
        )
        .unwrap();
        Poly::from_expr(&e).unwrap()
    }

    fn r(n: i64) -> BigRational {
        BigRational::from_integer(n.into())
    }

    #[test]
    fn arithmetic_matches_expansion() {
        assert_eq!(poly("(x + 1)^2"), poly("x^2 + 2x + 1"));
        assert_eq!(poly("(x + 1)(x - 1)"), poly("x^2 - 1"));
        assert_eq!(poly("(a + b)^3"), poly("a^3 + 3a^2 b + 3a b^2 + b^3"));
        assert_eq!(poly("2(x + 3) - 2x"), poly("6"));
        assert_eq!(poly("x/2 + x/2"), poly("x"));
    }

    #[test]
    fn rejects_non_polynomials() {
        for s in ["sin(x)", "1/x", "x^-1", "x^y", "x^0.5", "pi x"] {
            let e = parse(
                s,
                ParseOptions {
                    shorthand: true,
                    units: false,
                },
            )
            .unwrap();
            assert!(Poly::from_expr(&e).is_none(), "{s}");
        }
    }

    #[test]
    fn standard_form_ordering() {
        let p = poly("3 - x + 2x^2");
        let rendered = format!("{:?}", p.to_expr(Some("x")));
        assert!(rendered.find("Num").is_some());
        let q = p.to_expr(Some("x"));
        assert_eq!(Poly::from_expr(&q).unwrap(), p);
        // First term is the highest degree.
        assert!(matches!(&q, Expr::Binary { op: BinOp::Add, .. }));
    }

    #[test]
    fn coefficients_and_evaluation() {
        let p = poly("2x^2 - 3x + 1");
        assert_eq!(p.coefficients("x").unwrap(), vec![r(1), r(-3), r(2)]);
        assert_eq!(
            p.eval(&BTreeMap::from([("x".to_string(), r(1))])),
            Some(r(0))
        );
        assert_eq!(p.degree_in("x"), 2);
        assert!(poly("x y").coefficients("x").is_none());
    }

    #[test]
    fn division_with_remainder() {
        // (x^2 - 1) / (x - 1) = x + 1
        let (q, rem) = divide(&[r(-1), r(0), r(1)], &[r(-1), r(1)]).unwrap();
        assert_eq!(q, vec![r(1), r(1)]);
        assert!(rem.is_empty());
        let (_, rem) = divide(&[r(1), r(0), r(1)], &[r(-1), r(1)]).unwrap();
        assert_eq!(rem, vec![r(2)]);
    }

    #[test]
    fn huge_powers_are_refused() {
        let e = parse("(x + 1)^500", ParseOptions::default()).unwrap();
        assert!(Poly::from_expr(&e).is_none());
    }
}
