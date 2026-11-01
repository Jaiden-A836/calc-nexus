//! Complex numbers: `3 + 4i`, `(1 + 2i)(3 - i)`, `sqrt(-4)`, `abs(3 + 4i)`, `e^(i*pi)`.
//!
//! Values are exact Gaussian rationals `a + bi` while every operation allows it; anything
//! irrational (a general root, a logarithm, a trigonometric value, `pi`) switches that value to
//! floating point, and the step says so. Like the real-number engine, the expression is
//! reduced one operation at a time, leftmost and innermost first. The answer is checked by an
//! independent floating-point evaluation of the original expression.

use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::config::Angle;
use crate::error::EvalError;
use crate::expr::{BinOp, Expr};
use crate::render::{expr_text, format_float, rational_text};
use crate::solution::{Answer, Item, Layout, Solution, Step, Verification};
use crate::value::{Value, ratio_to_f64};

/// Largest integer exponent worked out exactly.
const MAX_EXPONENT: i64 = 1000;

/// A complex number: exact while possible.
#[derive(Debug, Clone, PartialEq)]
pub enum Z {
    Exact(BigRational, BigRational),
    Approx(f64, f64),
}

impl Z {
    fn parts(&self) -> (f64, f64) {
        match self {
            Z::Exact(a, b) => (ratio_to_f64(a), ratio_to_f64(b)),
            Z::Approx(a, b) => (*a, *b),
        }
    }

    fn exact(re: i64, im: i64) -> Z {
        Z::Exact(
            BigRational::from_integer(re.into()),
            BigRational::from_integer(im.into()),
        )
    }

    fn is_real(&self) -> bool {
        match self {
            Z::Exact(_, b) => b.is_zero(),
            Z::Approx(_, b) => *b == 0.0,
        }
    }
}

// ----- recognising and building values --------------------------------------------------

fn is_i(e: &Expr) -> bool {
    matches!(e, Expr::Ident(n) if n == "i")
}

fn real_part(e: &Expr) -> Option<Z> {
    match e {
        Expr::Num(n) => Some(Z::Exact(n.clone(), BigRational::zero())),
        Expr::Approx(f) => Some(Z::Approx(*f, 0.0)),
        _ => None,
    }
}

fn imag_part(e: &Expr) -> Option<Z> {
    match e {
        Expr::Ident(n) if n == "i" => Some(Z::exact(0, 1)),
        Expr::Neg(inner) => imag_part(inner).map(|z| neg(&z)),
        Expr::Binary {
            op: BinOp::Mul,
            lhs,
            rhs,
        } if is_i(rhs) => real_part(lhs).map(|z| match z {
            Z::Exact(a, _) => Z::Exact(BigRational::zero(), a),
            Z::Approx(a, _) => Z::Approx(0.0, a),
        }),
        _ => None,
    }
}

/// The value of an expression that is already in the form `a`, `bi` or `a + bi`.
pub fn value_of(e: &Expr) -> Option<Z> {
    if let Expr::Group(inner) = e {
        return value_of(inner);
    }
    if let Some(z) = real_part(e) {
        return Some(z);
    }
    if let Some(z) = imag_part(e) {
        return Some(z);
    }
    match e {
        Expr::Neg(inner) => real_part(inner).map(|z| neg(&z)),
        Expr::Binary {
            op: op @ (BinOp::Add | BinOp::Sub),
            lhs,
            rhs,
        } => {
            let (re, im) = (real_part(lhs)?, imag_part(rhs)?);
            let im = if *op == BinOp::Sub { neg(&im) } else { im };
            Some(add(&re, &im))
        }
        _ => None,
    }
}

fn num_expr(x: &BigRational) -> Expr {
    Expr::Num(x.clone())
}

fn imag_expr(b: &BigRational, approx: bool, bf: f64) -> Expr {
    // `i`, `-i`, or `bi` with a positive or negative coefficient.
    if approx {
        return Expr::times(Expr::Approx(bf), Expr::var("i"));
    }
    if b.is_one() {
        Expr::var("i")
    } else {
        Expr::times(num_expr(b), Expr::var("i"))
    }
}

