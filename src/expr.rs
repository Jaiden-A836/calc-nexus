//! Expression syntax tree.

use num_rational::BigRational;

use crate::units::Unit;
use crate::value::{Scalar, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

/// A parsed expression. `Group` preserves the user's parentheses so displayed
/// working matches what was typed.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Num(BigRational),
    /// A floating-point number, produced only by approximation steps.
    Approx(f64),
    /// A literal quantity such as `5 km`.
    Qty(Scalar, Unit),
    Ident(String),
    Call {
        name: String,
        args: Vec<Expr>,
    },
    Neg(Box<Expr>),
    Percent(Box<Expr>),
    Factorial(Box<Expr>),
    Group(Box<Expr>),
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
    /// `a : b`
    Ratio(Box<Expr>, Box<Expr>),
    /// `a = b`
    Eq(Box<Expr>, Box<Expr>),
    /// `a < b`, `a <= b`, `a > b`, `a >= b`
    Ineq(Box<Expr>, Rel, Box<Expr>),
    /// `expr to unit`
    Convert(Box<Expr>, Unit),
    Vector(Vec<Expr>),
    Matrix(Vec<Vec<Expr>>),
    /// A derivative still to be worked out: d/d(var) of the body.
    Deriv(Box<Expr>, String),
    /// An antiderivative still to be worked out.
    Integral(Box<Expr>, String),
}

/// The relation of an inequality.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rel {
    Lt,
    Le,
    Gt,
    Ge,
}

impl Rel {
    pub fn symbol(self) -> &'static str {
        match self {
            Rel::Lt => "<",
            Rel::Le => "<=",
            Rel::Gt => ">",
            Rel::Ge => ">=",
        }
    }

    /// The relation after both sides are swapped or multiplied by a negative number.
    pub fn flipped(self) -> Rel {
        match self {
            Rel::Lt => Rel::Gt,
            Rel::Le => Rel::Ge,
            Rel::Gt => Rel::Lt,
            Rel::Ge => Rel::Le,
        }
    }

    pub fn is_strict(self) -> bool {
        matches!(self, Rel::Lt | Rel::Gt)
    }

    /// Whether `a rel b` holds.
    pub fn holds(self, a: f64, b: f64) -> bool {
        match self {
            Rel::Lt => a < b,
            Rel::Le => a <= b,
            Rel::Gt => a > b,
            Rel::Ge => a >= b,
        }
    }
}

impl Expr {
    pub fn binary(op: BinOp, lhs: Expr, rhs: Expr) -> Expr {
        Expr::Binary {
            op,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
        }
    }

    pub fn int(n: i64) -> Expr {
        Expr::Num(BigRational::from_integer(n.into()))
    }

    pub fn ratio(n: i64, d: i64) -> Expr {
        Expr::Num(BigRational::new(n.into(), d.into()))
    }

    pub fn var(name: &str) -> Expr {
        Expr::Ident(name.to_string())
    }

    pub fn call(name: &str, args: Vec<Expr>) -> Expr {
        Expr::Call {
            name: name.to_string(),
            args,
        }
    }

    pub fn plus(a: Expr, b: Expr) -> Expr {
        Expr::binary(BinOp::Add, a, b)
    }

    pub fn minus(a: Expr, b: Expr) -> Expr {
        Expr::binary(BinOp::Sub, a, b)
    }

    pub fn times(a: Expr, b: Expr) -> Expr {
        Expr::binary(BinOp::Mul, a, b)
    }

    pub fn over(a: Expr, b: Expr) -> Expr {
        Expr::binary(BinOp::Div, a, b)
    }

    pub fn power(a: Expr, b: Expr) -> Expr {
        Expr::binary(BinOp::Pow, a, b)
    }

    pub fn negated(a: Expr) -> Expr {
        Expr::Neg(Box::new(a))
    }

    pub fn group(a: Expr) -> Expr {
        Expr::Group(Box::new(a))
    }

    pub fn as_num(&self) -> Option<&BigRational> {
        match self {
            Expr::Num(n) => Some(n),
            _ => None,
        }
    }

    /// The numeric or quantity value of a literal node.
    pub fn as_value(&self) -> Option<Value> {
        match self {
            Expr::Num(n) => Some(Value::exact(n.clone())),
            Expr::Approx(f) => Some(Value::approx(*f)),
            Expr::Qty(s, u) => Some(Value {
                scalar: s.clone(),
                unit: Some(u.clone()),
            }),
            _ => None,
        }
    }

    pub fn from_value(v: &Value) -> Expr {
        match (&v.scalar, &v.unit) {
            (Scalar::Exact(r), None) => Expr::Num(r.clone()),
            (Scalar::Approx(f), None) => Expr::Approx(*f),
            (s, Some(u)) => Expr::Qty(s.clone(), u.clone()),
        }
    }

    pub fn is_value(&self) -> bool {
        matches!(self, Expr::Num(_) | Expr::Approx(_) | Expr::Qty(..))
    }

    /// Names of every identifier or function used, in source order.
    pub fn names(&self) -> Vec<&str> {
        let mut out = Vec::new();
        self.walk(&mut |e| match e {
            Expr::Ident(n) | Expr::Call { name: n, .. } => out.push(n.as_str()),
            _ => {}
        });
        out
    }

    /// Variable names (identifiers that are not function names), deduplicated.
    pub fn variables(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        self.walk(&mut |e| {
            if let Expr::Ident(n) = e
                && !crate::mode::is_constant(n)
                && !out.contains(n)
            {
                out.push(n.clone());
            }
        });
        out.sort();
        out
    }

