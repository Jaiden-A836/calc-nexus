//! Eigenvalues and eigenvectors of square matrices with exact rational entries.
//!
//! The characteristic polynomial `det(A - λI)` is computed exactly (Faddeev-LeVerrier), its real
//! roots are found by the equation solver (exactly when they are rational or quadratic surds,
//! numerically otherwise), and the eigenvectors of rational eigenvalues come from exact row
//! reduction of `A - λI`. Eigenvalues are checked against the trace and determinant, and each
//! rational eigenvalue is checked by `det(A - λI) = 0` and `A v = λ v`.

use num_rational::BigRational;
use num_traits::{One, ToPrimitive, Zero};

use crate::error::EvalError;
use crate::expr::Expr;
use crate::render::{expr_text, rational_text};
use crate::solution::{Answer, Item, Step, Verification};

use super::equation::{Root, Settings, solve_polynomial, solve_quadratic};
use super::matrix::{Elimination, Mat, Matrices, label, mat_item, vec_item};
use super::poly::{Poly, divide};
use super::rewrite::Rules;

/// The unknown in the characteristic equation.
const LAMBDA: &str = "λ";

/// Coefficients of `det(λI - A)`, lowest power first (monic, degree n), computed exactly.
pub fn characteristic_polynomial(a: &Mat) -> Vec<BigRational> {
    let n = a.rows;
    let zero = BigRational::zero;
    let mut c = vec![zero(); n + 1];
    c[n] = BigRational::one();
    let mut m = Mat::from_rows(vec![vec![zero(); n]; n]);
    for k in 1..=n {
        // M_k = A M_{k-1} + c_{n-k+1} I
        let shifted = a.mul(&m);
        let lead = c[n - k + 1].clone();
        m = Mat::from_rows(
            (0..n)
                .map(|i| {
                    (0..n)
                        .map(|j| {
                            let diag = if i == j { lead.clone() } else { zero() };
                            shifted.at(i, j) + diag
                        })
                        .collect()
                })
                .collect(),
        );
        // c_{n-k} = -tr(A M_k) / k
        let product = a.mul(&m);
        let trace = (0..n).fold(zero(), |t, i| t + product.at(i, i));
        c[n - k] = -trace / BigRational::from_integer(k.into());
    }
    c
}

fn shifted_matrix(a: &Mat, lambda: Option<&BigRational>) -> Mat {
    Mat::from_rows(
        (0..a.rows)
            .map(|i| {
                (0..a.cols)
                    .map(|j| {
                        if i == j {
                            a.at(i, j) - lambda.cloned().unwrap_or_else(BigRational::zero)
                        } else {
                            a.at(i, j).clone()
                        }
                    })
                    .collect()
            })
            .collect(),
    )
}

/// `A - λI` with a symbolic λ, for display.
fn symbolic_shift(a: &Mat) -> Item {
    Item::Matrix(
        (0..a.rows)
            .map(|i| {
                (0..a.cols)
                    .map(|j| {
                        if i == j {
                            if a.at(i, j).is_zero() {
                                Expr::negated(Expr::var(LAMBDA))
                            } else {
                                Expr::minus(Expr::Num(a.at(i, j).clone()), Expr::var(LAMBDA))
                            }
                        } else {
                            Expr::Num(a.at(i, j).clone())
                        }
                    })
                    .collect()
            })
            .collect(),
    )
}

/// How many times `(λ - r)` divides the polynomial.
fn multiplicity(poly: &[BigRational], r: &BigRational) -> usize {
    let linear = [-r.clone(), BigRational::one()];
    let mut current = poly.to_vec();
    let mut count = 0;
    while let Some((quotient, remainder)) = divide(&current, &linear) {
        if !remainder.iter().all(Zero::is_zero) || quotient.is_empty() {
            break;
        }
        count += 1;
        current = quotient;
    }
    count
}

/// A basis of the null space of the matrix whose reduced row echelon form is `rref`.
fn null_space(rref: &Mat, pivots: &[(usize, usize)]) -> Vec<Vec<BigRational>> {
    let pivot_cols: Vec<usize> = pivots.iter().map(|(_, c)| *c).collect();
    (0..rref.cols)
        .filter(|c| !pivot_cols.contains(c))
        .map(|free| {
            let mut v = vec![BigRational::zero(); rref.cols];
            v[free] = BigRational::one();
            for (row, col) in pivots {
                v[*col] = -rref.at(*row, free);
            }
            v
        })
        .collect()
}

fn poly_expr(coefficients: &[BigRational]) -> Expr {
    Poly::from_coefficients(LAMBDA, coefficients).to_expr(Some(LAMBDA))
}