/// The canonical expression for a value: `a`, `bi` or `a + bi` (`a - bi` for a negative part).
pub fn to_expr(z: &Z) -> Expr {
    match z {
        Z::Exact(a, b) => {
            if b.is_zero() {
                return num_expr(a);
            }
            let imaginary = |abs: &BigRational| imag_expr(abs, false, 0.0);
            if a.is_zero() {
                return if *b == -BigRational::one() {
                    Expr::Neg(Box::new(Expr::var("i")))
                } else if b.is_negative() {
                    Expr::times(num_expr(b), Expr::var("i"))
                } else {
                    imaginary(b)
                };
            }
            if b.is_negative() {
                Expr::minus(num_expr(a), imaginary(&-b))
            } else {
                Expr::plus(num_expr(a), imaginary(b))
            }
        }
        Z::Approx(a, b) => {
            if *b == 0.0 {
                return Expr::Approx(*a);
            }
            let imaginary = |abs: f64| {
                if abs == 1.0 {
                    Expr::var("i")
                } else {
                    imag_expr(&BigRational::zero(), true, abs)
                }
            };
            if *a == 0.0 {
                return if *b == -1.0 {
                    Expr::Neg(Box::new(Expr::var("i")))
                } else if *b < 0.0 {
                    Expr::times(Expr::Approx(*b), Expr::var("i"))
                } else {
                    imaginary(*b)
                };
            }
            if *b < 0.0 {
                Expr::minus(Expr::Approx(*a), imaginary(-b))
            } else {
                Expr::plus(Expr::Approx(*a), imaginary(*b))
            }
        }
    }
}

// ----- arithmetic on values --------------------------------------------------------------

fn neg(z: &Z) -> Z {
    match z {
        Z::Exact(a, b) => Z::Exact(-a, -b),
        Z::Approx(a, b) => Z::Approx(-a, -b),
    }
}

fn add(x: &Z, y: &Z) -> Z {
    match (x, y) {
        (Z::Exact(a, b), Z::Exact(c, d)) => Z::Exact(a + c, b + d),
        _ => {
            let ((a, b), (c, d)) = (x.parts(), y.parts());
            Z::Approx(a + c, b + d)
        }
    }
}

fn sub(x: &Z, y: &Z) -> Z {
    add(x, &neg(y))
}

fn mul(x: &Z, y: &Z) -> Z {
    match (x, y) {
        (Z::Exact(a, b), Z::Exact(c, d)) => Z::Exact(a * c - b * d, a * d + b * c),
        _ => {
            let ((a, b), (c, d)) = (x.parts(), y.parts());
            Z::Approx(a * c - b * d, a * d + b * c)
        }
    }
}

fn div(x: &Z, y: &Z) -> Result<Z, EvalError> {
    match (x, y) {
        (_, Z::Exact(c, d)) if c.is_zero() && d.is_zero() => Err(EvalError::DivisionByZero),
        (Z::Exact(a, b), Z::Exact(c, d)) => {
            let n = c * c + d * d;
            Ok(Z::Exact((a * c + b * d) / &n, (b * c - a * d) / &n))
        }
        _ => {
            let ((a, b), (c, d)) = (x.parts(), y.parts());
            let n = c * c + d * d;
            if n == 0.0 {
                return Err(EvalError::DivisionByZero);
            }
            Ok(Z::Approx((a * c + b * d) / n, (b * c - a * d) / n))
        }
    }
}

fn conj(z: &Z) -> Z {
    match z {
        Z::Exact(a, b) => Z::Exact(a.clone(), -b),
        Z::Approx(a, b) => Z::Approx(*a, -b),
    }
}

/// The exact square root of a non-negative rational, if it has one.
fn rational_sqrt(x: &BigRational) -> Option<BigRational> {
    if x.is_negative() {
        return None;
    }
    let (n, d) = (x.numer().sqrt(), x.denom().sqrt());
    (&n * &n == *x.numer() && &d * &d == *x.denom()).then(|| BigRational::new(n, d))
}

/// `|z|` exactly when it is rational.
fn modulus_exact(a: &BigRational, b: &BigRational) -> Option<BigRational> {
    rational_sqrt(&(a * a + b * b))
}

fn pow_int(base: &Z, n: i64) -> Result<Z, EvalError> {
    let mut result = Z::exact(1, 0);
    let mut square = base.clone();
    let mut k = n.unsigned_abs();
    while k > 0 {
        if k & 1 == 1 {
            result = mul(&result, &square);
        }
        k >>= 1;
        if k > 0 {
            square = mul(&square, &square);
        }
    }
    if n < 0 {
        div(&Z::exact(1, 0), &result)
    } else {
        Ok(result)
    }
}

