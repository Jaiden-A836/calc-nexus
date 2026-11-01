//! Evaluation entry point: parse, gate by mode, dispatch to an engine, verify.
//!
//! * [`arithmetic`] — exact arithmetic, scientific functions and units, as
//!   recorded single-operation steps (Simple, Scientific and Solver modes).
//! * Solver engines work on the same expression tree and record their own
//!   steps; see the individual modules.

pub mod arithmetic;
pub mod formulas;
pub mod functions;

use std::collections::BTreeMap;

use crate::config::Angle;
use crate::error::{CalcError, EvalError};
use crate::expr::Expr;
use crate::mode::{Mode, SOLVER_COMMANDS, is_constant, is_function_name, required_mode};
use crate::parser::{ParseOptions, parse};
use crate::solution::{Item, Layout, Solution};
use crate::verify::verify;

/// Values assigned in the session (vectors and matrices), by name.
pub type Variables = BTreeMap<String, Expr>;

static NO_VARIABLES: Variables = BTreeMap::new();

#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub mode: Mode,
    pub auto: bool,
    pub angle: Angle,
    pub vars: &'a Variables,
}

impl Context<'static> {
    /// Degrees, no session variables.
    pub fn new(mode: Mode, auto: bool) -> Self {
        Context {
            mode,
            auto,
            angle: Angle::Degrees,
            vars: &NO_VARIABLES,
        }
    }
}

/// Commands that treat their arguments as symbolic algebra (units are not parsed).
const SYMBOLIC_COMMANDS: &[&str] = &[
    "solve",
    "system",
    "expand",
    "factor",
    "simplify",
    "diff",
    "integrate",
    "limit",
];

fn wants_symbols(expr: &Expr) -> bool {
    match expr {
        Expr::Eq(..) => true,
        Expr::Call { name, .. } => SYMBOLIC_COMMANDS.contains(&name.as_str()),
        _ => false,
    }
}

/// Parses with units first (so `5m` is five metres), then again without them
/// for algebra, where `2m` means `2 * m`.
fn parse_input(input: &str, ctx: &Context<'_>) -> Result<Expr, CalcError> {
    let with_units = ParseOptions {
        shorthand: ctx.auto,
        units: true,
    };
    let without_units = ParseOptions {
        units: false,
        ..with_units
    };
    match parse(input, with_units) {
        Ok(expr) if wants_symbols(&expr) => Ok(parse(input, without_units)?),
        Ok(expr) => Ok(expr),
        Err(first) => parse(input, without_units).map_err(|_| first.into()),
    }
}

pub fn solve(input: &str, ctx: Context<'_>) -> Result<Solution, CalcError> {
    let expr = parse_input(input, &ctx)?;
    check_mode(&expr, &ctx)?;
    let env = arithmetic::Env {
        angle: ctx.angle,
        auto: ctx.auto,
    };
    let fractions = prefers_fractions(input, &expr);
    let work = if fractions {
        arithmetic::fold_fractions(&expr)
    } else {
        expr.clone()
    };
    let simplified = arithmetic::simplify(&work, &env)?;
    let verification = verify(&expr, &simplified.steps, &simplified.answer, &env);
    Ok(Solution {
        layout: Layout::Compact,
        title: None,
        input: Item::Expr(expr),
        fractions,
        steps: simplified.steps,
        answer: simplified.answer,
        verification,
        notices: Vec::new(),
    })
}

/// Exact non-integers read best as fractions unless the user typed decimals or percentages.
pub fn prefers_fractions(input: &str, expr: &Expr) -> bool {
    !input.contains('.') && !expr.any(|e| matches!(e, Expr::Percent(_)))
}

fn restricted(name: &str, required: Mode, current: Mode) -> CalcError {
    EvalError::ModeRestricted {
        name: name.to_string(),
        required,
        current,
    }
    .into()
}

/// Rejects input that needs a higher mode, or names that do not exist.
fn check_mode(expr: &Expr, ctx: &Context<'_>) -> Result<(), CalcError> {
    let uses_units = expr.any(|e| matches!(e, Expr::Qty(..) | Expr::Convert(..)));
    if uses_units && ctx.mode < Mode::Solver {
        return Err(restricted("units and conversions", Mode::Solver, ctx.mode));
    }
    if expr.any(|e| matches!(e, Expr::Factorial(_))) && ctx.mode < Mode::Scientific {
        return Err(restricted("factorials", Mode::Scientific, ctx.mode));
    }
    for name in expr.names() {
        let known = is_constant(name) || is_function_name(name);
        match required_mode(name) {
            Some(required) if required > ctx.mode => {
                return Err(restricted(&format!("`{name}`"), required, ctx.mode));
            }
            Some(_) => {}
            None if known => {}
            None => {
                let call = expr.any(|e| matches!(e, Expr::Call { name: n, .. } if n == name));
                if call || ctx.vars.contains_key(name) {
                    return Err(EvalError::UnknownName(name.to_string()).into());
                }
                return Err(restricted(
                    &format!("variables (`{name}`)"),
                    Mode::Solver,
                    ctx.mode,
                ));
            }
        }
    }
    let _ = SOLVER_COMMANDS;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solution::Verification;

    fn simple() -> Context<'static> {
        Context::new(Mode::Simple, true)
    }

    #[test]
    fn solves_and_verifies() {
        let s = solve("(1 + 2) * 3 / 4", simple()).unwrap();
        assert_eq!(s.rational_answer().unwrap().to_string(), "9/4");
        assert!(matches!(s.verification, Verification::Verified(_)));
    }

    #[test]
    fn simple_mode_rejects_higher_mode_features() {
        for input in ["sqrt(4)", "5!", "5 km to m", "x + 1"] {
            let err = solve(input, simple()).unwrap_err();
            assert!(
                matches!(err, CalcError::Eval(EvalError::ModeRestricted { .. })),
                "{input} gave {err:?}"
            );
        }
    }

    #[test]
    fn scientific_mode_accepts_scientific_features() {
        let ctx = Context::new(Mode::Scientific, true);
        assert!(solve("sqrt(4)", ctx).is_ok());
        assert!(solve("foo(1)", ctx).is_err());
        assert!(matches!(
            solve("foo(1)", Context::new(Mode::Scientific, false)),
            Err(CalcError::Eval(EvalError::UnknownName(_)))
        ));
        assert!(matches!(
            solve("5 km to m", ctx),
            Err(CalcError::Eval(EvalError::ModeRestricted {
                required: Mode::Solver,
                ..
            }))
        ));
    }

    #[test]
    fn auto_changes_interpretation_not_arithmetic() {
        let off = Context::new(Mode::Simple, false);
        assert!(solve("20% of 50", off).is_err());
        let explicit_off = solve("50 * 20%", off).unwrap().rational_answer().cloned();
        let explicit_on = solve("50 * 20%", simple())
            .unwrap()
            .rational_answer()
            .cloned();
        assert_eq!(explicit_off, explicit_on);
        assert_eq!(
            explicit_on,
            solve("20% of 50", simple())
                .unwrap()
                .rational_answer()
                .cloned()
        );
    }
}