/// Eigenvalues (and, when `vectors`, eigenvectors) of `a`, recorded in the context.
pub fn eigen(
    ctx: &mut Matrices<'_>,
    src: &Expr,
    a: Mat,
    vectors: bool,
    st: &Settings,
) -> Result<(), EvalError> {
    let fractions = ctx.fractions;
    let t = |x: &BigRational| rational_text(x, fractions);
    if a.rows != a.cols {
        return Err(EvalError::Invalid(
            "eigenvalues are defined for square matrices".into(),
        ));
    }
    let n = a.rows;
    ctx.title.get_or_insert_with(|| {
        if vectors {
            "Eigenvalues and eigenvectors".into()
        } else {
            "Eigenvalues".into()
        }
    });
    let name = ctx.name_for(src);
    ctx.steps
        .push(Step::note(label(&name, mat_item(&a)), "The matrix"));

    // The characteristic equation.
    ctx.steps.push(Step::note(
        label(&format!("{name} − {LAMBDA}I"), symbolic_shift(&a)),
        "An eigenvalue λ makes A − λI singular, so det(A − λI) = 0",
    ));
    let poly = characteristic_polynomial(&a);
    let trace = (0..n).fold(BigRational::zero(), |s, i| s + a.at(i, i));
    let note = if n == 2 {
        format!(
            "For a 2 × 2 matrix det(A − λI) = λ² − (trace)λ + (determinant), with trace = {} and determinant = {}",
            t(&trace),
            t(&(a.at(0, 0) * a.at(1, 1) - a.at(0, 1) * a.at(1, 0)))
        )
    } else if n == 1 {
        "For a 1 × 1 matrix the eigenvalue is its only entry".into()
    } else {
        "Expand det(A − λI) exactly (Faddeev–LeVerrier recurrence on the entries of A)".into()
    };
    let p_expr = poly_expr(&poly);
    ctx.steps.push(Step::note(
        Item::Text(format!("det(A − λI) = {}", expr_text(&p_expr, fractions))),
        note,
    ));
    // Independent check of the polynomial: its constant term is (−1)^n det(A).
    let det = a.det_laplace_checked();
    let sign = if n.is_multiple_of(2) {
        BigRational::one()
    } else {
        -BigRational::one()
    };
    ctx.ok(
        det.is_none_or(|d| d * sign == poly[0]),
        "the constant term of the characteristic polynomial equals (−1)^n det(A)",
    );
    ctx.ok(
        poly[n - 1] == -trace.clone(),
        "the λ^(n−1) coefficient equals −trace(A)",
    );

    // Roots of the characteristic polynomial.
    ctx.steps.push(Step::note(
        Item::Text(format!("{} = 0", expr_text(&p_expr, fractions))),
        "Solve the characteristic equation for λ",
    ));
    let rules = Rules {
        expand: true,
        fractions,
    };
    let zero = Expr::int(0);
    let (mut roots, mut notices) = match n {
        1 => (vec![Root::Rational(a.at(0, 0).clone())], Vec::new()),
        2 => solve_quadratic(&mut ctx.steps, p_expr, zero, LAMBDA, rules, st)?,
        _ => solve_polynomial(&mut ctx.steps, p_expr, zero, LAMBDA, rules, st)?,
    };
    roots.sort_by(|x, y| x.to_f64().total_cmp(&y.to_f64()));
    roots.dedup_by(|x, y| (x.to_f64() - y.to_f64()).abs() < 1e-9);

    // Multiplicities (known exactly for rational eigenvalues).
    let mult: Vec<Option<usize>> = roots
        .iter()
        .map(|r| match r {
            Root::Rational(q) => Some(multiplicity(&poly, q)),
            _ => None,
        })
        .collect();
    let counted: usize = mult.iter().map(|m| m.unwrap_or(1)).sum();
    if roots.is_empty() {
        notices.retain(|n| n.starts_with("Complex solutions"));
        notices.push("This matrix has no real eigenvalues; its eigenvalues are complex.".into());
    } else if counted < n {
        notices.push(format!(
            "{} of the {n} eigenvalues (counted with multiplicity) are complex and not shown.",
            n - counted
        ));
    }
    notices.retain(|m| !m.starts_with("Complex solutions") || roots.is_empty());

    // Eigenvalue checks that do not use the polynomial's roots-finding path.
    let all_real = counted == n && roots.iter().all(|r| !matches!(r, Root::Numeric(_)));
    if counted == n {
        let sum: f64 = roots
            .iter()
            .zip(&mult)
            .map(|(r, m)| r.to_f64() * m.unwrap_or(1) as f64)
            .sum();
        let product: f64 = roots
            .iter()
            .zip(&mult)
            .map(|(r, m)| r.to_f64().powi(m.unwrap_or(1) as i32))
            .product();
        let close = |x: f64, y: f64| (x - y).abs() <= 1e-8 * (1.0 + x.abs().max(y.abs()));
        let det_f = a
            .det_laplace_checked()
            .map(|d| d.to_f64().unwrap_or(f64::NAN));
        let ok = close(sum, trace.to_f64().unwrap_or(f64::NAN))
            && det_f.is_none_or(|d| close(product, d));
        ctx.checks.push(if !ok {
            Verification::Failed("the eigenvalues do not add up to the trace / multiply to the determinant".into())
        } else if all_real {
            Verification::Verified("the eigenvalues add up to the trace and multiply to the determinant".into())
        } else {
            Verification::ApproximatelyChecked("the eigenvalues add up to the trace and multiply to the determinant (floating point)".into())
        });
    }
    for r in roots.iter().filter_map(|r| match r {
        Root::Rational(q) => Some(q),
        _ => None,
    }) {
        let singular = shifted_matrix(&a, Some(r));
        if n <= 8 {
            ctx.ok(
                singular.det_laplace().is_zero(),
                &format!("det(A − λI) = 0 for λ = {}", t(r)),
            );
        }
    }

    // Eigenvectors for rational eigenvalues.
    let mut lines: Vec<Item> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for (root, m) in roots.iter().zip(&mult) {
        let value = expr_text(&root.to_expr(), fractions);
        let multiplicity_text = m.map_or(String::new(), |m| {
            format!("   (algebraic multiplicity {m})")
        });
        if !matches!(root, Root::Numeric(_)) {
            lines.push(Item::Text(format!("{LAMBDA} = {value}{multiplicity_text}")));
        }
        if !matches!(root, Root::Rational(_)) {
            lines.push(Item::Approx {
                label: Some(LAMBDA.into()),
                value: root.to_f64(),
                unit: None,
            });
        }
        if !vectors {
            continue;
        }
        let Root::Rational(r) = root else {
            skipped.push(value);
            continue;
        };
        let shifted = shifted_matrix(&a, Some(r));
        ctx.steps.push(Step::note(
            label(&format!("{name} − ({})I", t(r)), mat_item(&shifted)),
            format!(
                "For {LAMBDA} = {}: find the vectors v with (A − λI)v = 0",
                t(r)
            ),
        ));
        let mut elimination = Elimination::new(shifted.clone(), None);
        elimination.run(&mut ctx.steps, true, fractions);
        let basis = null_space(&elimination.m, &elimination.pivots);
        if basis.is_empty() {
            return Err(EvalError::Invalid(
                "internal error: an eigenvalue produced no eigenvector".into(),
            ));
        }
        for (k, v) in basis.iter().enumerate() {
            ctx.steps.push(Step::note(
                label(&format!("v{}", k + 1), vec_item(v)),
                if k == 0 {
                    format!("Set each free variable to 1 in turn and read off the pivot variables: an eigenvector for {LAMBDA} = {}", t(r))
                } else {
                    format!("Another independent eigenvector for {LAMBDA} = {}", t(r))
                },
            ));
            // A v = λ v, multiplied out exactly.
            let column = Mat::from_rows(v.iter().map(|x| vec![x.clone()]).collect());
            let scaled = column.map(|x| x * r);
            ctx.ok(
                a.mul(&column) == scaled,
                &format!(
                    "A v = {LAMBDA} v for the eigenvector of {LAMBDA} = {}",
                    t(r)
                ),
            );
            lines.push(Item::Text(format!(
                "   eigenvector v{} = {}",
                k + 1,
                expr_text(
                    &Expr::Vector(v.iter().map(|x| Expr::Num(x.clone())).collect()),
                    fractions
                )
            )));
        }
        if let Some(m) = m
            && basis.len() < *m
        {
            notices.push(format!(
                "{LAMBDA} = {} has algebraic multiplicity {m} but only {} independent eigenvector(s), so the matrix is not diagonalizable.",
                t(r),
                basis.len()
            ));
        }
    }
    if !skipped.is_empty() {
        notices.push(format!(
            "Eigenvectors for {LAMBDA} = {} are not computed: they need arithmetic with irrational numbers.",
            skipped.join(", ")
        ));
    }
    if lines.is_empty() {
        lines.push(Item::Text("No real eigenvalues".into()));
    }
    ctx.answer_override = Some(Answer::Items(lines));
    ctx.extra_notices.extend(notices);
    Ok(())
}