// ----- floating-point complex functions (also the independent check) ----------------------

#[derive(Clone, Copy, Debug)]
struct Cx(f64, f64);

impl Cx {
    fn add(self, o: Cx) -> Cx {
        Cx(self.0 + o.0, self.1 + o.1)
    }
    fn sub(self, o: Cx) -> Cx {
        Cx(self.0 - o.0, self.1 - o.1)
    }
    fn mul(self, o: Cx) -> Cx {
        Cx(self.0 * o.0 - self.1 * o.1, self.0 * o.1 + self.1 * o.0)
    }
    fn div(self, o: Cx) -> Cx {
        let n = o.0 * o.0 + o.1 * o.1;
        Cx(
            (self.0 * o.0 + self.1 * o.1) / n,
            (self.1 * o.0 - self.0 * o.1) / n,
        )
    }
    fn abs(self) -> f64 {
        self.0.hypot(self.1)
    }
    fn arg(self) -> f64 {
        self.1.atan2(self.0)
    }
    fn exp(self) -> Cx {
        let r = self.0.exp();
        Cx(r * self.1.cos(), r * self.1.sin())
    }
    fn ln(self) -> Cx {
        Cx(self.abs().ln(), self.arg())
    }
    fn sqrt(self) -> Cx {
        let r = self.abs().sqrt();
        let half = self.arg() / 2.0;
        Cx(r * half.cos(), r * half.sin())
    }
    fn pow(self, w: Cx) -> Cx {
        if self.0 == 0.0 && self.1 == 0.0 {
            return Cx(0.0, 0.0);
        }
        self.ln().mul(w).exp()
    }
    fn sin(self) -> Cx {
        Cx(self.0.sin() * self.1.cosh(), self.0.cos() * self.1.sinh())
    }
    fn cos(self) -> Cx {
        Cx(self.0.cos() * self.1.cosh(), -self.0.sin() * self.1.sinh())
    }
}

/// Evaluates the original expression in floating point, independently of the exact steps.
fn float_eval(e: &Expr, angle: Angle) -> Option<Cx> {
    let to_radians = |x: f64| {
        if angle == Angle::Degrees {
            x.to_radians()
        } else {
            x
        }
    };
    Some(match e {
        Expr::Num(n) => Cx(ratio_to_f64(n), 0.0),
        Expr::Approx(f) => Cx(*f, 0.0),
        Expr::Ident(n) => match n.as_str() {
            "i" => Cx(0.0, 1.0),
            "pi" => Cx(std::f64::consts::PI, 0.0),
            "e" => Cx(std::f64::consts::E, 0.0),
            _ => return None,
        },
        Expr::Group(inner) => float_eval(inner, angle)?,
        Expr::Neg(inner) => {
            let v = float_eval(inner, angle)?;
            Cx(-v.0, -v.1)
        }
        Expr::Binary { op, lhs, rhs } => {
            let (l, r) = (float_eval(lhs, angle)?, float_eval(rhs, angle)?);
            match op {
                BinOp::Add => l.add(r),
                BinOp::Sub => l.sub(r),
                BinOp::Mul => l.mul(r),
                BinOp::Div => l.div(r),
                BinOp::Pow => {
                    // A whole-number exponent is repeated multiplication, exact in floating point
                    // up to rounding, which avoids the noise of exp(w ln z).
                    if r.1 == 0.0 && r.0.fract() == 0.0 && r.0.abs() <= 64.0 {
                        let mut out = Cx(1.0, 0.0);
                        for _ in 0..(r.0.abs() as u32) {
                            out = out.mul(l);
                        }
                        if r.0 < 0.0 {
                            Cx(1.0, 0.0).div(out)
                        } else {
                            out
                        }
                    } else {
                        l.pow(r)
                    }
                }
            }
        }
        Expr::Call { name, args } => {
            let a = float_eval(args.first()?, angle)?;
            match name.as_str() {
                "sqrt" => a.sqrt(),
                "abs" => Cx(a.abs(), 0.0),
                "conj" => Cx(a.0, -a.1),
                "re" => Cx(a.0, 0.0),
                "im" => Cx(a.1, 0.0),
                "arg" => Cx(
                    if angle == Angle::Degrees {
                        a.arg().to_degrees()
                    } else {
                        a.arg()
                    },
                    0.0,
                ),
                "exp" => a.exp(),
                "ln" => a.ln(),
                "sin" => Cx(to_radians(a.0), a.1).sin(),
                "cos" => Cx(to_radians(a.0), a.1).cos(),
                _ => return None,
            }
        }
        _ => return None,
    })
}

