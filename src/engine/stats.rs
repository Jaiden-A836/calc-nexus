//! Descriptive statistics with the working shown.

use num_rational::BigRational;
use num_traits::{Signed, ToPrimitive, Zero};

use crate::config::Angle;
use crate::error::EvalError;
use crate::expr::Expr;
use crate::render::rational_text;
use crate::solution::{Answer, Item, Solution, Step, Verification};
use crate::value::Value;

use super::algebra::steps_solution;
use super::arithmetic::{Env, simplify as reduce_arithmetic};
use super::matrix::exact_value;

/// Most data points accepted.
const MAX_DATA: usize = 2000;

fn data_from(args: &[Expr]) -> Result<Vec<BigRational>, EvalError> {
    let items: Vec<&Expr> = match args {
        [Expr::Vector(v)] => v.iter().collect(),
        other => other.iter().collect(),
    };
    if items.is_empty() {
        return Err(EvalError::Invalid(
            "give at least one number, for example mean(2, 4, 4, 5)".into(),
        ));
    }
    if items.len() > MAX_DATA {
        return Err(EvalError::Unsupported(format!(
            "at most {MAX_DATA} data points are supported"
        )));
    }
    items.into_iter().map(exact_value).collect()
}

fn list_text(data: &[BigRational], fractions: bool) -> String {
    data.iter()
        .map(|x| rational_text(x, fractions))
        .collect::<Vec<_>>()
        .join(", ")
}

fn num(x: &BigRational) -> Expr {
    Expr::Num(x.clone())
}

fn sum_expr(items: &[Expr]) -> Expr {
    items[1..]
        .iter()
        .fold(items[0].clone(), |acc, e| Expr::plus(acc, e.clone()))
}

/// Reduces `expr` and records `label = ...` steps; returns the final answer.
fn reduce(steps: &mut Vec<Step>, label: &str, expr: Expr, lead: &str) -> Result<Answer, EvalError> {
    let label = Expr::var(label);
    steps.push(Step::note(
        Item::Equation(label.clone(), expr.clone()),
        lead,
    ));
    let reduced = reduce_arithmetic(
        &expr,
        &Env {
            angle: Angle::Degrees,
            auto: false,
        },
    )?;
    for s in reduced.steps {
        if let Item::Expr(e) = s.item {
            steps.push(Step {
                item: Item::Equation(label.clone(), e),
                op: s.op,
            });
        }
    }
    Ok(reduced.answer)
}

fn rational(a: &Answer) -> Result<BigRational, EvalError> {
    match a {
        Answer::Value(v) => v
            .as_rational()
            .cloned()
            .ok_or_else(|| EvalError::Invalid("expected an exact number".into())),
        _ => Err(EvalError::Invalid("expected an exact number".into())),
    }
}

fn sorted(data: &[BigRational]) -> Vec<BigRational> {
    let mut v = data.to_vec();
    v.sort();
    v
}