    pub fn contains_var(&self, var: &str) -> bool {
        let mut found = false;
        self.walk(&mut |e| {
            if matches!(e, Expr::Ident(n) if n == var) {
                found = true;
            }
        });
        found
    }

    /// Visits every node, parents before children.
    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a Expr)) {
        f(self);
        match self {
            Expr::Num(_) | Expr::Approx(_) | Expr::Qty(..) | Expr::Ident(_) => {}
            Expr::Call { args, .. } | Expr::Vector(args) => args.iter().for_each(|a| a.walk(f)),
            Expr::Neg(e)
            | Expr::Percent(e)
            | Expr::Factorial(e)
            | Expr::Group(e)
            | Expr::Convert(e, _)
            | Expr::Deriv(e, _)
            | Expr::Integral(e, _) => e.walk(f),
            Expr::Binary { lhs, rhs, .. }
            | Expr::Ratio(lhs, rhs)
            | Expr::Eq(lhs, rhs)
            | Expr::Ineq(lhs, _, rhs) => {
                lhs.walk(f);
                rhs.walk(f);
            }
            Expr::Matrix(rows) => rows.iter().flatten().for_each(|a| a.walk(f)),
        }
    }

    pub fn any(&self, pred: impl Fn(&Expr) -> bool) -> bool {
        let mut hit = false;
        self.walk(&mut |e| hit |= pred(e));
        hit
    }

    /// Replaces every occurrence of variable `var` with `with`.
    pub fn substitute(&self, var: &str, with: &Expr) -> Expr {
        let s = |e: &Expr| Box::new(e.substitute(var, with));
        match self {
            Expr::Ident(n) if n == var => with.clone(),
            Expr::Num(_) | Expr::Approx(_) | Expr::Qty(..) | Expr::Ident(_) => self.clone(),
            Expr::Call { name, args } => Expr::Call {
                name: name.clone(),
                args: args.iter().map(|a| a.substitute(var, with)).collect(),
            },
            Expr::Vector(args) => {
                Expr::Vector(args.iter().map(|a| a.substitute(var, with)).collect())
            }
            Expr::Matrix(rows) => Expr::Matrix(
                rows.iter()
                    .map(|r| r.iter().map(|a| a.substitute(var, with)).collect())
                    .collect(),
            ),
            Expr::Neg(e) => Expr::Neg(s(e)),
            Expr::Percent(e) => Expr::Percent(s(e)),
            Expr::Factorial(e) => Expr::Factorial(s(e)),
            Expr::Group(e) => Expr::Group(s(e)),
            Expr::Convert(e, u) => Expr::Convert(s(e), u.clone()),
            Expr::Deriv(e, v) => Expr::Deriv(s(e), v.clone()),
            Expr::Integral(e, v) => Expr::Integral(s(e), v.clone()),
            Expr::Binary { op, lhs, rhs } => Expr::Binary {
                op: *op,
                lhs: s(lhs),
                rhs: s(rhs),
            },
            Expr::Ratio(a, b) => Expr::Ratio(s(a), s(b)),
            Expr::Eq(a, b) => Expr::Eq(s(a), s(b)),
            Expr::Ineq(a, rel, b) => Expr::Ineq(s(a), *rel, s(b)),
        }
    }

    /// Rewrites function calls bottom-up: `f` may return a replacement for a call.
    pub fn map_calls(&self, f: &dyn Fn(&str, &[Expr]) -> Option<Expr>) -> Expr {
        let s = |e: &Expr| Box::new(e.map_calls(f));
        match self {
            Expr::Num(_) | Expr::Approx(_) | Expr::Qty(..) | Expr::Ident(_) => self.clone(),
            Expr::Call { name, args } => {
                let args: Vec<Expr> = args.iter().map(|a| a.map_calls(f)).collect();
                f(name, &args).unwrap_or(Expr::Call {
                    name: name.clone(),
                    args,
                })
            }
            Expr::Vector(args) => Expr::Vector(args.iter().map(|a| a.map_calls(f)).collect()),
            Expr::Matrix(rows) => Expr::Matrix(
                rows.iter()
                    .map(|r| r.iter().map(|a| a.map_calls(f)).collect())
                    .collect(),
            ),
            Expr::Neg(e) => Expr::Neg(s(e)),
            Expr::Percent(e) => Expr::Percent(s(e)),
            Expr::Factorial(e) => Expr::Factorial(s(e)),
            Expr::Group(e) => Expr::Group(s(e)),
            Expr::Convert(e, u) => Expr::Convert(s(e), u.clone()),
            Expr::Deriv(e, v) => Expr::Deriv(s(e), v.clone()),
            Expr::Integral(e, v) => Expr::Integral(s(e), v.clone()),
            Expr::Binary { op, lhs, rhs } => Expr::Binary {
                op: *op,
                lhs: s(lhs),
                rhs: s(rhs),
            },
            Expr::Ratio(a, b) => Expr::Ratio(s(a), s(b)),
            Expr::Eq(a, b) => Expr::Eq(s(a), s(b)),
            Expr::Ineq(a, rel, b) => Expr::Ineq(s(a), *rel, s(b)),
        }
    }

    /// Removes all `Group` nodes (used for structural comparison).
    pub fn strip_groups(&self) -> Expr {
        match self {
            Expr::Group(e) => e.strip_groups(),
            Expr::Neg(e) => Expr::Neg(Box::new(e.strip_groups())),
            Expr::Binary { op, lhs, rhs } => {
                Expr::binary(*op, lhs.strip_groups(), rhs.strip_groups())
            }
            Expr::Call { name, args } => Expr::Call {
                name: name.clone(),
                args: args.iter().map(Expr::strip_groups).collect(),
            },
            other => other.clone(),
        }
    }
}