// ----- the step-by-step reducer ------------------------------------------------------------

struct Reducer {
    angle: Angle,
    fractions: bool,
}

type Step1 = (Expr, String);

/// A freshly reduced value placed back into an operation: a sum needs parentheses inside a
/// product, quotient, power or the right side of a subtraction.
fn operand(e: Expr, op: BinOp, right: bool) -> Expr {
    let sum = matches!(
        e,
        Expr::Binary {
            op: BinOp::Add | BinOp::Sub,
            ..
        }
    );
    let product = matches!(e, Expr::Binary { op: BinOp::Mul, .. });
    let needs = match op {
        BinOp::Mul | BinOp::Div => sum,
        BinOp::Sub => sum && right,
        BinOp::Pow => sum || product,
        BinOp::Add => false,
    };
    if needs { Expr::group(e) } else { e }
}

impl Reducer {
    fn text(&self, z: &Z) -> String {
        expr_text(&to_expr(z), self.fractions)
    }

    /// A number with parentheses when it is negative or a fraction.
    fn q(&self, x: &BigRational) -> String {
        let t = rational_text(x, self.fractions);
        if x.is_negative() || t.contains('/') {
            format!("({t})")
        } else {
            t
        }
    }

    fn float(&self, x: f64) -> String {
        format_float(x, 10, crate::config::Notation::Standard)
    }

    /// Replaces numbers that are only noise (such as 1.2e-16 beside 1) by zero.
    fn tidy(&self, a: f64, b: f64) -> (f64, f64) {
        let scale = a.abs().max(b.abs());
        let clean = |x: f64| {
            if x.abs() < 1e-12 * scale.max(1.0) {
                0.0
            } else {
                x
            }
        };
        (clean(a), clean(b))
    }

    fn approx_result(&self, a: f64, b: f64) -> Result<Z, EvalError> {
        if !a.is_finite() || !b.is_finite() {
            return Err(EvalError::Domain(
                "the result is not a finite number".into(),
            ));
        }
        let (a, b) = self.tidy(a, b);
        Ok(Z::Approx(a, b))
    }

    fn reduce(&self, e: &Expr) -> Result<Option<Step1>, EvalError> {
        if value_of(e).is_some() {
            return Ok(None);
        }
        match e {
            Expr::Ident(n) if n == "pi" => Ok(Some((
                Expr::Approx(std::f64::consts::PI),
                format!("π ≈ {}", self.float(std::f64::consts::PI)),
            ))),
            Expr::Ident(n) if n == "e" => Ok(Some((
                Expr::Approx(std::f64::consts::E),
                format!("e ≈ {}", self.float(std::f64::consts::E)),
            ))),
            Expr::Ident(n) => Err(EvalError::Unsupported(format!(
                "complex numbers cannot be combined with the unknown `{n}` yet"
            ))),
            Expr::Group(inner) => Ok(self
                .reduce(inner)?
                .map(|(next, note)| (Expr::group(next), note))),
            Expr::Neg(inner) => match value_of(inner) {
                Some(z) => {
                    let result = neg(&z);
                    Ok(Some((
                        to_expr(&result),
                        format!("−({}) = {}", self.text(&z), self.text(&result)),
                    )))
                }
                None => Ok(self
                    .reduce(inner)?
                    .map(|(next, note)| (Expr::Neg(Box::new(next)), note))),
            },
            Expr::Binary { op, lhs, rhs } => {
                // e^z is worked out directly, not as an approximate e to a complex power.
                if *op == BinOp::Pow && matches!(&**lhs, Expr::Ident(n) if n == "e") {
                    return match value_of(rhs) {
                        Some(z) => self.call("exp", &[z]).map(Some),
                        None => Ok(self.reduce(rhs)?.map(|(next, note)| {
                            (
                                Expr::binary(*op, (**lhs).clone(), operand(next, *op, true)),
                                note,
                            )
                        })),
                    };
                }
                let Some(l) = value_of(lhs) else {
                    return Ok(self.reduce(lhs)?.map(|(next, note)| {
                        (
                            Expr::binary(*op, operand(next, *op, false), (**rhs).clone()),
                            note,
                        )
                    }));
                };
                let Some(r) = value_of(rhs) else {
                    return Ok(self.reduce(rhs)?.map(|(next, note)| {
                        (
                            Expr::binary(*op, (**lhs).clone(), operand(next, *op, true)),
                            note,
                        )
                    }));
                };
                self.binary(*op, &l, &r).map(Some)
            }
            Expr::Call { name, args } => {
                for (i, arg) in args.iter().enumerate() {
                    if value_of(arg).is_none() {
                        return Ok(self.reduce(arg)?.map(|(next, note)| {
                            let mut new_args = args.clone();
                            new_args[i] = next;
                            (
                                Expr::Call {
                                    name: name.clone(),
                                    args: new_args,
                                },
                                note,
                            )
                        }));
                    }
                }
                let values: Vec<Z> = args.iter().filter_map(value_of).collect();
                self.call(name, &values).map(Some)
            }
            other => Err(EvalError::Unsupported(format!(
                "`{}` is not supported with complex numbers",
                expr_text(other, self.fractions)
            ))),
        }
    }