pub fn run(name: &str, args: &[Expr], fractions: bool) -> Result<Solution, EvalError> {
    let data = data_from(args)?;
    let n = data.len();
    let n_expr = Expr::int(n as i64);
    let mut steps = vec![Step::section(
        "Data",
        Item::Text(format!("{}\nn = {n}", list_text(&data, fractions))),
    )];
    let exprs: Vec<Expr> = data.iter().map(num).collect();
    let title: &str;
    let answer: Answer;
    let verification: Verification;

    match name {
        "sum" => {
            title = "Sum";
            answer = reduce(&mut steps, "sum", sum_expr(&exprs), "Add all the values")?;
            let total = rational(&answer)?;
            let reverse = data.iter().rev().fold(BigRational::zero(), |a, x| a + x);
            verification = exact(reverse == total, "the values summed again in reverse order");
        }
        "mean" => {
            title = "Mean";
            let total = reduce(&mut steps, "sum", sum_expr(&exprs), "Add all the values")?;
            let total = rational(&total)?;
            answer = reduce(
                &mut steps,
                "mean",
                Expr::over(num(&total), n_expr),
                "Divide the sum by the number of values n",
            )?;
            let mean = rational(&answer)?;
            let residual = data
                .iter()
                .fold(BigRational::zero(), |a, x| a + (x - &mean));
            verification = exact(
                residual.is_zero(),
                "the deviations from the mean add up to exactly 0",
            );
        }
        "median" => {
            title = "Median";
            let s = sorted(&data);
            steps.push(Step::note(
                Item::Text(list_text(&s, fractions)),
                "Sort the values from smallest to largest",
            ));
            let median = if n % 2 == 1 {
                let mid = s[n / 2].clone();
                steps.push(Step::note(
                    Item::Text(format!("position (n + 1) / 2 = {}", n.div_ceil(2))),
                    "With an odd number of values the median is the middle one",
                ));
                answer = Answer::Value(Value::exact(mid.clone()));
                mid
            } else {
                steps.push(Step::note(
                    Item::Text(format!("positions {} and {}", n / 2, n / 2 + 1)),
                    "With an even number of values the median is the mean of the two middle ones",
                ));
                answer = reduce(
                    &mut steps,
                    "median",
                    Expr::over(
                        Expr::group(Expr::plus(num(&s[n / 2 - 1]), num(&s[n / 2]))),
                        Expr::int(2),
                    ),
                    "Average the two middle values",
                )?;
                rational(&answer)?
            };
            let below = data.iter().filter(|x| **x <= median).count();
            let above = data.iter().filter(|x| **x >= median).count();
            verification = exact(
                2 * below >= n && 2 * above >= n,
                "at least half the values are at or below, and at least half at or above, the median",
            );
        }
        "mode" => {
            title = "Mode";
            let s = sorted(&data);
            let mut counts: Vec<(BigRational, usize)> = Vec::new();
            for x in &s {
                match counts.last_mut() {
                    Some((v, c)) if v == x => *c += 1,
                    _ => counts.push((x.clone(), 1)),
                }
            }
            steps.push(Step::note(
                Item::Text(
                    counts
                        .iter()
                        .map(|(v, c)| {
                            format!("{} appears {c} time(s)", rational_text(v, fractions))
                        })
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
                "Count how often each value appears",
            ));
            let best = counts.iter().map(|(_, c)| *c).max().unwrap_or(0);
            if best == 1 {
                answer =
                    Answer::Items(vec![Item::Text("No mode: every value appears once".into())]);
                verification = exact(true, "every value appears exactly once");
            } else {
                let modes: Vec<BigRational> = counts
                    .iter()
                    .filter(|(_, c)| *c == best)
                    .map(|(v, _)| v.clone())
                    .collect();
                steps.push(Step::note(
                    Item::Text(format!("highest count = {best}")),
                    "The mode is the value (or values) with the highest count",
                ));
                answer = Answer::Items(modes.iter().map(|m| Item::Expr(num(m))).collect());
                let recount = modes
                    .iter()
                    .all(|m| data.iter().filter(|x| *x == m).count() == best)
                    && data
                        .iter()
                        .all(|x| data.iter().filter(|y| *y == x).count() <= best);
                verification = exact(recount, "counts re-checked value by value");
            }
        }
        "var" | "varp" | "stdev" | "stdevp" => {
            let sample = name == "var" || name == "stdev";
            if sample && n < 2 {
                return Err(EvalError::Domain("a sample variance needs at least 2 values (use varp or stdevp for a single value)".into()));
            }
            let total = rational(&reduce(
                &mut steps,
                "sum",
                sum_expr(&exprs),
                "Add all the values",
            )?)?;
            let mean = rational(&reduce(
                &mut steps,
                "mean",
                Expr::over(num(&total), n_expr.clone()),
                "The mean",
            )?)?;
            let squares: Vec<Expr> = data
                .iter()
                .map(|x| Expr::power(Expr::group(Expr::minus(num(x), num(&mean))), Expr::int(2)))
                .collect();
            let ss = rational(&reduce(
                &mut steps,
                "SS",
                sum_expr(&squares),
                "Add the squared deviations from the mean: SS = sum of (x - mean)^2",
            )?)?;
            let divisor = if sample { n - 1 } else { n };
            let note = if sample {
                "Sample variance: divide SS by n - 1"
            } else {
                "Population variance: divide SS by n"
            };
            let variance = rational(&reduce(
                &mut steps,
                "variance",
                Expr::over(num(&ss), Expr::int(divisor as i64)),
                note,
            )?)?;
            // Independent check: (sum of squares - n * mean^2) / divisor.
            let alt = (data.iter().fold(BigRational::zero(), |a, x| a + x * x)
                - &mean * &mean * BigRational::from_integer(n.into()))
                / BigRational::from_integer(divisor.into());
            let ok = alt == variance;
            if name.starts_with("var") {
                title = if sample {
                    "Sample variance"
                } else {
                    "Population variance"
                };
                answer = Answer::Value(Value::exact(variance));
                verification = exact(
                    ok,
                    "variance recomputed as (sum of squares - n * mean^2) / divisor",
                );
            } else {
                title = if sample {
                    "Sample standard deviation"
                } else {
                    "Population standard deviation"
                };
                let root = reduce(
                    &mut steps,
                    "stdev",
                    Expr::call("sqrt", vec![num(&variance)]),
                    "The standard deviation is the square root of the variance",
                )?;
                let squared_ok = match &root {
                    Answer::Value(v) => v.as_rational().is_some_and(|r| r * r == variance),
                    Answer::Symbolic { approx, .. } => {
                        (approx * approx - variance.to_f64().unwrap_or(f64::NAN)).abs()
                            < 1e-9 * (1.0 + variance.to_f64().unwrap_or(0.0).abs())
                    }
                    _ => false,
                };
                answer = root;
                verification = if ok && squared_ok {
                    if matches!(answer, Answer::Symbolic { .. }) {
                        Verification::ApproximatelyChecked(
                            "variance verified exactly; its square root checked numerically".into(),
                        )
                    } else {
                        Verification::Verified(
                            "variance recomputed exactly and the root squares back to it".into(),
                        )
                    }
                } else {
                    Verification::Failed("the variance or its square root did not check out".into())
                };
            }
        }
        "range" => {
            title = "Range";
            let s = sorted(&data);
            steps.push(Step::note(
                Item::Text(format!(
                    "smallest = {}\nlargest = {}",
                    rational_text(&s[0], fractions),
                    rational_text(&s[n - 1], fractions)
                )),
                "Find the smallest and largest values",
            ));
            answer = reduce(
                &mut steps,
                "range",
                Expr::minus(num(&s[n - 1]), num(&s[0])),
                "Range = largest - smallest",
            )?;
            let r = rational(&answer)?;
            let max = data.iter().max().cloned().unwrap_or_default();
            let min = data.iter().min().cloned().unwrap_or_default();
            verification = exact(
                &max - &min == r && !r.is_negative(),
                "maximum and minimum found by a separate scan",
            );
        }
        other => return Err(EvalError::NotImplemented(other.to_string())),
    }
    let input = Item::Expr(Expr::call(name, exprs));
    Ok(steps_solution(
        title,
        input,
        steps,
        answer,
        verification,
        fractions,
    ))
}

fn exact(ok: bool, what: &str) -> Verification {
    if ok {
        Verification::Verified(what.to_string())
    } else {
        Verification::Failed(format!("{what} did not hold"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{ParseOptions, parse};

    fn run_text(s: &str) -> Solution {
        let e = parse(
            s,
            ParseOptions {
                shorthand: true,
                units: false,
            },
        )
        .unwrap();
        let Expr::Call { name, args } = e else {
            panic!("not a call")
        };
        run(&name, &args, true).unwrap()
    }

    fn value(s: &Solution) -> f64 {
        match &s.answer {
            Answer::Value(v) => v.scalar.to_f64(),
            Answer::Symbolic { approx, .. } => *approx,
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn mean_median_sum_range() {
        let s = run_text("mean(2, 4, 4, 4, 5, 5, 7, 9)");
        assert_eq!(value(&s), 5.0);
        assert!(matches!(s.verification, Verification::Verified(_)));
        assert_eq!(value(&run_text("median(7, 1, 3)")), 3.0);
        assert_eq!(value(&run_text("median(1, 2, 3, 4)")), 2.5);
        assert_eq!(value(&run_text("sum(1.5, 2.5, 3)")), 7.0);
        assert_eq!(value(&run_text("range(3, 9, 1)")), 8.0);
        assert_eq!(value(&run_text("mean([1, 2, 3, 4])")), 2.5);
        assert_eq!(value(&run_text("mean(1/2, 1/4)")), 0.375);
    }

    #[test]
    fn variance_and_standard_deviation() {
        let data = "2, 4, 4, 4, 5, 5, 7, 9";
        assert_eq!(value(&run_text(&format!("varp({data})"))), 4.0);
        let s = run_text(&format!("stdevp({data})"));
        assert_eq!(value(&s), 2.0);
        assert!(matches!(s.verification, Verification::Verified(_)));
        let s = run_text(&format!("var({data})"));
        assert!((value(&s) - 32.0 / 7.0).abs() < 1e-12);
        assert!(matches!(s.verification, Verification::Verified(_)));
        let s = run_text("stdev(1, 2, 3, 4)");
        assert!((value(&s) - (5.0f64 / 3.0).sqrt()).abs() < 1e-12);
        assert!(matches!(
            s.verification,
            Verification::ApproximatelyChecked(_)
        ));
    }

    #[test]
    fn mode_cases() {
        let s = run_text("mode(1, 2, 2, 3, 3, 3)");
        let Answer::Items(items) = &s.answer else {
            panic!()
        };
        assert_eq!(items.len(), 1);
        let s = run_text("mode(1, 1, 2, 2, 3)");
        let Answer::Items(items) = &s.answer else {
            panic!()
        };
        assert_eq!(items.len(), 2);
        let s = run_text("mode(1, 2, 3)");
        let Answer::Items(items) = &s.answer else {
            panic!()
        };
        assert!(matches!(&items[0], Item::Text(t) if t.contains("No mode")));
    }

    #[test]
    fn working_shows_each_stage() {
        let s = run_text("var(1, 2, 3, 4)");
        let notes: Vec<String> = s
            .steps
            .iter()
            .filter_map(|st| match &st.op {
                crate::solution::Op::Note(n) => Some(n.clone()),
                _ => None,
            })
            .collect();
        assert!(notes.iter().any(|n| n.contains("squared deviations")));
        assert!(notes.iter().any(|n| n.contains("n - 1")));
    }

    #[test]
    fn rejects_bad_input() {
        let call = |s: &str| {
            let e = parse(s, ParseOptions::default()).unwrap();
            let Expr::Call { name, args } = e else {
                panic!()
            };
            run(&name, &args, true)
        };
        assert!(call("var(5)").is_err());
        assert!(call("mean()").is_err());
        assert!(call("mean(x, 2)").is_err());
        assert_eq!(value(&call("varp(5)").unwrap()), 0.0);
    }
}
