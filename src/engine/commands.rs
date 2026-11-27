//! Named Solver commands such as `solve`, `diff` and `det`.

use crate::config::Angle;
use crate::error::EvalError;
use crate::expr::Expr;
use crate::solution::Solution;

use super::algebra::{factor_command, simplify_command};
use super::calculus::{Side, derivative_command, integral_command, limit_command};
use super::equation::{Settings, solve_equation};
use super::{Context, formulas, matrix, stats};

fn arity(name: &str, args: &[Expr], min: usize, max: usize) -> Result<(), EvalError> {
    if args.len() < min || args.len() > max {
        let expected = if min == max {
            min.to_string()
        } else {
            format!("{min} to {max}")
        };
        return Err(EvalError::Invalid(format!(
            "{name} expects {expected} argument(s), got {}",
            args.len()
        )));
    }
    Ok(())
}

fn variable_name(e: &Expr, what: &str) -> Result<String, EvalError> {
    match e {
        Expr::Ident(n) => Ok(n.clone()),
        _ => Err(EvalError::Invalid(format!(
            "{what} must be a variable name such as x"
        ))),
    }
}

fn whole_number(e: &Expr, what: &str) -> Result<u32, EvalError> {
    use num_traits::ToPrimitive;
    match e {
        Expr::Num(n) if n.is_integer() => n
            .to_integer()
            .to_u32()
            .ok_or_else(|| EvalError::Invalid(format!("{what} is too large"))),
        _ => Err(EvalError::Invalid(format!("{what} must be a whole number"))),
    }
}

/// Splits an equation argument into its sides; a bare expression means `expr = 0`.
fn sides(e: &Expr) -> (Expr, Expr) {
    match e {
        Expr::Eq(l, r) => ((**l).clone(), (**r).clone()),
        other => (other.clone(), Expr::int(0)),
    }
}