    fn binary(&self, op: BinOp, x: &Z, y: &Z) -> Result<Step1, EvalError> {
        let (tx, ty) = (self.text(x), self.text(y));
        if let (Z::Exact(a, b), Z::Exact(c, d)) = (x, y) {
            let q = |v: &BigRational| self.q(v);
            // Whole real numbers, or a real factor on one side, need no complex formula.
            let simple = |result: &Z, how: String| {
                (to_expr(result), format!("{how} = {}", self.text(result)))
            };
            match op {
                BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div
                    if b.is_zero() && d.is_zero() && !(op == BinOp::Div && c.is_zero()) =>
                {
                    let result = match op {
                        BinOp::Add => add(x, y),
                        BinOp::Sub => sub(x, y),
                        BinOp::Mul => mul(x, y),
                        _ => div(x, y)?,
                    };
                    let sign = match op {
                        BinOp::Add => "+",
                        BinOp::Sub => "−",
                        BinOp::Mul => "×",
                        _ => "÷",
                    };
                    return Ok(simple(&result, format!("{tx} {sign} {ty}")));
                }
                BinOp::Mul if b.is_zero() => {
                    let result = mul(x, y);
                    return Ok(simple(
                        &result,
                        format!(
                            "A real factor multiplies both parts: {tx} × ({ty}) = {a2} × {c2} + {a2} × {d2}i",
                            a2 = q(a),
                            c2 = q(c),
                            d2 = q(d)
                        ),
                    ));
                }
                BinOp::Mul if d.is_zero() => {
                    let result = mul(x, y);
                    return Ok(simple(
                        &result,
                        format!(
                            "A real factor multiplies both parts: ({tx}) × {ty} = {a2} × {c2} + {b2} × {c2}i",
                            a2 = q(a),
                            b2 = q(b),
                            c2 = q(c)
                        ),
                    ));
                }
                BinOp::Div if d.is_zero() && !c.is_zero() => {
                    let result = div(x, y)?;
                    return Ok(simple(
                        &result,
                        format!(
                            "Divide both parts by the real divisor: ({tx}) ÷ {ty} = {a2} ÷ {c2} + ({b2} ÷ {c2})i",
                            a2 = q(a),
                            b2 = q(b),
                            c2 = q(c)
                        ),
                    ));
                }
                _ => {}
            }
            return Ok(match op {
                BinOp::Add | BinOp::Sub => {
                    let sign = if op == BinOp::Add { "+" } else { "−" };
                    let result = if op == BinOp::Add {
                        add(x, y)
                    } else {
                        sub(x, y)
                    };
                    (
                        to_expr(&result),
                        format!(
                            "Add or subtract the real parts and the imaginary parts separately: ({tx}) {sign} ({ty}) = ({} {sign} {}) + ({} {sign} {})i = {}",
                            q(a),
                            q(c),
                            q(b),
                            q(d),
                            self.text(&result)
                        ),
                    )
                }
                BinOp::Mul => {
                    let result = mul(x, y);
                    (
                        to_expr(&result),
                        format!(
                            "(a + bi)(c + di) = (ac − bd) + (ad + bc)i: ({tx}) × ({ty}) = ({a2} × {c2} − {b2} × {d2}) + ({a2} × {d2} + {b2} × {c2})i = {}",
                            self.text(&result),
                            a2 = q(a),
                            b2 = q(b),
                            c2 = q(c),
                            d2 = q(d)
                        ),
                    )
                }
                BinOp::Div => {
                    let result = div(x, y)?;
                    let n = c * c + d * d;
                    (
                        to_expr(&result),
                        format!(
                            "Multiply top and bottom by the conjugate of the divisor: ({tx}) ÷ ({ty}) = (({a2} × {c2} + {b2} × {d2}) + ({b2} × {c2} − {a2} × {d2})i) ÷ ({c2}² + {d2}²) with {c2}² + {d2}² = {} = {}",
                            rational_text(&n, self.fractions),
                            self.text(&result),
                            a2 = q(a),
                            b2 = q(b),
                            c2 = q(c),
                            d2 = q(d)
                        ),
                    )
                }
                BinOp::Pow => return self.power(x, y),
            });
        }
        // At least one side is approximate.
        let (n, text) = match op {
            BinOp::Add => (add(x, y), "+"),
            BinOp::Sub => (sub(x, y), "−"),
            BinOp::Mul => (mul(x, y), "×"),
            BinOp::Div => (div(x, y)?, "÷"),
            BinOp::Pow => return self.power(x, y),
        };
        let (re, im) = n.parts();
        let result = self.approx_result(re, im)?;
        Ok((
            to_expr(&result),
            format!(
                "({tx}) {text} ({ty}) = {} (floating point)",
                self.text(&result)
            ),
        ))
    }

