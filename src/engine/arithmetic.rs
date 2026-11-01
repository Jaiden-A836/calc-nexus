//! Exact rational arithmetic as a sequence of single-operation rewrites.
//!
//! The expression tree is reduced one operation at a time, leftmost and
//! innermost first. Tree shape already encodes operator precedence, so the
//! recorded steps are exactly the operations performed.

use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{ToPrimitive, Zero};

use crate::error::EvalError;
use crate::expr::{BinOp, Expr};
use crate::solution::{Op, Step};

/// Largest accepted exponent magnitude.
const MAX_EXPONENT: i64 = 10_000;
/// Cap on the size of an exact power result, in bits.
const MAX_RESULT_BITS: u64 = 1_000_000;

#[derive(Debug)]
pub struct Simplified {
    pub steps: Vec<Step>,
    pub answer: BigRational,
}

pub fn simplify(expr: &Expr, auto: bool) -> Result<Simplified, EvalError> {
    let mut steps = Vec::new();
    let mut current = expr.clone();
    loop {
        if let Expr::Num(answer) = current {
            return Ok(Simplified { steps, answer });
        }
        let (next, op) = reduce(&current, auto)?.expect("non-numeric expression is reducible");
        steps.push(Step {
            expr: next.clone(),
            op,
        });
        current = next;
    }
}

fn num(value: BigRational) -> Expr {
    Expr::Num(value)
}

/// Performs the next operation, or returns `None` if `expr` is already a value.
fn reduce(expr: &Expr, auto: bool) -> Result<Option<(Expr, Op)>, EvalError> {
    Ok(match expr {
        Expr::Num(_) => None,
        Expr::Ident(name) | Expr::Call { name, .. } => {
            return Err(EvalError::NotImplemented(name.clone()));
        }
        Expr::Group(inner) => match &**inner {
            Expr::Num(n) => Some((num(n.clone()), Op::Unwrap)),
            other => {
                let (next, op) = reduce(other, auto)?.expect("inner is reducible");
                let next = match next {
                    Expr::Num(n) => num(n),
                    other => Expr::Group(Box::new(other)),
                };
                Some((next, op))
            }
        },
        Expr::Neg(inner) => match &**inner {
            Expr::Num(n) => {
                let result = -n;
                Some((
                    num(result.clone()),
                    Op::Neg {
                        value: n.clone(),
                        result,
                    },
                ))
            }
            other => {
                let (next, op) = reduce(other, auto)?.expect("inner is reducible");
                Some((Expr::Neg(Box::new(next)), op))
            }
        },
        Expr::Percent(inner) => match &**inner {
            Expr::Num(n) => {
                let result = n / BigRational::from_integer(100.into());
                Some((
                    num(result.clone()),
                    Op::Percent {
                        value: n.clone(),
                        result,
                    },
                ))
            }
            other => {
                let (next, op) = reduce(other, auto)?.expect("inner is reducible");
                Some((Expr::Percent(Box::new(next)), op))
            }
        },
        Expr::Binary { op, lhs, rhs } => Some(reduce_binary(*op, lhs, rhs, auto)?),
    })
}

fn reduce_binary(op: BinOp, lhs: &Expr, rhs: &Expr, auto: bool) -> Result<(Expr, Op), EvalError> {
    let Some(a) = lhs.as_num() else {
        let (next, step) = reduce(lhs, auto)?.expect("lhs is reducible");
        return Ok((Expr::binary(op, next, rhs.clone()), step));
    };

    if auto
        && matches!(op, BinOp::Add | BinOp::Sub)
        && let Expr::Percent(inner) = rhs
        && let Expr::Num(p) = &**inner
    {
        let add = op == BinOp::Add;
        let delta = a * p / BigRational::from_integer(100.into());
        let result = if add { a + &delta } else { a - &delta };
        let step = Op::PercentAdjust {
            base: a.clone(),
            percent: p.clone(),
            add,
            delta: delta.clone(),
            result,
        };
        // The percentage becomes its computed amount; the operator remains.
        return Ok((Expr::binary(op, num(a.clone()), num(delta)), step));
    }

    let Some(b) = rhs.as_num() else {
        let (next, step) = reduce(rhs, auto)?.expect("rhs is reducible");
        return Ok((Expr::binary(op, lhs.clone(), next), step));
    };

    let (a, b) = (a.clone(), b.clone());
    let (result, step) = match op {
        BinOp::Add => {
            let result = &a + &b;
            (
                result.clone(),
                Op::Add {
                    lhs: a,
                    rhs: b,
                    result,
                },
            )
        }
        BinOp::Sub => {
            let result = &a - &b;
            (
                result.clone(),
                Op::Sub {
                    lhs: a,
                    rhs: b,
                    result,
                },
            )
        }
        BinOp::Mul => {
            let result = &a * &b;
            (
                result.clone(),
                Op::Mul {
                    lhs: a,
                    rhs: b,
                    result,
                },
            )
        }
        BinOp::Div => {
            if b.is_zero() {
                return Err(EvalError::DivisionByZero);
            }
            let result = &a / &b;
            (
                result.clone(),
                Op::Div {
                    lhs: a,
                    rhs: b,
                    result,
                },
            )
        }
        BinOp::Pow => {
            let exponent = integer_exponent(&b)?;
            let result = power(&a, exponent)?;
            (
                result.clone(),
                Op::Pow {
                    base: a,
                    exponent,
                    result,
                },
            )
        }
    };
    Ok((num(result), step))
}

