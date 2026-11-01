//! Structured results: working steps, answer and verification status.

use num_bigint::BigInt;
use num_rational::BigRational;

use crate::expr::{BinOp, Expr};
use crate::units::Unit;
use crate::value::Value;

/// Something displayed on a working line.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Expr(Expr),
    Equation(Expr, Expr),
    Matrix(Vec<Vec<Expr>>),
    Text(String),
    /// A label in front of another item, such as `A = ` before a matrix.
    Labeled(String, Box<Item>),
    /// A numeric approximation, written `label ≈ value unit`.
    Approx {
        label: Option<String>,
        value: f64,
        unit: Option<Unit>,
    },
}

/// One operation actually performed. Verification re-checks these records, so
/// they are the source of truth for the displayed working.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Binary {
        op: BinOp,
        lhs: Value,
        rhs: Value,
        result: Value,
    },
    Neg {
        value: Value,
        result: Value,
    },
    /// `p%` becomes `p / 100`.
    Percent {
        value: Value,
        result: Value,
    },
    /// Auto only: `base ± p%` is read as `base ± (p% of base)`.
    PercentAdjust {
        base: Value,
        percent: Value,
        add: bool,
        delta: Value,
        result: Value,
    },
    Function {
        name: String,
        args: Vec<Value>,
        result: Value,
        why: Option<&'static str>,
    },
    /// An irrational atom replaced by a floating-point value.
    Approximate {
        atom: Expr,
        value: f64,
    },
    /// `a : b` reduced to lowest terms by multiplying both by `factor`.
    Ratio {
        a: BigRational,
        b: BigRational,
        factor: BigRational,
    },
    Convert {
        from: Value,
        to: Value,
    },
    /// Parentheses around a single value are dropped.
    Unwrap,
    /// A described step performed by a Solver engine.
    Note(String),
    /// An unnumbered heading such as "Formula" or "Givens".
    Section(String),
}

/// An item after one operation, with the operation that produced it.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub item: Item,
    pub op: Op,
}

impl Step {
    pub fn expr(expr: Expr, op: Op) -> Self {
        Step {
            item: Item::Expr(expr),
            op,
        }
    }

    pub fn note(item: Item, text: impl Into<String>) -> Self {
        Step {
            item,
            op: Op::Note(text.into()),
        }
    }

    pub fn section(title: impl Into<String>, item: Item) -> Self {
        Step {
            item,
            op: Op::Section(title.into()),
        }
    }
}

/// How working is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// `= expr    note` rows, for arithmetic.
    Compact,
    /// Numbered steps with the note above the expression.
    Steps,
}

/// Outcome of independently checking a result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verification {
    /// Exactly re-checked by an independent method.
    Verified(String),
    /// Agreement within numerical tolerance only.
    ApproximatelyChecked(String),
    /// No independent check was possible.
    Unverified(String),
    /// A check disagreed with the result.
    Failed(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    Value(Value),
    /// An exact expression (such as `12 + 2π`) and its approximation.
    Symbolic {
        exact: Expr,
        approx: f64,
    },
    Ratio(BigInt, BigInt),
    /// Result lines of a Solver discipline (equations, matrices, text...).
    Items(Vec<Item>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Solution {
    pub layout: Layout,
    /// Short description of the task, such as "Solve for x".
    pub title: Option<String>,
    pub input: Item,
    /// Show non-integer exact numbers as fractions (`3/4`) rather than decimals.
    pub fractions: bool,
    pub steps: Vec<Step>,
    pub answer: Answer,
    pub verification: Verification,
    /// Extra remarks shown after the answer.
    pub notices: Vec<String>,
    /// Worked substitution lines shown under the verification (`[ok]` becomes a check mark).
    pub evidence: Vec<String>,
}

impl Solution {
    /// The answer as an exact plain number, if it is one.
    pub fn rational_answer(&self) -> Option<&BigRational> {
        match &self.answer {
            Answer::Value(v) => v.as_rational(),
            _ => None,
        }
    }
}