pub fn run(
    name: &str,
    args: &[Expr],
    whole: &Expr,
    ctx: &Context<'_>,
    fractions: bool,
) -> Result<Solution, EvalError> {
    let angle = ctx.angle;
    let settings = Settings { fractions, angle };
    match name {
        "simplify" | "expand" => {
            arity(name, args, 1, 1)?;
            simplify_command(&args[0], name == "expand", fractions, angle)
        }
        "factor" => {
            arity(name, args, 1, 1)?;
            factor_command(&args[0], fractions, angle)
        }
        "solve" => {
            arity(name, args, 1, usize::MAX)?;
            if args.iter().all(|a| matches!(a, Expr::Eq(..))) && args.len() > 1 {
                return solve_system(args, ctx, fractions);
            }
            let var = match args.get(1) {
                Some(v) => Some(variable_name(v, "the unknown")?),
                None => None,
            };
            if args.len() > 2 {
                return Err(EvalError::Invalid(
                    "solve(equation, x) takes an equation and optionally the unknown".into(),
                ));
            }
            if let Expr::Ineq(l, rel, r) = &args[0] {
                return super::inequality::solve_inequality(l, *rel, r, var.as_deref(), &settings);
            }
            let (l, r) = sides(&args[0]);
            solve_equation(&l, &r, var.as_deref(), &settings)
        }
        "system" => {
            if !args.iter().all(|a| matches!(a, Expr::Eq(..))) {
                return Err(EvalError::Invalid(
                    "a system is a list of equations separated by ; or ,".into(),
                ));
            }
            solve_system(args, ctx, fractions)
        }
        "diff" => {
            arity(name, args, 1, 3)?;
            let var = args
                .get(1)
                .map(|v| variable_name(v, "the variable"))
                .transpose()?;
            let order = args
                .get(2)
                .map(|n| whole_number(n, "the order"))
                .transpose()?
                .unwrap_or(1);
            derivative_command(&args[0], var.as_deref(), order, fractions, angle)
        }
        "integrate" => {
            arity(name, args, 1, 4)?;
            match args.len() {
                1 => integral_command(&args[0], None, None, fractions, angle),
                2 => integral_command(
                    &args[0],
                    Some(&variable_name(&args[1], "the variable")?),
                    None,
                    fractions,
                    angle,
                ),
                3 => integral_command(&args[0], None, Some((&args[1], &args[2])), fractions, angle),
                _ => integral_command(
                    &args[0],
                    Some(&variable_name(&args[1], "the variable")?),
                    Some((&args[2], &args[3])),
                    fractions,
                    angle,
                ),
            }
        }
        "taylor" | "maclaurin" => {
            arity(name, args, 2, 4)?;
            let (var, center, order) = match args.len() {
                2 => (None, None, &args[1]),
                3 => (
                    Some(variable_name(&args[1], "the variable")?),
                    None,
                    &args[2],
                ),
                _ => (
                    Some(variable_name(&args[1], "the variable")?),
                    Some(&args[2]),
                    &args[3],
                ),
            };
            super::calculus::taylor_command(&args[0], var.as_deref(), center, order, fractions)
        }
        "limit" => {
            arity(name, args, 2, 4)?;
            let (var, point, side_arg) = match args.len() {
                2 => (None, &args[1], None),
                3 if matches!(&args[1], Expr::Ident(_))
                    && !matches!(&args[2], Expr::Ident(n) if n == "left" || n == "right") =>
                {
                    (
                        Some(variable_name(&args[1], "the variable")?),
                        &args[2],
                        None,
                    )
                }
                3 => (None, &args[1], args.get(2)),
                _ => (
                    Some(variable_name(&args[1], "the variable")?),
                    &args[2],
                    args.get(3),
                ),
            };
            let side = match side_arg {
                None => Side::Both,
                Some(Expr::Ident(n)) if n == "left" => Side::Left,
                Some(Expr::Ident(n)) if n == "right" => Side::Right,
                Some(_) => {
                    return Err(EvalError::Invalid(
                        "the last argument of limit must be left or right".into(),
                    ));
                }
            };
            limit_command(&args[0], var.as_deref(), point, side, fractions)
        }
        "det" | "inv" | "transpose" | "rref" | "ref" | "rank" | "trace" | "identity"
        | "linsolve" | "eigenvalues" | "eigenvectors" | "eig" | "dot" | "cross" | "mag"
        | "norm" | "angle" | "proj" | "unit" => matrix::evaluate(whole, ctx.vars, fractions, angle),
        "physics" => {
            arity(name, args, 1, usize::MAX)?;
            let Expr::Ident(id) = &args[0] else {
                return Err(EvalError::Invalid(
                    "physics(name, ...) starts with a formula name; see /formulas".into(),
                ));
            };
            let formula = formulas::find(id).ok_or_else(|| EvalError::UnknownName(id.clone()))?;
            formulas::formula_command(formula, &args[1..], fractions, angle)
        }
        "formula" => {
            arity(name, args, 1, 1)?;
            let Expr::Ident(id) = &args[0] else {
                return Err(EvalError::Invalid(
                    "formula(name) describes a formula; see /formulas".into(),
                ));
            };
            Ok(formulas::describe(
                formulas::find(id).ok_or_else(|| EvalError::UnknownName(id.clone()))?,
            ))
        }
        "prod" => Err(EvalError::Invalid(
            "prod multiplies a series: prod(k, k, 1, 5) is 1*2*3*4*5".into(),
        )),
        "formulas" => Err(EvalError::Invalid(
            "type /formulas to list the formulas".into(),
        )),
        "dim" => {
            arity(name, args, 1, 1)?;
            formulas::dimension_command(&args[0], fractions, angle)
        }
        "mean" | "median" | "mode" | "var" | "varp" | "stdev" | "stdevp" | "sum" | "range" => {
            stats::run(name, args, fractions)
        }
        other => match formulas::find(other) {
            Some(formula) => formulas::formula_command(formula, args, fractions, angle),
            None => Err(EvalError::NotImplemented(other.to_string())),
        },
    }
}

fn solve_system(args: &[Expr], ctx: &Context<'_>, fractions: bool) -> Result<Solution, EvalError> {
    let equations: Vec<(Expr, Expr)> = args.iter().map(sides).collect();
    let _ = Angle::Degrees;
    match matrix::solve_system(&equations, ctx.vars, fractions) {
        Err(EvalError::Unsupported(_)) => {
            let settings = Settings {
                fractions,
                angle: ctx.angle,
            };
            super::equation::solve_by_substitution(&equations, &settings).ok_or_else(|| {
                EvalError::Unsupported(
                    "this system is not linear; two equations in two unknowns work when one of them is linear in an unknown, for example `x^2 + y^2 = 25; x = 3`".into(),
                )
            })
        }
        other => other,
    }
}