fn integer_exponent(exponent: &BigRational) -> Result<i64, EvalError> {
    if !exponent.is_integer() {
        return Err(EvalError::FractionalExponent);
    }
    match exponent.to_integer().to_i64() {
        Some(n) if n.abs() <= MAX_EXPONENT => Ok(n),
        _ => Err(EvalError::ExponentTooLarge(
            exponent.to_integer().to_string(),
        )),
    }
}

fn power(base: &BigRational, exponent: i64) -> Result<BigRational, EvalError> {
    if base.is_zero() {
        return match exponent {
            0 => Err(EvalError::ZeroToZero),
            e if e < 0 => Err(EvalError::ZeroToNegative),
            _ => Ok(BigRational::zero()),
        };
    }
    let k = exponent.unsigned_abs();
    let bits = base.numer().bits().max(base.denom().bits());
    if bits.saturating_mul(k) > MAX_RESULT_BITS {
        return Err(EvalError::ExponentTooLarge(exponent.to_string()));
    }
    let k = u32::try_from(k).expect("bounded by MAX_EXPONENT");
    let numer: BigInt = base.numer().pow(k);
    let denom: BigInt = base.denom().pow(k);
    Ok(if exponent < 0 {
        BigRational::new(denom, numer)
    } else {
        BigRational::new(numer, denom)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{ParseOptions, parse};

    fn r(n: i64, d: i64) -> BigRational {
        BigRational::new(n.into(), d.into())
    }

    fn run(input: &str, auto: bool) -> Result<Simplified, EvalError> {
        let expr = parse(input, ParseOptions { shorthand: auto }).unwrap();
        simplify(&expr, auto)
    }

    #[test]
    fn follows_order_of_operations() {
        let s = run("2 + 3 * 4", false).unwrap();
        assert_eq!(s.answer, r(14, 1));
        assert_eq!(s.steps.len(), 2);
        assert!(matches!(s.steps[0].op, Op::Mul { .. }));
        assert!(matches!(s.steps[1].op, Op::Add { .. }));
    }

    #[test]
    fn parentheses_first_and_collapse() {
        let s = run("(2 + 3) * 4", false).unwrap();
        assert_eq!(s.answer, r(20, 1));
        assert_eq!(
            s.steps[0].expr,
            parse("5 * 4", ParseOptions::default()).unwrap()
        );
    }

    #[test]
    fn fractions_stay_exact() {
        assert_eq!(run("1/2 + 1/3", false).unwrap().answer, r(5, 6));
        assert_eq!(run("0.1 + 0.2", false).unwrap().answer, r(3, 10));
    }

    #[test]
    fn powers() {
        assert_eq!(run("2^10", false).unwrap().answer, r(1024, 1));
        assert_eq!(run("2^-2", false).unwrap().answer, r(1, 4));
        assert_eq!(run("-3^2", false).unwrap().answer, r(-9, 1));
        assert_eq!(run("(2/3)^2", false).unwrap().answer, r(4, 9));
    }

    #[test]
    fn domain_errors() {
        assert_eq!(run("1/0", false).unwrap_err(), EvalError::DivisionByZero);
        assert_eq!(
            run("1/(2-2)", false).unwrap_err(),
            EvalError::DivisionByZero
        );
        assert_eq!(run("0^0", false).unwrap_err(), EvalError::ZeroToZero);
        assert_eq!(run("0^-1", false).unwrap_err(), EvalError::ZeroToNegative);
        assert_eq!(
            run("2^0.5", false).unwrap_err(),
            EvalError::FractionalExponent
        );
        assert!(matches!(
            run("2^99999", false),
            Err(EvalError::ExponentTooLarge(_))
        ));
        assert!(run("10^10000 ^ 100", false).is_err());
    }

    #[test]
    fn percent_depends_on_auto() {
        assert_eq!(run("200 + 10%", true).unwrap().answer, r(220, 1));
        assert_eq!(run("200 - 10%", true).unwrap().answer, r(180, 1));
        assert_eq!(run("200 + 10%", false).unwrap().answer, r(2001, 10));
        assert_eq!(run("20% of 50", true).unwrap().answer, r(10, 1));
        assert_eq!(run("50%", false).unwrap().answer, r(1, 2));
    }

    #[test]
    fn single_value_has_no_steps() {
        let s = run("7", false).unwrap();
        assert!(s.steps.is_empty());
        assert_eq!(s.answer, r(7, 1));
    }
}
