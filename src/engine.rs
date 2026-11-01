//! Evaluation entry point: parse, gate by mode, work out, verify.
//!
//! All three modes currently share the exact arithmetic core in
//! [`arithmetic`]. Scientific and Solver capabilities are recognised by name
//! (see [`crate::mode::required_mode`]) and report `not implemented` until
//! their engines land, rather than silently returning wrong results.

pub mod arithmetic;

use crate::error::{CalcError, EvalError};
use crate::expr::Expr;
use crate::mode::{Mode, required_mode};
use crate::parser::{ParseOptions, parse};
use crate::solution::Solution;
use crate::verify::verify;

#[derive(Debug, Clone, Copy)]
pub struct Context {
    pub mode: Mode,
    pub auto: bool,
}

pub fn solve(input: &str, ctx: Context) -> Result<Solution, CalcError> {
    let expr = parse(
        input,
        ParseOptions {
            shorthand: ctx.auto,
        },
    )?;
    check_names(&expr, ctx.mode)?;
    let simplified = arithmetic::simplify(&expr, ctx.auto)?;
    let verification = verify(&expr, &simplified.steps, &simplified.answer, ctx.auto);
    Ok(Solution {
        input: expr,
        steps: simplified.steps,
        answer: simplified.answer,
        verification,
    })
}

fn check_names(expr: &Expr, mode: Mode) -> Result<(), EvalError> {
    for name in expr.names() {
        match required_mode(name) {
            Some(required) if required > mode => {
                return Err(EvalError::ModeRestricted {
                    name: name.to_string(),
                    required,
                    current: mode,
                });
            }
            Some(_) => {}
            None => return Err(EvalError::UnknownName(name.to_string())),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solution::Verification;

    const SIMPLE: Context = Context {
        mode: Mode::Simple,
        auto: true,
    };

    #[test]
    fn solves_and_verifies() {
        let s = solve("(1 + 2) * 3 / 4", SIMPLE).unwrap();
        assert_eq!(s.answer.to_string(), "9/4");
        assert!(matches!(s.verification, Verification::Verified(_)));
    }

    #[test]
    fn simple_mode_rejects_scientific_names() {
        assert!(matches!(
            solve("sqrt(4)", SIMPLE),
            Err(CalcError::Eval(EvalError::ModeRestricted {
                required: Mode::Scientific,
                ..
            }))
        ));
    }

    #[test]
    fn higher_modes_report_unimplemented_not_wrong_answers() {
        let ctx = Context {
            mode: Mode::Scientific,
            auto: true,
        };
        assert!(matches!(
            solve("sqrt(4)", ctx),
            Err(CalcError::Eval(EvalError::NotImplemented(_)))
        ));
        assert!(matches!(
            solve("foo(1)", ctx),
            Err(CalcError::Eval(EvalError::UnknownName(_)))
        ));
    }

    #[test]
    fn auto_changes_interpretation_not_arithmetic() {
        let off = Context {
            mode: Mode::Simple,
            auto: false,
        };
        assert!(solve("20% of 50", off).is_err());
        let explicit_off = solve("50 * 20%", off).unwrap().answer;
        let explicit_on = solve("50 * 20%", SIMPLE).unwrap().answer;
        assert_eq!(explicit_off, explicit_on);
        assert_eq!(explicit_on, solve("20% of 50", SIMPLE).unwrap().answer);
    }
}
