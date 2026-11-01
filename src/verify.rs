//! Independent result verification.
//!
//! Two methods that do not reuse the evaluator's code path:
//! 1. every recorded operation is re-checked exactly with its inverse
//!    (for example `a + b = c` is checked as `c - b = a`);
//! 2. the whole input is re-evaluated in `f64` and compared with the answer.

use num_rational::BigRational;
use num_traits::{ToPrimitive, Zero};

use crate::expr::{BinOp, Expr};
use crate::solution::{Op, Step, Verification};

const REL_TOLERANCE: f64 = 1e-9;

pub fn verify(input: &Expr, steps: &[Step], answer: &BigRational, auto: bool) -> Verification {
    for (i, step) in steps.iter().enumerate() {
        if !check_inverse(&step.op) {
            return Verification::Failed(format!("step {} failed its inverse check", i + 1));
        }
    }

    let float_note = match (float_eval(input, auto), answer.to_f64()) {
        (Some(expected), Some(actual)) if expected.is_finite() && actual.is_finite() => {
            if close(expected, actual) {
                "floating-point cross-check agrees"
            } else {
                return Verification::Failed(format!(
                    "floating-point cross-check gave {expected}, exact result is {actual}"
                ));
            }
        }
        _ => "floating-point cross-check skipped (out of range)",
    };

    let checked = steps.iter().filter(|s| s.op != Op::Unwrap).count();
    if checked == 0 {
        return Verification::Verified("no operations to check".into());
    }
    let plural = if checked == 1 {
        "operation"
    } else {
        "operations"
    };
    Verification::Verified(format!(
        "{checked} {plural} re-checked by inverse; {float_note}"
    ))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= REL_TOLERANCE * a.abs().max(b.abs()).max(1.0)
}

fn check_inverse(op: &Op) -> bool {
    let hundred = || BigRational::from_integer(100.into());
    match op {
        Op::Add { lhs, rhs, result } => result - rhs == *lhs,
        Op::Sub { lhs, rhs, result } => result + rhs == *lhs,
        Op::Mul { lhs, rhs, result } => {
            if rhs.is_zero() {
                result.is_zero()
            } else {
                result / rhs == *lhs
            }
        }
        Op::Div { lhs, rhs, result } => !rhs.is_zero() && result * rhs == *lhs,
        Op::Pow {
            base,
            exponent,
            result,
        } => {
            // Independent algorithm: repeated multiplication, not squaring.
            let mut acc = BigRational::from_integer(1.into());
            for _ in 0..exponent.unsigned_abs() {
                acc *= base;
            }
            if *exponent < 0 {
                !acc.is_zero() && result * &acc == BigRational::from_integer(1.into())
            } else {
                acc == *result
            }
        }
        Op::Neg { value, result } => result + value == BigRational::zero(),
        Op::Percent { value, result } => result * hundred() == *value,
        Op::PercentAdjust {
            base,
            percent,
            add,
            delta,
            result,
        } => {
            let delta_ok = delta * hundred() == base * percent;
            let result_ok = if *add {
                result - delta == *base
            } else {
                result + delta == *base
            };
            delta_ok && result_ok
        }
        Op::Unwrap => true,
    }
}

/// Re-evaluates the original tree in floating point. `None` if unsupported.
fn float_eval(expr: &Expr, auto: bool) -> Option<f64> {
    Some(match expr {
        Expr::Num(n) => n.to_f64()?,
        Expr::Ident(_) | Expr::Call { .. } => return None,
        Expr::Group(e) => float_eval(e, auto)?,
        Expr::Neg(e) => -float_eval(e, auto)?,
        Expr::Percent(e) => float_eval(e, auto)? / 100.0,
        Expr::Binary { op, lhs, rhs } => {
            let a = float_eval(lhs, auto)?;
            if auto
                && matches!(op, BinOp::Add | BinOp::Sub)
                && let Expr::Percent(p) = &**rhs
            {
                let delta = a * float_eval(p, auto)? / 100.0;
                return Some(if *op == BinOp::Add {
                    a + delta
                } else {
                    a - delta
                });
            }
            let b = float_eval(rhs, auto)?;
            match op {
                BinOp::Add => a + b,
                BinOp::Sub => a - b,
                BinOp::Mul => a * b,
                BinOp::Div => a / b,
                BinOp::Pow => a.powf(b),
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(n: i64) -> BigRational {
        BigRational::from_integer(n.into())
    }

    #[test]
    fn inverse_checks_accept_correct_and_reject_wrong_operations() {
        assert!(check_inverse(&Op::Add {
            lhs: r(2),
            rhs: r(3),
            result: r(5)
        }));
        assert!(!check_inverse(&Op::Add {
            lhs: r(2),
            rhs: r(3),
            result: r(6)
        }));
        assert!(check_inverse(&Op::Mul {
            lhs: r(0),
            rhs: r(3),
            result: r(0)
        }));
        assert!(!check_inverse(&Op::Mul {
            lhs: r(2),
            rhs: r(0),
            result: r(1)
        }));
        assert!(check_inverse(&Op::Pow {
            base: r(2),
            exponent: -2,
            result: BigRational::new(1.into(), 4.into())
        }));
        assert!(!check_inverse(&Op::Pow {
            base: r(2),
            exponent: 3,
            result: r(9)
        }));
        assert!(!check_inverse(&Op::Div {
            lhs: r(1),
            rhs: r(0),
            result: r(0)
        }));
    }

    #[test]
    fn tampered_answer_fails_float_cross_check() {
        let expr = Expr::binary(BinOp::Add, Expr::Num(r(2)), Expr::Num(r(2)));
        let verdict = verify(&expr, &[], &r(5), false);
        assert!(matches!(verdict, Verification::Failed(_)));
    }

    #[test]
    fn float_tolerance_is_relative() {
        assert!(close(1e15, 1e15 + 1.0));
        assert!(!close(1.0, 1.001));
    }
}
