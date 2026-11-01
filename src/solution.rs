//! Structured results: working steps, answer and verification status.

use num_rational::BigRational;

use crate::expr::Expr;

/// One operation actually performed by the engine. Verification re-checks
/// these records, so they are the source of truth for the displayed working.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Add {
        lhs: BigRational,
        rhs: BigRational,
        result: BigRational,
    },
    Sub {
        lhs: BigRational,
        rhs: BigRational,
        result: BigRational,
    },
    Mul {
        lhs: BigRational,
        rhs: BigRational,
        result: BigRational,
    },
    Div {
        lhs: BigRational,
        rhs: BigRational,
        result: BigRational,
    },
    Pow {
        base: BigRational,
        exponent: i64,
        result: BigRational,
    },
    Neg {
        value: BigRational,
        result: BigRational,
    },
    /// `p%` becomes `p / 100`.
    Percent {
        value: BigRational,
        result: BigRational,
    },
    /// Auto only: `base ± p%` is read as `base ± (p% of base)`.
    PercentAdjust {
        base: BigRational,
        percent: BigRational,
        add: bool,
        delta: BigRational,
        result: BigRational,
    },
    /// Parentheses around a single value are dropped.
    Unwrap,
}

/// An expression after one operation, with the operation that produced it.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub expr: Expr,
    pub op: Op,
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
pub struct Solution {
    pub input: Expr,
    pub steps: Vec<Step>,
    pub answer: BigRational,
    pub verification: Verification,
}