    fn power(&self, x: &Z, y: &Z) -> Result<Step1, EvalError> {
        let (tx, ty) = (self.text(x), self.text(y));
        // Whole-number exponents are exact repeated multiplication.
        if let (Z::Exact(a, b), Z::Exact(n, zero)) = (x, y)
            && zero.is_zero()
            && n.is_integer()
            && let Some(k) = n.to_integer().to_i64()
            && k.abs() <= MAX_EXPONENT
        {
            if a.is_zero() && b.is_zero() && k <= 0 {
                return Err(if k == 0 {
                    EvalError::ZeroToZero
                } else {
                    EvalError::ZeroToNegative
                });
            }
            let result = pow_int(x, k)?;
            let how = if a.is_zero() && b.is_one() {
                format!(
                    "i has the cycle i, −1, −i, 1 (period 4), so i^{k} = i^({k} mod 4) = {}",
                    self.text(&result)
                )
            } else {
                format!(
                    "Multiply ({tx}) by itself {} time(s) (repeated squaring){} = {}",
                    k.abs() - 1,
                    if k < 0 {
                        ", then take the reciprocal"
                    } else {
                        ""
                    },
                    self.text(&result)
                )
            };
            return Ok((to_expr(&result), format!("({tx})^{k}: {how}")));
        }
        let (a, b) = x.parts();
        let (c, d) = y.parts();
        let base = Cx(a, b);
        let exponent = Cx(c, d);
        if a == 0.0 && b == 0.0 {
            return Err(EvalError::Domain(
                "zero raised to a non-integer or complex power is not defined here".into(),
            ));
        }
        let r = base.pow(exponent);
        let result = self.approx_result(r.0, r.1)?;
        Ok((
            to_expr(&result),
            format!(
                "z^w = e^(w ln z) with the principal logarithm: ({tx})^({ty}) = {} (floating point)",
                self.text(&result)
            ),
        ))
    }

