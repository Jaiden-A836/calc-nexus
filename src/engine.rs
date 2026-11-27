//! Evaluation entry point: parse, gate by mode, dispatch to an engine, verify.
//!
//! * [`arithmetic`] — exact arithmetic, scientific functions and units, as
//!   recorded single-operation steps (Simple, Scientific and Solver modes).
//! * Solver engines work on the same expression tree and record their own
//!   steps; see the individual modules.

pub mod algebra;
pub mod arithmetic;
pub mod calculus;
pub mod chemistry;
pub mod commands;
pub mod complex;
pub mod eigen;
pub mod equation;
pub mod formulas;
pub mod functions;
pub mod inequality;
pub mod matrix;
pub mod numeric;
pub mod numtheory;
pub mod poly;
pub mod radix;
pub mod rewrite;
pub mod stats;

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
    "taylor",
    "maclaurin",
];

fn wants_symbols(expr: &Expr) -> bool {
    match expr {
        Expr::Eq(..) | Expr::Ineq(..) => true,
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

/// The result of evaluating a line, plus any value it stores.
pub struct Outcome {
    pub solution: Solution,
    /// `A = [[1, 2], [3, 4]]` stores a vector or matrix under a name.
    pub assignment: Option<(String, Expr)>,
}

pub fn solve(input: &str, ctx: Context<'_>) -> Result<Solution, CalcError> {
    solve_full(input, ctx).map(|o| o.solution)
}

fn is_proportion(l: &Expr, r: &Expr) -> bool {
    let divides = |e: &Expr| {
        matches!(
            e,
            Expr::Binary {
                op: crate::expr::BinOp::Div,
                ..
            }
        ) || matches!(e, Expr::Group(g) if matches!(&**g, Expr::Binary { op: crate::expr::BinOp::Div, .. }))
    };
    matches!(l, Expr::Ratio(..)) || matches!(r, Expr::Ratio(..)) || (divides(l) && divides(r))
}

fn uses_stored_values(expr: &Expr, ctx: &Context<'_>) -> bool {
    expr.any(|e| {
        matches!(e, Expr::Matrix(_) | Expr::Vector(_))
            || matches!(e, Expr::Ident(n) if ctx.vars.contains_key(n))
    })
}

/// Solves one line of input. A calculation with no real value (`sqrt(-4)`, `ln(-1)`) is retried
/// with complex numbers when Auto is on.
pub fn solve_full(input: &str, ctx: Context<'_>) -> Result<Outcome, CalcError> {
    if let Some(request) = radix::request(input) {
        return Ok(Outcome {
            solution: radix::run(&request)?,
            assignment: None,
        });
    }
    if let Some(request) = numtheory::request(input) {
        return Ok(Outcome {
            solution: numtheory::run(&request)?,
            assignment: None,
        });
    }
    if ctx.mode >= Mode::Solver
        && let Some(formula) = chemistry::request(input)
    {
        return Ok(Outcome {
            solution: chemistry::molar_mass(&formula, false)?,
            assignment: None,
        });
    }
    match solve_real(input, ctx) {
        Err(CalcError::Eval(EvalError::Domain(message)))
            if ctx.auto && ctx.mode >= Mode::Scientific =>
        {
            let retried = parse_input(input, &ctx).ok().and_then(|expr| {
                let fractions = prefers_fractions(input, &expr);
                complex::evaluate(&expr, ctx.angle, fractions).ok()
            });
            match retried {
                Some(mut solution) => {
                    solution.notices.insert(
                        0,
                        format!("Auto: {message}, so this was worked out with complex numbers."),
                    );
                    Ok(Outcome {
                        solution,
                        assignment: None,
                    })
                }
                None => Err(CalcError::Eval(EvalError::Domain(message))),
            }
        }
        other => other,
    }
}

/// `sum(1/k^2, k, 1, 10)` and `prod(k, k, 1, 5)`: writes the terms out so the ordinary
/// arithmetic shows each step.
fn expand_series(expr: &Expr) -> Option<Expr> {
    use crate::expr::BinOp;
    use num_traits::ToPrimitive;
    let Expr::Call { name, args } = expr else {
        return None;
    };
    let op = match name.as_str() {
        "sum" => BinOp::Add,
        "prod" => BinOp::Mul,
        _ => return None,
    };
    let [body, Expr::Ident(var), Expr::Num(lo), Expr::Num(hi)] = args.as_slice() else {
        return None;
    };
    let (lo, hi) = (lo.to_integer().to_i64()?, hi.to_integer().to_i64()?);
    if !lo_hi_whole(args) || hi < lo || hi - lo >= 300 {
        return None;
    }
    let term = |i: i64| Expr::group(body.substitute(var, &Expr::int(i)));
    let mut total = term(lo);
    for i in lo + 1..=hi {
        total = Expr::binary(op, total, term(i));
    }
    Some(total)
}

fn lo_hi_whole(args: &[Expr]) -> bool {
    matches!((&args[2], &args[3]), (Expr::Num(a), Expr::Num(b)) if a.is_integer() && b.is_integer())
}

fn solve_real(input: &str, ctx: Context<'_>) -> Result<Outcome, CalcError> {
    let mut expr = parse_input(input, &ctx)?;
    if let Some(series) = expand_series(&expr) {
        if ctx.mode < Mode::Solver {
            return Err(restricted("sum and prod", Mode::Solver, ctx.mode));
        }
        expr = series;
    }
    let pi_note = if ctx.angle == crate::config::Angle::Degrees {
        let (rewritten, changed) = pi_as_half_turn(&expr);
        expr = rewritten;
        changed
    } else {
        false
    };
    let fractions = prefers_fractions(input, &expr);
    let plain = |solution| {
        Ok(Outcome {
            solution,
            assignment: None,
        })
    };

    // Complex numbers: the imaginary unit `i`, or a function only complex numbers have.
    if complex::is_complex(&expr, &|name| ctx.vars.contains_key(name)) {
        if ctx.mode < Mode::Scientific {
            return Err(restricted("complex numbers", Mode::Scientific, ctx.mode));
        }
        let unsupported = matches!(expr, Expr::Eq(..) | Expr::Ineq(..))
            || matches!(&expr, Expr::Call { name, .. } if SOLVER_COMMANDS.contains(&name.as_str()));
        if unsupported {
            return Err(EvalError::Unsupported(
                "complex numbers work in plain expressions such as (1 + 2i)(3 - i); equations, matrices and commands with i are not supported yet".into(),
            )
            .into());
        }
        return plain(complex::evaluate(&expr, ctx.angle, fractions)?);
    }

    // Inequalities.
    if let Expr::Ineq(l, rel, r) = &expr {
        if ctx.mode < Mode::Solver {
            return Err(restricted("inequalities", Mode::Solver, ctx.mode));
        }
        let settings = equation::Settings {
            fractions,
            angle: ctx.angle,
        };
        return plain(inequality::solve_inequality(l, *rel, r, None, &settings)?);
    }

    // Assignment and equations.
    if let Expr::Eq(l, r) = &expr {
        if let Expr::Ident(name) = &**l
            && matches!(&**r, Expr::Matrix(_) | Expr::Vector(_))
        {
            if ctx.mode < Mode::Solver {
                return Err(restricted("vectors and matrices", Mode::Solver, ctx.mode));
            }
            let (solution, stored) = matrix::assignment(name, r, ctx.vars, fractions)?;
            return Ok(Outcome {
                solution,
                assignment: Some((name.clone(), stored)),
            });
        }
        if ctx.mode < Mode::Solver && !is_proportion(l, r) {
            return Err(restricted("equations", Mode::Solver, ctx.mode));
        }
        let settings = equation::Settings {
            fractions,
            angle: ctx.angle,
        };
        return plain(equation::solve_equation(l, r, None, &settings)?);
    }
    // A formula answer in the unit you want: `ideal_gas(...) to L`.
    if let Expr::Convert(inner, target) = &expr
        && let Expr::Call { name, args } = &**inner
        && let Some(formula) = formulas::find(name)
    {
        check_mode(inner, &ctx)?;
        return plain(formulas::formula_command_in(
            formula,
            args,
            fractions,
            ctx.angle,
            Some(target),
        )?);
    }
    check_mode(&expr, &ctx)?;

    // Named Solver commands.
    if let Expr::Call { name, args } = &expr
        && (SOLVER_COMMANDS.contains(&name.as_str()) || formulas::find(name).is_some())
    {
        return plain(commands::run(name, args, &expr, &ctx, fractions)?);
    }

    // Vectors and matrices.
    if uses_stored_values(&expr, &ctx) {
        return plain(matrix::evaluate(&expr, ctx.vars, fractions, ctx.angle)?);
    }

    // Expressions with unknowns: simplify (an Auto convenience).
    let has_unknowns = expr.variables().iter().any(|v| !ctx.vars.contains_key(v));
    if has_unknowns {
        if !ctx.auto {
            let name = expr.variables().remove(0);
            return Err(EvalError::Invalid(format!(
                "`{name}` is an unknown; use simplify(...), expand(...) or solve(...) (Auto is off)"
            ))
            .into());
        }
        let mut solution = algebra::simplify_command(&expr, false, fractions, ctx.angle)?;
        solution.notices.push("Auto: treated the expression as simplify(...). Use expand(...) to multiply out parentheses.".into());
        return plain(solution);
    }

    let env = arithmetic::Env {
        angle: ctx.angle,
        auto: ctx.auto,
    };
    let work = if fractions {
        arithmetic::fold_fractions(&expr)
    } else {
        expr.clone()
    };
    let simplified = arithmetic::simplify(&work, &env)?;
    let verification = verify(&expr, &simplified.steps, &simplified.answer, &env);
    plain(Solution {
        layout: Layout::Compact,
        title: None,
        input: Item::Expr(expr),
        fractions,
        steps: simplified.steps,
        answer: simplified.answer,
        verification,
        notices: if pi_note {
            vec!["The angle is in degrees, but pi inside sin, cos or tan was read as 180 degrees, so sin(pi/6) is sin(30).".into()]
        } else {
            Vec::new()
        },
        evidence: Vec::new(),
    })
}

/// In degree mode `sin(pi/6)` would be `sin(0.52 degrees)`: nobody means that. A plain
/// expression whose trigonometric argument holds `pi` (and no unknowns) is read with pi = 180.
fn pi_as_half_turn(expr: &Expr) -> (Expr, bool) {
    let is_command = match expr {
        Expr::Eq(..) | Expr::Ineq(..) => true,
        Expr::Call { name, .. } => {
            SOLVER_COMMANDS.contains(&name.as_str()) || formulas::find(name).is_some()
        }
        _ => false,
    };
    if is_command {
        return (expr.clone(), false);
    }
    let changed = std::cell::Cell::new(false);
    let rewritten = expr.map_calls(&|name, args| {
        let [arg] = args else {
            return None;
        };
        let trig = matches!(name, "sin" | "cos" | "tan");
        let only_pi = arg.names().iter().all(|n| *n == "pi");
        (trig && only_pi && arg.any(|e| matches!(e, Expr::Ident(n) if n == "pi"))).then(|| {
            changed.set(true);
            Expr::Call {
                name: name.to_string(),
                args: vec![arg.substitute("pi", &Expr::int(180))],
            }
        })
    });
    (rewritten, changed.get())
}

/// Exact non-integers read best as fractions unless the user typed decimals or percentages.
pub fn prefers_fractions(input: &str, expr: &Expr) -> bool {
    !input.contains('.')
        && !expr.any(|e| matches!(e, Expr::Percent(_) | Expr::Qty(..) | Expr::Convert(..)))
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
                if ctx.vars.contains_key(name) {
                    continue;
                }
                if call {
                    return Err(EvalError::UnknownName(name.to_string()).into());
                }
                if expr.any(|e| matches!(e, Expr::Convert(..))) {
                    return Err(EvalError::Unsupported(format!(
                        "`{name}` is not a known unit, so the conversion cannot be done (see /units)"
                    ))
                    .into());
                }
                if ctx.mode < Mode::Solver && name.chars().count() >= 3 {
                    return Err(EvalError::UnknownName(name.to_string()).into());
                }
                if ctx.mode < Mode::Solver {
                    return Err(restricted(
                        &format!("variables (`{name}`)"),
                        Mode::Solver,
                        ctx.mode,
                    ));
                }
            }
        }
    }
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