    fn call(&self, name: &str, args: &[Z]) -> Result<Step1, EvalError> {
        let want = |n: usize| -> Result<(), EvalError> {
            if args.len() == n {
                Ok(())
            } else {
                Err(EvalError::Invalid(format!(
                    "{name} expects {n} argument(s), got {}",
                    args.len()
                )))
            }
        };
        want(1)?;
        let z = &args[0];
        let tz = self.text(z);
        let wrap = |result: Z, how: String| Ok((to_expr(&result), format!("{name}({tz}): {how}")));
        match name {
            "conj" => {
                let result = conj(z);
                wrap(
                    result.clone(),
                    format!(
                        "change the sign of the imaginary part: {}",
                        self.text(&result)
                    ),
                )
            }
            "re" | "im" => {
                let (re, im) = match z {
                    Z::Exact(a, b) => (
                        Z::Exact(a.clone(), BigRational::zero()),
                        Z::Exact(b.clone(), BigRational::zero()),
                    ),
                    Z::Approx(a, b) => (Z::Approx(*a, 0.0), Z::Approx(*b, 0.0)),
                };
                let result = if name == "re" { re } else { im };
                wrap(
                    result.clone(),
                    format!(
                        "the {} part is {}",
                        if name == "re" { "real" } else { "imaginary" },
                        self.text(&result)
                    ),
                )
            }
            "abs" => {
                if let Z::Exact(a, b) = z {
                    if let Some(r) = modulus_exact(a, b) {
                        return wrap(
                            Z::Exact(r.clone(), BigRational::zero()),
                            format!(
                                "|a + bi| = √(a² + b²) = √({} + {}) = {}",
                                rational_text(&(a * a), self.fractions),
                                rational_text(&(b * b), self.fractions),
                                rational_text(&r, self.fractions)
                            ),
                        );
                    }
                    // Keep the exact form √(a² + b²) visible, then approximate.
                    let (af, bf) = z.parts();
                    let r = af.hypot(bf);
                    return wrap(
                        Z::Approx(r, 0.0),
                        format!(
                            "|a + bi| = √(a² + b²) = √{} ≈ {} (not a perfect square, so floating point)",
                            rational_text(&(a * a + b * b), self.fractions),
                            self.float(r)
                        ),
                    );
                }
                let (a, b) = z.parts();
                wrap(
                    Z::Approx(a.hypot(b), 0.0),
                    format!("√(a² + b²) = {}", self.float(a.hypot(b))),
                )
            }
            "arg" => {
                let (a, b) = z.parts();
                if a == 0.0 && b == 0.0 {
                    return Err(EvalError::Domain("the argument of 0 is undefined".into()));
                }
                let angle = b.atan2(a);
                let (value, unit) = if self.angle == Angle::Degrees {
                    (angle.to_degrees(), "degrees")
                } else {
                    (angle, "radians")
                };
                let result = self.approx_result(value, 0.0)?;
                wrap(
                    result.clone(),
                    format!(
                        "the angle of the point (a, b) from the positive real axis, atan2(b, a), in {unit} = {}",
                        self.text(&result)
                    ),
                )
            }
            "sqrt" => {
                if let Z::Exact(a, b) = z {
                    // sqrt(a + bi) = x + yi with x² = (|z| + a)/2, y² = (|z| − a)/2, sign(y) = sign(b)
                    if let Some(r) = modulus_exact(a, b) {
                        let two = BigRational::from_integer(2.into());
                        if let (Some(x), Some(y)) = (
                            rational_sqrt(&((&r + a) / &two)),
                            rational_sqrt(&((&r - a) / &two)),
                        ) {
                            let y = if b.is_negative() { -y } else { y };
                            let result = Z::Exact(x, y);
                            return wrap(
                                result.clone(),
                                format!(
                                    "the principal square root: {} (check: its square is {tz})",
                                    self.text(&result)
                                ),
                            );
                        }
                    }
                }
                let (a, b) = z.parts();
                let r = Cx(a, b).sqrt();
                let result = self.approx_result(r.0, r.1)?;
                wrap(
                    result.clone(),
                    format!(
                        "the principal square root, not a nice number: {} (floating point)",
                        self.text(&result)
                    ),
                )
            }
            "exp" | "ln" | "sin" | "cos" => {
                let (a, b) = z.parts();
                let cx = Cx(a, b);
                let r = match name {
                    "exp" => cx.exp(),
                    "ln" => {
                        if a == 0.0 && b == 0.0 {
                            return Err(EvalError::Domain("ln(0) is undefined".into()));
                        }
                        cx.ln()
                    }
                    "sin" | "cos" => {
                        let real = if self.angle == Angle::Degrees && b == 0.0 {
                            a.to_radians()
                        } else {
                            a
                        };
                        let arg = Cx(real, b);
                        if name == "sin" { arg.sin() } else { arg.cos() }
                    }
                    _ => unreachable!(),
                };
                let result = self.approx_result(r.0, r.1)?;
                let how = match name {
                    "exp" => "e^(a + bi) = e^a (cos b + i sin b)",
                    "ln" => "ln z = ln|z| + i arg z (principal value)",
                    "sin" => "sin(a + bi) = sin a cosh b + i cos a sinh b",
                    _ => "cos(a + bi) = cos a cosh b − i sin a sinh b",
                };
                wrap(
                    result.clone(),
                    format!("{how} = {} (floating point)", self.text(&result)),
                )
            }
            other => Err(EvalError::Unsupported(format!(
                "`{other}` is not supported with complex numbers"
            ))),
        }
    }
}

/// Whether `expr` has to be worked out with complex numbers: it uses the imaginary unit `i`
/// (when `i` is not a stored value) or a function only complex numbers have.
pub fn is_complex(expr: &Expr, defined: &dyn Fn(&str) -> bool) -> bool {
    expr.any(|e| match e {
        Expr::Ident(n) => n == "i" && !defined("i"),
        Expr::Call { name, .. } => matches!(name.as_str(), "conj" | "re" | "im" | "arg"),
        _ => false,
    })
}

/// Works out `expr` step by step.
pub fn evaluate(expr: &Expr, angle: Angle, fractions: bool) -> Result<Solution, EvalError> {
    let reducer = Reducer { angle, fractions };
    let mut steps: Vec<Step> = Vec::new();
    let mut current = expr.clone();
    for _ in 0..10_000 {
        match reducer.reduce(&current)? {
            Some((next, note)) => {
                steps.push(Step::note(Item::Expr(next.clone()), note));
                current = next;
            }
            None => break,
        }
    }
    let value = value_of(&current).ok_or_else(|| {
        EvalError::Unsupported("this expression could not be reduced to a complex number".into())
    })?;

    // The answer. A real result is shown like any real answer.
    let (answer, polar) = if value.is_real() {
        let v = match &value {
            Z::Exact(a, _) => Value::exact(a.clone()),
            Z::Approx(a, _) => Value::approx(*a),
        };
        (Answer::Value(v), None)
    } else {
        let (a, b) = value.parts();
        let modulus = a.hypot(b);
        let mut theta = b.atan2(a);
        let unit = if angle == Angle::Degrees {
            theta = theta.to_degrees();
            "°"
        } else {
            " rad"
        };
        let exact_modulus = match &value {
            Z::Exact(re, im) => modulus_exact(re, im).map(|r| rational_text(&r, fractions)),
            Z::Approx(..) => None,
        };
        (
            Answer::Items(vec![Item::Expr(to_expr(&value))]),
            Some(format!(
                "Polar form: modulus {}, argument {}{unit}",
                exact_modulus.unwrap_or_else(|| format_float(
                    modulus,
                    10,
                    crate::config::Notation::Standard
                )),
                format_float(theta, 10, crate::config::Notation::Standard)
            )),
        )
    };

    // Independent check: the original expression in floating point.
    let verification = match float_eval(expr, angle) {
        None => {
            Verification::Unverified("no independent check was possible for this expression".into())
        }
        Some(Cx(re, im)) => {
            let (a, b) = value.parts();
            let close = |x: f64, y: f64| (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs()));
            if !(close(re, a) && close(im, b)) {
                Verification::Failed(format!(
                    "the independent floating-point evaluation gives {} + {}i",
                    format_float(re, 10, crate::config::Notation::Standard),
                    format_float(im, 10, crate::config::Notation::Standard)
                ))
            } else if matches!(value, Z::Exact(..)) {
                Verification::Verified(
                    "independent floating-point complex evaluation of the original expression agrees".into(),
                )
            } else {
                Verification::ApproximatelyChecked(
                    "independent floating-point complex evaluation of the original expression agrees".into(),
                )
            }
        }
    };

    let mut notices = Vec::new();
    if let Some(p) = polar {
        notices.push(p);
    }
    if matches!(value, Z::Approx(..)) {
        notices.push("The result is an approximation (64-bit floating point); tiny rounding errors are shown as 0.".into());
    }
    Ok(Solution {
        layout: Layout::Steps,
        title: Some("Complex number".into()),
        input: Item::Expr(expr.clone()),
        fractions,
        steps,
        answer,
        verification,
        notices,
        evidence: Vec::new(),
    })
}
