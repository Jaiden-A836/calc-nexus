//! Matrices, vectors and linear systems over the rationals, with every row
//! operation and intermediate matrix shown.

use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

use crate::config::Angle;
use crate::error::EvalError;
use crate::expr::{BinOp, Expr};
use crate::render::rational_text;
use crate::solution::{Answer, Item, Layout, Solution, Step, Verification};
use crate::value::Value;

use super::algebra::{push_reduction, steps_solution};
use super::arithmetic::{Env, simplify as reduce_arithmetic};
use super::equation::split_square;
use super::poly::Poly;

/// Largest matrix dimension accepted.
const MAX_DIM: usize = 12;
/// Largest dimension for which the independent Laplace expansion is used.
const LAPLACE_LIMIT: usize = 8;
const MAX_POWER: i64 = 100;
/// Eigenvalue problems above this size are refused (the characteristic polynomial grows fast).
const MAX_EIGEN_DIM: usize = 8;

#[derive(Debug, Clone, PartialEq)]
pub struct Mat {
    pub rows: usize,
    pub cols: usize,
    data: Vec<BigRational>,
}

fn q(n: i64) -> BigRational {
    BigRational::from_integer(n.into())
}

impl Mat {
    pub fn from_rows(rows: Vec<Vec<BigRational>>) -> Mat {
        let cols = rows.first().map_or(0, Vec::len);
        Mat {
            rows: rows.len(),
            cols,
            data: rows.into_iter().flatten().collect(),
        }
    }

    pub fn identity(n: usize) -> Mat {
        Mat::from_rows(
            (0..n)
                .map(|i| (0..n).map(|j| if i == j { q(1) } else { q(0) }).collect())
                .collect(),
        )
    }

    pub fn at(&self, r: usize, c: usize) -> &BigRational {
        &self.data[r * self.cols + c]
    }

    fn at_mut(&mut self, r: usize, c: usize) -> &mut BigRational {
        &mut self.data[r * self.cols + c]
    }

    pub fn row(&self, r: usize) -> &[BigRational] {
        &self.data[r * self.cols..(r + 1) * self.cols]
    }

    pub fn to_rows(&self) -> Vec<Vec<BigRational>> {
        (0..self.rows).map(|r| self.row(r).to_vec()).collect()
    }

    pub fn map(&self, f: impl Fn(&BigRational) -> BigRational) -> Mat {
        Mat {
            rows: self.rows,
            cols: self.cols,
            data: self.data.iter().map(f).collect(),
        }
    }

    pub fn transpose(&self) -> Mat {
        Mat::from_rows(
            (0..self.cols)
                .map(|c| (0..self.rows).map(|r| self.at(r, c).clone()).collect())
                .collect(),
        )
    }

    pub fn mul(&self, o: &Mat) -> Mat {
        Mat::from_rows(
            (0..self.rows)
                .map(|i| {
                    (0..o.cols)
                        .map(|j| {
                            (0..self.cols).fold(BigRational::zero(), |acc, k| {
                                acc + self.at(i, k) * o.at(k, j)
                            })
                        })
                        .collect()
                })
                .collect(),
        )
    }

    pub fn zip(&self, o: &Mat, f: impl Fn(&BigRational, &BigRational) -> BigRational) -> Mat {
        Mat {
            rows: self.rows,
            cols: self.cols,
            data: self
                .data
                .iter()
                .zip(&o.data)
                .map(|(a, b)| f(a, b))
                .collect(),
        }
    }

    pub fn augment(&self, o: &Mat) -> Mat {
        Mat::from_rows(
            (0..self.rows)
                .map(|r| self.row(r).iter().chain(o.row(r)).cloned().collect())
                .collect(),
        )
    }

    /// Determinant by Laplace expansion along the first row (the independent check).
    /// The determinant by cofactor expansion, for matrices small enough to expand.
    pub fn det_laplace_checked(&self) -> Option<BigRational> {
        (self.rows == self.cols && self.rows <= LAPLACE_LIMIT).then(|| self.det_laplace())
    }

    pub fn det_laplace(&self) -> BigRational {
        match self.rows {
            0 => q(1),
            1 => self.at(0, 0).clone(),
            _ => (0..self.cols)
                .filter(|c| !self.at(0, *c).is_zero())
                .map(|c| {
                    let minor = Mat::from_rows(
                        (1..self.rows)
                            .map(|r| {
                                (0..self.cols)
                                    .filter(|j| *j != c)
                                    .map(|j| self.at(r, j).clone())
                                    .collect()
                            })
                            .collect(),
                    );
                    let sign = if c % 2 == 0 { q(1) } else { q(-1) };
                    sign * self.at(0, c) * minor.det_laplace()
                })
                .fold(BigRational::zero(), |a, b| a + b),
        }
    }

    /// Rank via the transpose, using plain elimination (independent of the narrated one).
    pub fn rank(&self) -> usize {
        let mut m = self.clone();
        let (mut row, mut rank) = (0, 0);
        for col in 0..m.cols {
            let Some(p) = (row..m.rows).find(|r| !m.at(*r, col).is_zero()) else {
                continue;
            };
            for c in 0..m.cols {
                let tmp = m.at(row, c).clone();
                *m.at_mut(row, c) = m.at(p, c).clone();
                *m.at_mut(p, c) = tmp;
            }
            for r in (row + 1)..m.rows {
                let f = m.at(r, col) / m.at(row, col);
                for c in 0..m.cols {
                    let v = m.at(r, c) - &f * m.at(row, c);
                    *m.at_mut(r, c) = v;
                }
            }
            row += 1;
            rank += 1;
            if row == m.rows {
                break;
            }
        }
        rank
    }

    /// Entries as expressions, with an optional `|` column after `bar` columns.
    pub fn items(&self, bar: Option<usize>) -> Vec<Vec<Expr>> {
        (0..self.rows)
            .map(|r| {
                let mut out = Vec::new();
                for c in 0..self.cols {
                    if bar == Some(c) {
                        out.push(Expr::var("|"));
                    }
                    out.push(Expr::Num(self.at(r, c).clone()));
                }
                out
            })
            .collect()
    }
}

/// A value in a matrix expression.
#[derive(Debug, Clone, PartialEq)]
pub enum MVal {
    Scalar(BigRational),
    Vector(Vec<BigRational>),
    Matrix(Mat),
}

pub fn exact_value(e: &Expr) -> Result<BigRational, EvalError> {
    if let Expr::Num(n) = e {
        return Ok(n.clone());
    }
    let reduced = reduce_arithmetic(
        e,
        &Env {
            angle: Angle::Degrees,
            auto: false,
        },
    )?;
    match reduced.answer {
        Answer::Value(v) => v
            .as_rational()
            .cloned()
            .ok_or_else(|| EvalError::Unsupported("matrix and vector entries must be exact plain numbers".into())),
        _ => Err(EvalError::Unsupported("matrix and vector entries must be exact plain numbers (no symbols, roots or constants)".into())),
    }
}

fn mat_from_expr(rows: &[Vec<Expr>]) -> Result<Mat, EvalError> {
    if rows.len() > MAX_DIM || rows.first().is_some_and(|r| r.len() > MAX_DIM) {
        return Err(EvalError::Unsupported(format!(
            "matrices up to {MAX_DIM} x {MAX_DIM} are supported"
        )));
    }
    let data: Result<Vec<Vec<BigRational>>, _> = rows
        .iter()
        .map(|r| r.iter().map(exact_value).collect())
        .collect();
    Ok(Mat::from_rows(data?))
}

pub(super) fn vec_item(v: &[BigRational]) -> Item {
    Item::Expr(Expr::Vector(
        v.iter().map(|x| Expr::Num(x.clone())).collect(),
    ))
}

pub(super) fn mat_item(m: &Mat) -> Item {
    Item::Matrix(m.items(None))
}

fn val_item(v: &MVal) -> Item {
    match v {
        MVal::Scalar(s) => Item::Expr(Expr::Num(s.clone())),
        MVal::Vector(x) => vec_item(x),
        MVal::Matrix(m) => mat_item(m),
    }
}

pub(super) fn label(name: &str, item: Item) -> Item {
    Item::Labeled(format!("{name} = "), Box::new(item))
}

/// Combines several checks: the weakest result wins.
pub fn combine(checks: Vec<Verification>) -> Verification {
    let mut exact = 0;
    let mut details: Vec<String> = Vec::new();
    let mut approx = Vec::new();
    for c in checks {
        match c {
            Verification::Failed(w) => return Verification::Failed(w),
            Verification::Verified(d) => {
                exact += 1;
                if !details.contains(&d) {
                    details.push(d);
                }
            }
            Verification::ApproximatelyChecked(d) => approx.push(d),
            Verification::Unverified(_) => {}
        }
    }
    if let Some(d) = approx.first() {
        Verification::ApproximatelyChecked(d.clone())
    } else if exact > 0 {
        Verification::Verified(details.join("; "))
    } else {
        Verification::Unverified("no independent check was available".into())
    }
}

pub struct Matrices<'a> {
    pub vars: &'a super::Variables,
    pub fractions: bool,
    pub steps: Vec<Step>,
    pub checks: Vec<Verification>,
    /// Display names for operands, assigned as they appear.
    names: Vec<String>,
    /// Exact symbolic form for an answer that needs a root, with its approximation.
    pub symbolic: Option<(Expr, f64)>,
    pub title: Option<String>,
    pub angle: Angle,
    /// Replaces the default answer for results that are not a plain value.
    pub answer_override: Option<Answer>,
    /// Notices to show under the answer.
    pub extra_notices: Vec<String>,
}

impl<'a> Matrices<'a> {
    pub fn new(vars: &'a super::Variables, fractions: bool) -> Self {
        Matrices {
            vars,
            fractions,
            steps: Vec::new(),
            checks: Vec::new(),
            names: Vec::new(),
            symbolic: None,
            title: None,
            angle: Angle::Degrees,
            answer_override: None,
            extra_notices: Vec::new(),
        }
    }

    pub(super) fn name_for(&mut self, e: &Expr) -> String {
        if let Expr::Ident(n) = e {
            return n.clone();
        }
        let name = ["A", "B", "C", "D"].get(self.names.len()).map_or_else(
            || format!("M{}", self.names.len() + 1),
            |s| (*s).to_string(),
        );
        self.names.push(name.clone());
        name
    }

    pub(super) fn ok(&mut self, ok: bool, what: &str) {
        self.checks.push(if ok {
            Verification::Verified(what.to_string())
        } else {
            Verification::Failed(format!("{what} did not hold"))
        });
    }

    fn mat_of(&mut self, e: &Expr) -> Result<Mat, EvalError> {
        match self.eval(e)? {
            MVal::Matrix(m) => Ok(m),
            MVal::Vector(v) => Ok(Mat::from_rows(v.into_iter().map(|x| vec![x]).collect())),
            MVal::Scalar(_) => Err(EvalError::Invalid("expected a matrix".into())),
        }
    }

    fn vec_of(&mut self, e: &Expr) -> Result<Vec<BigRational>, EvalError> {
        match self.eval(e)? {
            MVal::Vector(v) => Ok(v),
            MVal::Matrix(m) if m.cols == 1 => Ok((0..m.rows).map(|r| m.at(r, 0).clone()).collect()),
            MVal::Matrix(m) if m.rows == 1 => Ok(m.row(0).to_vec()),
            _ => Err(EvalError::Invalid(
                "expected a vector such as [1, 2, 3]".into(),
            )),
        }
    }

    fn scalar_of(&mut self, e: &Expr) -> Result<BigRational, EvalError> {
        match self.eval(e)? {
            MVal::Scalar(s) => Ok(s),
            _ => Err(EvalError::Invalid("expected a number".into())),
        }
    }

    /// Evaluates an expression made of matrices, vectors and numbers.
    pub fn eval(&mut self, e: &Expr) -> Result<MVal, EvalError> {
        match e {
            Expr::Matrix(rows) => Ok(MVal::Matrix(mat_from_expr(rows)?)),
            Expr::Vector(items) => {
                if items.len() > MAX_DIM * 4 {
                    return Err(EvalError::Unsupported("vector is too long".into()));
                }
                Ok(MVal::Vector(
                    items.iter().map(exact_value).collect::<Result<_, _>>()?,
                ))
            }
            Expr::Ident(name) if self.vars.contains_key(name) => {
                let stored = self.vars[name].clone();
                self.eval(&stored)
            }
            Expr::Group(inner) => self.eval(inner),
            Expr::Neg(inner) => {
                let v = self.eval(inner)?;
                self.scale(&q(-1), v, inner)
            }
            Expr::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs),
            Expr::Call { name, args } => self.call(name, args, e),
            other
                if !other.any(|x| matches!(x, Expr::Matrix(_) | Expr::Vector(_)))
                    && other.variables().iter().all(|v| self.vars.contains_key(v)) =>
            {
                Ok(MVal::Scalar(exact_value(other)?))
            }
            _ => Err(EvalError::Unsupported(
                "this expression cannot be evaluated with vectors and matrices".into(),
            )),
        }
    }

    fn scale(&mut self, k: &BigRational, v: MVal, src: &Expr) -> Result<MVal, EvalError> {
        match v {
            MVal::Scalar(s) => Ok(MVal::Scalar(s * k)),
            MVal::Vector(x) => {
                let out: Vec<_> = x.iter().map(|a| a * k).collect();
                let name = self.name_for(src);
                self.steps.push(Step::note(
                    Item::Expr(Expr::Vector(
                        x.iter()
                            .map(|a| Expr::times(Expr::Num(k.clone()), Expr::Num(a.clone())))
                            .collect(),
                    )),
                    format!(
                        "Multiply each component of {name} by {}",
                        rational_text(k, self.fractions)
                    ),
                ));
                self.steps.push(Step::note(vec_item(&out), "Multiply out"));
                let ok = x.iter().zip(&out).all(|(a, b)| k.is_zero() || b / k == *a);
                self.ok(ok, "scaling checked by dividing back");
                Ok(MVal::Vector(out))
            }
            MVal::Matrix(m) => {
                let out = m.map(|a| a * k);
                let name = self.name_for(src);
                let shown = Mat::from_rows(m.to_rows());
                self.steps.push(Step::note(
                    Item::Matrix(
                        (0..shown.rows)
                            .map(|r| {
                                shown
                                    .row(r)
                                    .iter()
                                    .map(|a| {
                                        Expr::times(Expr::Num(k.clone()), Expr::Num(a.clone()))
                                    })
                                    .collect()
                            })
                            .collect(),
                    ),
                    format!(
                        "Multiply every entry of {name} by {}",
                        rational_text(k, self.fractions)
                    ),
                ));
                self.steps.push(Step::note(mat_item(&out), "Multiply out"));
                let ok = k.is_zero() || out.map(|a| a / k) == m;
                self.ok(ok, "scaling checked by dividing back");
                Ok(MVal::Matrix(out))
            }
        }
    }

    fn binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr) -> Result<MVal, EvalError> {
        let (a, b) = (self.eval(lhs)?, self.eval(rhs)?);
        match (op, a, b) {
            (_, MVal::Scalar(x), MVal::Scalar(y)) => {
                let e = Expr::binary(op, Expr::Num(x), Expr::Num(y));
                Ok(MVal::Scalar(exact_value(&e)?))
            }
            (BinOp::Add | BinOp::Sub, MVal::Matrix(x), MVal::Matrix(y)) => {
                if (x.rows, x.cols) != (y.rows, y.cols) {
                    return Err(EvalError::Invalid(format!(
                        "cannot {} a {} x {} matrix and a {} x {} matrix; the sizes must match",
                        if op == BinOp::Add { "add" } else { "subtract" },
                        x.rows,
                        x.cols,
                        y.rows,
                        y.cols
                    )));
                }
                let add = op == BinOp::Add;
                let (na, nb) = (self.name_for(lhs), self.name_for(rhs));
                self.steps
                    .push(Step::section("Matrices", Item::Text(String::new())));
                self.steps.pop();
                self.steps
                    .push(Step::note(label(&na, mat_item(&x)), "First matrix"));
                self.steps
                    .push(Step::note(label(&nb, mat_item(&y)), "Second matrix"));
                let shown = Item::Matrix(
                    (0..x.rows)
                        .map(|r| {
                            (0..x.cols)
                                .map(|c| {
                                    Expr::binary(
                                        op,
                                        Expr::Num(x.at(r, c).clone()),
                                        Expr::Num(y.at(r, c).clone()),
                                    )
                                })
                                .collect()
                        })
                        .collect(),
                );
                self.steps.push(Step::note(
                    shown,
                    format!("{} matching entries", if add { "Add" } else { "Subtract" }),
                ));
                let out = x.zip(&y, |p, r| if add { p + r } else { p - r });
                self.steps
                    .push(Step::note(mat_item(&out), "Work out each entry"));
                let back = if add {
                    out.zip(&y, |p, r| p - r)
                } else {
                    out.zip(&y, |p, r| p + r)
                };
                self.ok(back == x, "result checked by undoing the operation");
                Ok(MVal::Matrix(out))
            }
            (BinOp::Add | BinOp::Sub, MVal::Vector(x), MVal::Vector(y)) => {
                if x.len() != y.len() {
                    return Err(EvalError::Invalid(
                        "vectors must have the same length".into(),
                    ));
                }
                let add = op == BinOp::Add;
                let shown = Expr::Vector(
                    x.iter()
                        .zip(&y)
                        .map(|(p, r)| Expr::binary(op, Expr::Num(p.clone()), Expr::Num(r.clone())))
                        .collect(),
                );
                self.steps.push(Step::note(
                    Item::Expr(shown),
                    format!(
                        "{} matching components",
                        if add { "Add" } else { "Subtract" }
                    ),
                ));
                let out: Vec<_> = x
                    .iter()
                    .zip(&y)
                    .map(|(p, r)| if add { p + r } else { p - r })
                    .collect();
                self.steps
                    .push(Step::note(vec_item(&out), "Work out each component"));
                let ok = out
                    .iter()
                    .zip(&y)
                    .zip(&x)
                    .all(|((o, r), p)| if add { o - r == *p } else { o + r == *p });
                self.ok(ok, "result checked by undoing the operation");
                Ok(MVal::Vector(out))
            }
            (BinOp::Mul, MVal::Scalar(k), v @ (MVal::Vector(_) | MVal::Matrix(_))) => {
                self.scale(&k, v, rhs)
            }
            (BinOp::Mul, v @ (MVal::Vector(_) | MVal::Matrix(_)), MVal::Scalar(k)) => {
                self.scale(&k, v, lhs)
            }
            (BinOp::Div, v @ (MVal::Vector(_) | MVal::Matrix(_)), MVal::Scalar(k)) => {
                if k.is_zero() {
                    return Err(EvalError::DivisionByZero);
                }
                self.scale(&k.recip(), v, lhs)
            }
            (BinOp::Mul, MVal::Matrix(x), MVal::Matrix(y)) => self.matmul(lhs, rhs, x, y),
            (BinOp::Mul, MVal::Matrix(x), MVal::Vector(v)) => {
                let col = Mat::from_rows(v.into_iter().map(|a| vec![a]).collect());
                match self.matmul(lhs, rhs, x, col)? {
                    MVal::Matrix(m) => Ok(MVal::Vector(
                        (0..m.rows).map(|r| m.at(r, 0).clone()).collect(),
                    )),
                    other => Ok(other),
                }
            }
            (BinOp::Pow, MVal::Matrix(x), MVal::Scalar(n)) => self.matpow(lhs, x, &n),
            (BinOp::Mul, MVal::Vector(_), MVal::Vector(_)) => Err(EvalError::Invalid(
                "use dot(u, v) or cross(u, v) to multiply two vectors".into(),
            )),
            _ => Err(EvalError::Invalid(
                "these operands cannot be combined (check sizes and types)".into(),
            )),
        }
    }

    fn matmul(&mut self, lhs: &Expr, rhs: &Expr, x: Mat, y: Mat) -> Result<MVal, EvalError> {
        if x.cols != y.rows {
            return Err(EvalError::Invalid(format!(
                "cannot multiply a {} x {} matrix by a {} x {} matrix: the columns of the first ({}) must equal the rows of the second ({})",
                x.rows, x.cols, y.rows, y.cols, x.cols, y.rows
            )));
        }
        let (na, nb) = (self.name_for(lhs), self.name_for(rhs));
        self.steps
            .push(Step::note(label(&na, mat_item(&x)), "First matrix"));
        self.steps
            .push(Step::note(label(&nb, mat_item(&y)), "Second matrix"));
        let entries = Item::Matrix(
            (0..x.rows)
                .map(|i| {
                    (0..y.cols)
                        .map(|j| {
                            (1..x.cols).fold(
                                Expr::times(
                                    Expr::Num(x.at(i, 0).clone()),
                                    Expr::Num(y.at(0, j).clone()),
                                ),
                                |acc, k| {
                                    Expr::plus(
                                        acc,
                                        Expr::times(
                                            Expr::Num(x.at(i, k).clone()),
                                            Expr::Num(y.at(k, j).clone()),
                                        ),
                                    )
                                },
                            )
                        })
                        .collect()
                })
                .collect(),
        );
        self.steps.push(Step::note(
            entries,
            "Each entry is a row of the first matrix times a column of the second",
        ));
        let out = x.mul(&y);
        self.steps
            .push(Step::note(mat_item(&out), "Work out each entry"));
        // Independent check: (B^T A^T)^T = A B.
        let ok = y.transpose().mul(&x.transpose()).transpose() == out;
        self.ok(ok, "product checked as (B^T A^T)^T");
        Ok(MVal::Matrix(out))
    }

    fn matpow(&mut self, lhs: &Expr, x: Mat, n: &BigRational) -> Result<MVal, EvalError> {
        if x.rows != x.cols {
            return Err(EvalError::Invalid(
                "only square matrices can be raised to a power".into(),
            ));
        }
        let k = n
            .is_integer()
            .then(|| n.to_integer().to_i64())
            .flatten()
            .filter(|k| (-MAX_POWER..=MAX_POWER).contains(k))
            .ok_or_else(|| {
                EvalError::Unsupported(format!(
                    "matrix powers must be whole numbers from -{MAX_POWER} to {MAX_POWER}"
                ))
            })?;
        // A negative power is the inverse raised to the positive power.
        let (x, k) = if k < 0 {
            (self.inverse(lhs, x)?, -k)
        } else {
            (x, k)
        };
        let name = self.name_for(lhs);
        self.steps.push(Step::note(
            label(&name, mat_item(&x)),
            format!("Raise {name} to the power {k}"),
        ));
        let mut acc = Mat::identity(x.rows);
        for i in 1..=k {
            acc = acc.mul(&x);
            if k > 1 {
                self.steps.push(Step::note(
                    mat_item(&acc),
                    format!("{name}^{i} = {name}^{} * {name}", i - 1),
                ));
            }
        }
        if k == 0 {
            self.steps.push(Step::note(
                mat_item(&acc),
                "Any square matrix to the power 0 is the identity",
            ));
        }
        // Independent check: binary exponentiation.
        let (mut result, mut base, mut e) = (Mat::identity(x.rows), x.clone(), k);
        while e > 0 {
            if e % 2 == 1 {
                result = result.mul(&base);
            }
            base = base.mul(&base);
            e /= 2;
        }
        self.ok(result == acc, "power checked by repeated squaring");
        Ok(MVal::Matrix(acc))
    }

    fn call(&mut self, name: &str, args: &[Expr], whole: &Expr) -> Result<MVal, EvalError> {
        let need = |n: usize| -> Result<(), EvalError> {
            if args.len() == n {
                Ok(())
            } else {
                Err(EvalError::Invalid(format!(
                    "{name} expects {n} argument(s), got {}",
                    args.len()
                )))
            }
        };
        match name {
            "det" => {
                need(1)?;
                let m = self.mat_of(&args[0])?;
                self.title.get_or_insert_with(|| "Determinant".into());
                self.determinant(&args[0], m).map(MVal::Scalar)
            }
            "transpose" => {
                need(1)?;
                let m = self.mat_of(&args[0])?;
                self.title.get_or_insert_with(|| "Transpose".into());
                let na = self.name_for(&args[0]);
                self.steps
                    .push(Step::note(label(&na, mat_item(&m)), "The matrix"));
                let t = m.transpose();
                self.steps.push(Step::note(
                    mat_item(&t),
                    "Swap rows and columns: entry (i, j) becomes entry (j, i)",
                ));
                self.ok(t.transpose() == m, "transposing twice gives the original");
                Ok(MVal::Matrix(t))
            }
            "inv" => {
                need(1)?;
                let m = self.mat_of(&args[0])?;
                self.title.get_or_insert_with(|| "Inverse".into());
                self.inverse(&args[0], m).map(MVal::Matrix)
            }
            "rref" | "ref" => {
                need(1)?;
                let m = self.mat_of(&args[0])?;
                self.title.get_or_insert_with(|| {
                    if name == "rref" {
                        "Reduced row echelon form".into()
                    } else {
                        "Row echelon form".into()
                    }
                });
                let na = self.name_for(&args[0]);
                self.steps
                    .push(Step::note(label(&na, mat_item(&m)), "The matrix"));
                let mut elim = Elimination::new(m.clone(), None);
                elim.run(&mut self.steps, name == "rref", self.fractions);
                self.check_row_space(&m, &elim.m, name == "rref");
                Ok(MVal::Matrix(elim.m))
            }
            "rank" => {
                need(1)?;
                let m = self.mat_of(&args[0])?;
                self.title.get_or_insert_with(|| "Rank".into());
                let na = self.name_for(&args[0]);
                self.steps
                    .push(Step::note(label(&na, mat_item(&m)), "The matrix"));
                let mut elim = Elimination::new(m.clone(), None);
                elim.run(&mut self.steps, false, self.fractions);
                let rank = elim.pivots.len();
                self.steps.push(Step::note(
                    Item::Text(format!("rank = number of pivots = {rank}")),
                    "Count the non-zero rows (pivots) of the echelon form",
                ));
                self.ok(
                    m.transpose().rank() == rank && m.rank() == rank,
                    "rank checked on the matrix and its transpose",
                );
                Ok(MVal::Scalar(q(rank as i64)))
            }
            "eigenvalues" | "eigenvectors" | "eig" => {
                need(1)?;
                let m = self.mat_of(&args[0])?;
                if m.rows > MAX_EIGEN_DIM {
                    return Err(EvalError::Invalid(format!(
                        "eigenvalues are limited to matrices up to {MAX_EIGEN_DIM} x {MAX_EIGEN_DIM}"
                    )));
                }
                let settings = super::equation::Settings {
                    fractions: self.fractions,
                    angle: self.angle,
                };
                super::eigen::eigen(self, &args[0], m, name != "eigenvalues", &settings)?;
                Ok(MVal::Scalar(BigRational::zero()))
            }
            "trace" => {
                need(1)?;
                let m = self.mat_of(&args[0])?;
                if m.rows != m.cols {
                    return Err(EvalError::Invalid(
                        "the trace is defined for square matrices".into(),
                    ));
                }
                self.title.get_or_insert_with(|| "Trace".into());
                let sum = (1..m.rows).fold(Expr::Num(m.at(0, 0).clone()), |acc, i| {
                    Expr::plus(acc, Expr::Num(m.at(i, i).clone()))
                });
                let na = self.name_for(&args[0]);
                self.steps
                    .push(Step::note(label(&na, mat_item(&m)), "The matrix"));
                let value =
                    self.reduce_labeled("trace", sum, "Add the entries on the main diagonal")?;
                self.ok(
                    (0..m.rows).fold(BigRational::zero(), |a, i| a + m.at(i, i)) == value,
                    "trace summed again",
                );
                Ok(MVal::Scalar(value))
            }
            "identity" => {
                need(1)?;
                let n = self.scalar_of(&args[0])?;
                let n = n
                    .is_integer()
                    .then(|| n.to_integer().to_usize())
                    .flatten()
                    .filter(|n| (1..=MAX_DIM).contains(n))
                    .ok_or_else(|| {
                        EvalError::Invalid(format!(
                            "identity(n) needs a whole number from 1 to {MAX_DIM}"
                        ))
                    })?;
                self.title.get_or_insert_with(|| "Identity matrix".into());
                let m = Mat::identity(n);
                self.steps.push(Step::note(
                    mat_item(&m),
                    "Ones on the diagonal, zeros elsewhere",
                ));
                Ok(MVal::Matrix(m))
            }
            "linsolve" => {
                need(2)?;
                let a = self.mat_of(&args[0])?;
                let b = self.vec_of(&args[1])?;
                self.title
                    .get_or_insert_with(|| "Solve a matrix equation A x = b".into());
                self.linsolve(&args[0], a, b)
            }
            "dot" | "cross" | "mag" | "norm" | "angle" | "proj" | "unit" => {
                self.vector_call(name, args, whole)
            }
            other => Err(EvalError::NotImplemented(other.to_string())),
        }
    }

    /// Reduces a numeric expression and records it as `label = ...` steps.
    fn reduce_labeled(
        &mut self,
        name: &str,
        expr: Expr,
        lead: &str,
    ) -> Result<BigRational, EvalError> {
        let label_expr = Expr::var(name);
        self.steps.push(Step::note(
            Item::Equation(label_expr.clone(), expr.clone()),
            lead,
        ));
        let reduced = reduce_arithmetic(
            &expr,
            &Env {
                angle: Angle::Degrees,
                auto: false,
            },
        )?;
        push_reduction(
            &mut self.steps,
            &label_expr,
            &expr,
            reduced.steps,
            self.fractions,
        );
        match reduced.answer {
            Answer::Value(v) => v
                .as_rational()
                .cloned()
                .ok_or_else(|| EvalError::Invalid("expected an exact number".into())),
            _ => Err(EvalError::Invalid("expected an exact number".into())),
        }
    }

    fn determinant(&mut self, src: &Expr, m: Mat) -> Result<BigRational, EvalError> {
        if m.rows != m.cols {
            return Err(EvalError::Invalid(format!(
                "the determinant needs a square matrix, not {} x {}",
                m.rows, m.cols
            )));
        }
        let na = self.name_for(src);
        self.steps
            .push(Step::note(label(&na, mat_item(&m)), "The matrix"));
        let n = |r: usize, c: usize| Expr::Num(m.at(r, c).clone());
        let value = match m.rows {
            1 => {
                self.steps.push(Step::note(
                    Item::Text(format!(
                        "det = {}",
                        rational_text(m.at(0, 0), self.fractions)
                    )),
                    "The determinant of a 1 x 1 matrix is its only entry",
                ));
                m.at(0, 0).clone()
            }
            2 => {
                let e = Expr::minus(Expr::times(n(0, 0), n(1, 1)), Expr::times(n(0, 1), n(1, 0)));
                self.reduce_labeled("det", e, "For a 2 x 2 matrix, det = a*d - b*c")?
            }
            3 => {
                let minor = |p: (usize, usize), r: (usize, usize)| {
                    Expr::group(Expr::minus(
                        Expr::times(n(1, p.0), n(2, p.1)),
                        Expr::times(n(1, r.0), n(2, r.1)),
                    ))
                };
                let e = Expr::plus(
                    Expr::minus(
                        Expr::times(n(0, 0), minor((1, 2), (2, 1))),
                        Expr::times(n(0, 1), minor((0, 2), (2, 0))),
                    ),
                    Expr::times(n(0, 2), minor((0, 1), (1, 0))),
                );
                self.reduce_labeled(
                    "det",
                    e,
                    "Expand along the first row: det = a(ei - fh) - b(di - fg) + c(dh - eg)",
                )?
            }
            _ => {
                let mut elim = Elimination::new(m.clone(), None);
                let det = elim.determinant(&mut self.steps, self.fractions);
                self.steps.push(Step::note(
                    Item::Text(format!("det = {}", rational_text(&det, self.fractions))),
                    "The determinant is the product of the diagonal, times -1 for each row swap",
                ));
                det
            }
        };
        // Check with the method the working did not use: elimination for the formulas
        // (sizes 1-3), cofactor expansion for the elimination (size 4 and up).
        if m.rows < 4 {
            let mut scratch = Vec::new();
            let by_elimination = Elimination::new(m.clone(), None).determinant(&mut scratch, false);
            self.ok(
                by_elimination == value,
                "determinant re-computed by Gaussian elimination",
            );
        } else if m.rows <= LAPLACE_LIMIT {
            self.ok(
                m.det_laplace() == value,
                "determinant re-computed by cofactor expansion",
            );
        } else {
            self.checks.push(Verification::Unverified(
                "matrix too large for the independent cofactor check".into(),
            ));
        }
        Ok(value)
    }

    fn inverse(&mut self, src: &Expr, m: Mat) -> Result<Mat, EvalError> {
        if m.rows != m.cols {
            return Err(EvalError::Invalid(format!(
                "only square matrices have an inverse, not {} x {}",
                m.rows, m.cols
            )));
        }
        let n = m.rows;
        let na = self.name_for(src);
        self.steps
            .push(Step::note(label(&na, mat_item(&m)), "The matrix"));
        let aug = m.augment(&Mat::identity(n));
        self.steps.push(Step::note(
            Item::Matrix(aug.items(Some(n))),
            "Write the augmented matrix [A | I]; row operations that turn A into I turn I into the inverse",
        ));
        let mut elim = Elimination::new(aug, Some(n));
        elim.run(&mut self.steps, true, self.fractions);
        let left_is_identity =
            (0..n).all(|r| (0..n).all(|c| *elim.m.at(r, c) == if r == c { q(1) } else { q(0) }));
        if !left_is_identity {
            self.steps.push(Step::note(
                Item::Text(
                    "The left half cannot be reduced to the identity: a column has no pivot."
                        .into(),
                ),
                "The matrix is singular (determinant 0)",
            ));
            return Err(EvalError::Domain(
                "the matrix is singular (its determinant is 0), so it has no inverse".into(),
            ));
        }
        let inv = Mat::from_rows(
            (0..n)
                .map(|r| (n..2 * n).map(|c| elim.m.at(r, c).clone()).collect())
                .collect(),
        );
        self.steps.push(Step::note(
            label(&format!("{na}^-1"), mat_item(&inv)),
            "The right half is the inverse",
        ));
        self.ok(
            m.mul(&inv) == Mat::identity(n) && inv.mul(&m) == Mat::identity(n),
            "A * A^-1 = I and A^-1 * A = I",
        );
        Ok(inv)
    }

    /// Row-space check: each original row lies in the span of the reduced rows.
    fn check_row_space(&mut self, original: &Mat, reduced: &Mat, full: bool) {
        let pivots: Vec<(usize, usize)> = (0..reduced.rows)
            .filter_map(|r| {
                (0..reduced.cols)
                    .find(|c| !reduced.at(r, *c).is_zero())
                    .map(|c| (r, c))
            })
            .collect();
        let echelon_ok = pivots.windows(2).all(|w| w[0].1 < w[1].1)
            && (!full
                || pivots.iter().all(|(r, c)| {
                    *reduced.at(*r, *c) == q(1)
                        && (0..reduced.rows).all(|i| i == *r || reduced.at(i, *c).is_zero())
                }));
        let span_ok = (0..original.rows).all(|i| {
            let mut residual: Vec<BigRational> = original.row(i).to_vec();
            for (r, c) in &pivots {
                let k = residual[*c].clone() / reduced.at(*r, *c);
                for (j, x) in residual.iter_mut().enumerate() {
                    *x -= &k * reduced.at(*r, j);
                }
            }
            residual.iter().all(Zero::is_zero)
        });
        self.ok(
            echelon_ok && span_ok && pivots.len() == original.rank(),
            "echelon structure, row space and rank checked",
        );
    }

    fn linsolve(&mut self, src: &Expr, a: Mat, b: Vec<BigRational>) -> Result<MVal, EvalError> {
        if a.rows != b.len() {
            return Err(EvalError::Invalid(format!(
                "A has {} rows but b has {} entries",
                a.rows,
                b.len()
            )));
        }
        let na = self.name_for(src);
        let bcol = Mat::from_rows(b.iter().map(|x| vec![x.clone()]).collect());
        self.steps.push(Step::note(
            label(&na, mat_item(&a)),
            "The coefficient matrix A",
        ));
        self.steps.push(Step::note(
            label("b", mat_item(&bcol)),
            "The right-hand side b",
        ));
        let names: Vec<String> = (1..=a.cols).map(|i| format!("x{i}")).collect();
        let solved = self.gauss_solve(&a, &b, &names)?;
        match solved {
            Solved::Unique(x) => {
                self.ok(a.mul(&Mat::from_rows(x.iter().map(|v| vec![v.clone()]).collect())) == bcol, "A x = b checked by multiplying back");
                self.steps.push(Step::note(vec_item(&x), "The solution vector x"));
                Ok(MVal::Vector(x))
            }
            Solved::None => Err(EvalError::Domain("the system is inconsistent: A x = b has no solution".into())),
            Solved::Parametric(_) => Err(EvalError::Domain("A x = b has infinitely many solutions; use solve(...) with equations to see the parametric form".into())),
        }
    }

    /// Row-reduces `[A | b]` and reads the solution, narrating every operation.
    pub fn gauss_solve(
        &mut self,
        a: &Mat,
        b: &[BigRational],
        names: &[String],
    ) -> Result<Solved, EvalError> {
        let bcol = Mat::from_rows(b.iter().map(|x| vec![x.clone()]).collect());
        let aug = a.augment(&bcol);
        self.steps.push(Step::note(
            Item::Matrix(aug.items(Some(a.cols))),
            "Write the augmented matrix [A | b]",
        ));
        let mut elim = Elimination::new(aug.clone(), Some(a.cols));
        elim.run(&mut self.steps, true, self.fractions);
        let (m, n) = (a.rows, a.cols);
        // A row of zeros equal to a non-zero number is a contradiction.
        for r in 0..m {
            if (0..n).all(|c| elim.m.at(r, c).is_zero()) && !elim.m.at(r, n).is_zero() {
                self.steps.push(Step::note(
                    Item::Text(format!(
                        "0 = {}",
                        rational_text(elim.m.at(r, n), self.fractions)
                    )),
                    format!(
                        "Row {} says 0 = {}, which is impossible",
                        r + 1,
                        rational_text(elim.m.at(r, n), self.fractions)
                    ),
                ));
                self.ok(
                    a.rank() < aug.rank(),
                    "inconsistency confirmed: rank(A) < rank([A | b])",
                );
                return Ok(Solved::None);
            }
        }
        let pivot_cols: Vec<usize> = elim.pivots.iter().map(|(_, c)| *c).collect();
        let free: Vec<usize> = (0..n).filter(|c| !pivot_cols.contains(c)).collect();
        if free.is_empty() {
            let x: Vec<BigRational> = (0..n)
                .map(|c| {
                    elim.m
                        .at(
                            elim.pivots
                                .iter()
                                .find(|(_, pc)| *pc == c)
                                .expect("pivot")
                                .0,
                            n,
                        )
                        .clone()
                })
                .collect();
            let lines: Vec<String> = names
                .iter()
                .zip(&x)
                .map(|(nm, v)| format!("{nm} = {}", rational_text(v, self.fractions)))
                .collect();
            self.steps.push(Step::note(
                Item::Text(lines.join("\n")),
                "Each row now reads one unknown equals a number",
            ));
            return Ok(Solved::Unique(x));
        }
        // Parametric: pivot variables in terms of the free ones.
        let mut sol: Vec<Poly> = vec![Poly::zero(); n];
        for &c in &free {
            sol[c] = Poly::var(&names[c]);
        }
        for (r, c) in &elim.pivots {
            let mut p = Poly::constant(elim.m.at(*r, n).clone());
            for &f in &free {
                p = p.sub(&Poly::var(&names[f]).scale(elim.m.at(*r, f)));
            }
            sol[*c] = p;
        }
        let lines: Vec<String> = free
            .iter()
            .map(|f| format!("{} is free (it can be any number)", names[*f]))
            .collect();
        self.steps.push(Step::note(
            Item::Text(lines.join("\n")),
            "Columns without a pivot give free variables",
        ));
        Ok(Solved::Parametric(sol))
    }

    fn vector_call(&mut self, name: &str, args: &[Expr], whole: &Expr) -> Result<MVal, EvalError> {
        let need = |n: usize| -> Result<(), EvalError> {
            if args.len() == n {
                Ok(())
            } else {
                Err(EvalError::Invalid(format!(
                    "{name} expects {n} argument(s), got {}",
                    args.len()
                )))
            }
        };
        let same_len = |u: &[BigRational], v: &[BigRational]| -> Result<(), EvalError> {
            if u.len() == v.len() {
                Ok(())
            } else {
                Err(EvalError::Invalid(format!(
                    "the vectors have different lengths ({} and {})",
                    u.len(),
                    v.len()
                )))
            }
        };
        let n = |x: &BigRational| Expr::Num(x.clone());
        match name {
            "dot" => {
                need(2)?;
                let (u, v) = (self.vec_of(&args[0])?, self.vec_of(&args[1])?);
                same_len(&u, &v)?;
                self.title.get_or_insert_with(|| "Dot product".into());
                self.steps.push(Step::note(
                    Item::Text(format!(
                        "u = {}\nv = {}",
                        vtext(&u, self.fractions),
                        vtext(&v, self.fractions)
                    )),
                    "The vectors",
                ));
                let sum = (1..u.len()).fold(Expr::times(n(&u[0]), n(&v[0])), |acc, i| {
                    Expr::plus(acc, Expr::times(n(&u[i]), n(&v[i])))
                });
                let d = self.reduce_labeled(
                    "u.v",
                    sum,
                    "Multiply matching components and add: u.v = u1*v1 + u2*v2 + ...",
                )?;
                let check = u
                    .iter()
                    .zip(&v)
                    .rev()
                    .fold(BigRational::zero(), |a, (x, y)| a + x * y);
                self.ok(check == d, "dot product re-summed in reverse order");
                Ok(MVal::Scalar(d))
            }
            "cross" => {
                need(2)?;
                let (u, v) = (self.vec_of(&args[0])?, self.vec_of(&args[1])?);
                if u.len() != 3 || v.len() != 3 {
                    return Err(EvalError::Invalid(
                        "the cross product is defined for 3-component vectors".into(),
                    ));
                }
                self.title.get_or_insert_with(|| "Cross product".into());
                self.steps.push(Step::note(
                    Item::Text(format!(
                        "u = {}\nv = {}",
                        vtext(&u, self.fractions),
                        vtext(&v, self.fractions)
                    )),
                    "The vectors",
                ));
                let comp = |a: usize, b: usize| {
                    Expr::minus(
                        Expr::times(n(&u[a]), n(&v[b])),
                        Expr::times(n(&u[b]), n(&v[a])),
                    )
                };
                self.steps.push(Step::note(
                    Item::Expr(Expr::Vector(vec![comp(1, 2), comp(2, 0), comp(0, 1)])),
                    "u x v = [u2*v3 - u3*v2, u3*v1 - u1*v3, u1*v2 - u2*v1]",
                ));
                let out = vec![
                    &u[1] * &v[2] - &u[2] * &v[1],
                    &u[2] * &v[0] - &u[0] * &v[2],
                    &u[0] * &v[1] - &u[1] * &v[0],
                ];
                self.steps
                    .push(Step::note(vec_item(&out), "Work out each component"));
                let dot = |a: &[BigRational], b: &[BigRational]| {
                    a.iter()
                        .zip(b)
                        .fold(BigRational::zero(), |s, (x, y)| s + x * y)
                };
                self.ok(
                    dot(&out, &u).is_zero() && dot(&out, &v).is_zero(),
                    "u x v is perpendicular to both u and v",
                );
                let anti: Vec<_> = vec![
                    &v[1] * &u[2] - &v[2] * &u[1],
                    &v[2] * &u[0] - &v[0] * &u[2],
                    &v[0] * &u[1] - &v[1] * &u[0],
                ];
                self.ok(
                    anti.iter().zip(&out).all(|(a, b)| *a == -b),
                    "v x u = -(u x v)",
                );
                Ok(MVal::Vector(out))
            }
            "mag" | "norm" => {
                need(1)?;
                let u = self.vec_of(&args[0])?;
                self.title
                    .get_or_insert_with(|| "Magnitude of a vector".into());
                self.steps.push(Step::note(
                    Item::Text(format!("u = {}", vtext(&u, self.fractions))),
                    "The vector",
                ));
                let squares = (1..u.len()).fold(Expr::power(n(&u[0]), Expr::int(2)), |acc, i| {
                    Expr::plus(acc, Expr::power(n(&u[i]), Expr::int(2)))
                });
                let s = self.reduce_labeled(
                    "|u|^2",
                    squares,
                    "Sum the squares of the components: |u|^2 = u1^2 + u2^2 + ...",
                )?;
                self.magnitude_from_square(&s)
            }
            "unit" => {
                need(1)?;
                let u = self.vec_of(&args[0])?;
                self.title.get_or_insert_with(|| "Unit vector".into());
                let s = u.iter().fold(BigRational::zero(), |a, x| a + x * x);
                if s.is_zero() {
                    return Err(EvalError::Domain("the zero vector has no direction".into()));
                }
                self.steps.push(Step::note(
                    Item::Text(format!("u = {}", vtext(&u, self.fractions))),
                    "The vector",
                ));
                self.steps.push(Step::note(
                    Item::Equation(Expr::var("|u|^2"), n(&s)),
                    "Sum of the squares of the components",
                ));
                let (k, m) = split_square(&(s.numer() * s.denom()));
                if m.is_one() {
                    let mag = BigRational::new(k, s.denom().clone());
                    self.steps.push(Step::note(
                        Item::Equation(Expr::var("|u|"), n(&mag)),
                        "Take the square root",
                    ));
                    let out: Vec<_> = u.iter().map(|x| x / &mag).collect();
                    self.steps
                        .push(Step::note(vec_item(&out), "Divide each component by |u|"));
                    self.ok(
                        out.iter().fold(BigRational::zero(), |a, x| a + x * x) == q(1),
                        "the result has length 1",
                    );
                    Ok(MVal::Vector(out))
                } else {
                    let approx: Vec<f64> = u
                        .iter()
                        .map(|x| {
                            crate::value::ratio_to_f64(x) / crate::value::ratio_to_f64(&s).sqrt()
                        })
                        .collect();
                    let comps: Vec<Expr> = u
                        .iter()
                        .map(|x| Expr::over(n(x), Expr::call("sqrt", vec![n(&s)])))
                        .collect();
                    self.steps.push(Step::note(
                        Item::Expr(Expr::Vector(comps.clone())),
                        format!(
                            "Divide each component by |u| = sqrt({})",
                            rational_text(&s, self.fractions)
                        ),
                    ));
                    self.steps.push(Step::note(
                        Item::Text(
                            approx
                                .iter()
                                .map(|a| format!("~ {a:.10}"))
                                .collect::<Vec<_>>()
                                .join("\n"),
                        ),
                        "Decimal approximations of the components",
                    ));
                    self.checks.push(
                        if (approx.iter().map(|a| a * a).sum::<f64>() - 1.0).abs() < 1e-12 {
                            Verification::ApproximatelyChecked(
                                "the components have length 1 (numeric)".into(),
                            )
                        } else {
                            Verification::Failed("the components do not have length 1".into())
                        },
                    );
                    self.answer_override = Some(Answer::Items(vec![
                        Item::Expr(Expr::Vector(comps)),
                        Item::Text(format!(
                            "= [{}]",
                            approx
                                .iter()
                                .map(|a| format!("{a:.10}"))
                                .collect::<Vec<_>>()
                                .join(", ")
                        )),
                    ]));
                    Ok(MVal::Vector(Vec::new()))
                }
            }
            "angle" => {
                need(2)?;
                let (u, v) = (self.vec_of(&args[0])?, self.vec_of(&args[1])?);
                same_len(&u, &v)?;
                self.title
                    .get_or_insert_with(|| "Angle between vectors".into());
                self.steps.push(Step::note(
                    Item::Text(format!(
                        "u = {}\nv = {}",
                        vtext(&u, self.fractions),
                        vtext(&v, self.fractions)
                    )),
                    "The vectors",
                ));
                let dot = u
                    .iter()
                    .zip(&v)
                    .fold(BigRational::zero(), |a, (x, y)| a + x * y);
                let (uu, vv) = (
                    u.iter().fold(BigRational::zero(), |a, x| a + x * x),
                    v.iter().fold(BigRational::zero(), |a, x| a + x * x),
                );
                if uu.is_zero() || vv.is_zero() {
                    return Err(EvalError::Domain(
                        "the zero vector has no direction, so there is no angle".into(),
                    ));
                }
                self.steps.push(Step::note(
                    Item::Equation(Expr::var("u.v"), n(&dot)),
                    "Dot product",
                ));
                self.steps.push(Step::note(
                    Item::Text(format!(
                        "|u|^2 = {}\n|v|^2 = {}",
                        rational_text(&uu, self.fractions),
                        rational_text(&vv, self.fractions)
                    )),
                    "Squared lengths",
                ));
                let cos = crate::value::ratio_to_f64(&dot)
                    / (crate::value::ratio_to_f64(&uu) * crate::value::ratio_to_f64(&vv)).sqrt();
                let cos = cos.clamp(-1.0, 1.0);
                self.steps.push(Step::note(
                    Item::Text(format!("cos(theta) = (u.v) / (|u| |v|) = {cos:.12}")),
                    "cos(theta) = (u.v) / (|u| |v|)",
                ));
                let angle = cos.acos();
                let degrees = self.angle == Angle::Degrees;
                let value = if degrees { angle.to_degrees() } else { angle };
                let unit_name = if degrees { "degrees" } else { "radians" };
                self.steps.push(Step::note(
                    Item::Text(format!("theta = acos({cos:.12}) = {value:.10} {unit_name}")),
                    "Take the inverse cosine",
                ));
                // Independent check: atan2 of the sine and cosine.
                let atan_angle = (1.0 - cos * cos).sqrt().atan2(cos);
                self.checks.push(if (atan_angle - angle).abs() < 1e-9 {
                    Verification::ApproximatelyChecked("angle re-derived with atan2".into())
                } else {
                    Verification::Failed("angle does not match atan2".into())
                });
                self.answer_override = Some(Answer::Items(vec![if dot.is_zero() {
                    Item::Text(format!(
                        "theta = {}",
                        if degrees {
                            "90 degrees".to_string()
                        } else {
                            "pi/2 radians".to_string()
                        }
                    ))
                } else {
                    Item::Approx {
                        label: Some(format!("theta ({unit_name})")),
                        value,
                        unit: None,
                    }
                }]));
                Ok(MVal::Vector(Vec::new()))
            }
            "proj" => {
                need(2)?;
                let (u, v) = (self.vec_of(&args[0])?, self.vec_of(&args[1])?);
                same_len(&u, &v)?;
                self.title
                    .get_or_insert_with(|| "Projection of v onto u".into());
                self.steps.push(Step::note(
                    Item::Text(format!(
                        "u = {}\nv = {}",
                        vtext(&u, self.fractions),
                        vtext(&v, self.fractions)
                    )),
                    "Project v onto u",
                ));
                let uu = u.iter().fold(BigRational::zero(), |a, x| a + x * x);
                if uu.is_zero() {
                    return Err(EvalError::Domain(
                        "cannot project onto the zero vector".into(),
                    ));
                }
                let uv = u
                    .iter()
                    .zip(&v)
                    .fold(BigRational::zero(), |a, (x, y)| a + x * y);
                self.steps.push(Step::note(
                    Item::Text(format!(
                        "u.v = {}\nu.u = {}",
                        rational_text(&uv, self.fractions),
                        rational_text(&uu, self.fractions)
                    )),
                    "proj = ((u.v) / (u.u)) u",
                ));
                let k = &uv / &uu;
                self.steps.push(Step::note(
                    Item::Equation(Expr::var("k"), n(&k)),
                    "The scale factor (u.v) / (u.u)",
                ));
                let out: Vec<_> = u.iter().map(|x| x * &k).collect();
                self.steps
                    .push(Step::note(vec_item(&out), "Multiply u by the factor"));
                let rem: Vec<_> = v.iter().zip(&out).map(|(a, b)| a - b).collect();
                let perp = rem
                    .iter()
                    .zip(&u)
                    .fold(BigRational::zero(), |a, (x, y)| a + x * y)
                    .is_zero();
                self.ok(perp, "v minus the projection is perpendicular to u");
                Ok(MVal::Vector(out))
            }
            _ => {
                let _ = whole;
                Err(EvalError::NotImplemented(name.to_string()))
            }
        }
    }

    fn magnitude_from_square(&mut self, s: &BigRational) -> Result<MVal, EvalError> {
        let (k, m) = split_square(&(s.numer() * s.denom()));
        if m.is_one() {
            let mag = BigRational::new(k, s.denom().clone());
            self.steps.push(Step::note(
                Item::Equation(Expr::var("|u|"), Expr::Num(mag.clone())),
                "Take the square root",
            ));
            self.ok(
                &mag * &mag == *s,
                "magnitude squared equals the sum of squares",
            );
            Ok(MVal::Scalar(mag))
        } else {
            let exact_square = Expr::call("sqrt", vec![Expr::Num(s.clone())]);
            self.steps.push(Step::note(
                Item::Equation(Expr::var("|u|"), exact_square.clone()),
                "Take the square root (the result is irrational)",
            ));
            let simplified = if k.is_one() && s.denom().is_one() {
                exact_square
            } else if s.denom().is_one() {
                Expr::times(
                    Expr::Num(BigRational::from_integer(k)),
                    Expr::call("sqrt", vec![Expr::Num(BigRational::from_integer(m))]),
                )
            } else {
                exact_square
            };
            let approx = crate::value::ratio_to_f64(s).sqrt();
            self.steps.push(Step::note(
                Item::Equation(Expr::var("|u|"), simplified.clone()),
                "Simplify the radical",
            ));
            self.checks.push(Verification::ApproximatelyChecked(format!(
                "(|u|)^2 compared with the sum of squares: {:.12}",
                approx * approx
            )));
            self.symbolic = Some((simplified, approx));
            Ok(MVal::Scalar(
                BigRational::from_float(approx).unwrap_or_else(BigRational::zero),
            ))
        }
    }
}

/// Parentheses around fractions and negative numbers in a note.
fn paren(text: &str) -> String {
    if text.contains('/') || text.starts_with('-') {
        format!("({text})")
    } else {
        text.to_string()
    }
}

fn vtext(v: &[BigRational], fractions: bool) -> String {
    format!(
        "[{}]",
        v.iter()
            .map(|x| rational_text(x, fractions))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// The outcome of solving a linear system.
#[derive(Debug, Clone, PartialEq)]
pub enum Solved {
    Unique(Vec<BigRational>),
    None,
    /// One polynomial in the free variables per unknown.
    Parametric(Vec<Poly>),
}

/// Gauss-Jordan / Gaussian elimination that records every row operation.
pub struct Elimination {
    pub m: Mat,
    /// Columns before the `|` bar when this is an augmented matrix.
    bar: Option<usize>,
    pub pivots: Vec<(usize, usize)>,
}

impl Elimination {
    pub fn new(m: Mat, bar: Option<usize>) -> Self {
        Elimination {
            m,
            bar,
            pivots: Vec::new(),
        }
    }

    fn show(&self) -> Item {
        Item::Matrix(self.m.items(self.bar))
    }

    fn swap(&mut self, a: usize, b: usize) {
        for c in 0..self.m.cols {
            let t = self.m.at(a, c).clone();
            *self.m.at_mut(a, c) = self.m.at(b, c).clone();
            *self.m.at_mut(b, c) = t;
        }
    }

    fn scale_row(&mut self, r: usize, k: &BigRational) {
        for c in 0..self.m.cols {
            let v = self.m.at(r, c) * k;
            *self.m.at_mut(r, c) = v;
        }
    }

    fn add_multiple(&mut self, target: usize, source: usize, k: &BigRational) {
        for c in 0..self.m.cols {
            let v = self.m.at(target, c) + k * self.m.at(source, c);
            *self.m.at_mut(target, c) = v;
        }
    }

    fn pivot_columns(&self) -> usize {
        self.bar.unwrap_or(self.m.cols)
    }

    /// Reduces to row echelon form, or reduced row echelon form when `reduced`.
    pub fn run(&mut self, steps: &mut Vec<Step>, reduced: bool, fractions: bool) {
        let t = |x: &BigRational| rational_text(x, fractions);
        let mut row = 0;
        for col in 0..self.pivot_columns() {
            if row >= self.m.rows {
                break;
            }
            let Some(p) = (row..self.m.rows).find(|r| !self.m.at(*r, col).is_zero()) else {
                continue;
            };
            if p != row {
                self.swap(row, p);
                steps.push(Step::note(
                    self.show(),
                    format!("Swap R{} and R{}", row + 1, p + 1),
                ));
            }
            let pivot = self.m.at(row, col).clone();
            if !pivot.is_one() {
                let inv = pivot.recip();
                self.scale_row(row, &inv);
                let note = if pivot == q(-1) {
                    format!("R{} -> -R{}", row + 1, row + 1)
                } else {
                    format!("R{} -> R{} / {}", row + 1, row + 1, paren(&t(&pivot)))
                };
                steps.push(Step::note(self.show(), note));
            }
            let others: Vec<usize> = if reduced {
                (0..self.m.rows).filter(|r| *r != row).collect()
            } else {
                ((row + 1)..self.m.rows).collect()
            };
            for i in others {
                let f = self.m.at(i, col).clone();
                if f.is_zero() {
                    continue;
                }
                self.add_multiple(i, row, &-&f);
                let (sign, mag) = if f.is_positive() {
                    ("-", f.clone())
                } else {
                    ("+", -&f)
                };
                let coef = if mag.is_one() {
                    String::new()
                } else {
                    format!("{} * ", paren(&t(&mag)))
                };
                steps.push(Step::note(
                    self.show(),
                    format!("R{} -> R{} {sign} {coef}R{}", i + 1, i + 1, row + 1),
                ));
            }
            self.pivots.push((row, col));
            row += 1;
        }
    }

    /// Forward elimination keeping track of the determinant.
    pub fn determinant(&mut self, steps: &mut Vec<Step>, fractions: bool) -> BigRational {
        let t = |x: &BigRational| rational_text(x, fractions);
        let n = self.m.rows;
        let mut sign = q(1);
        for col in 0..n {
            let Some(p) = (col..n).find(|r| !self.m.at(*r, col).is_zero()) else {
                return BigRational::zero();
            };
            if p != col {
                self.swap(col, p);
                sign = -sign;
                steps.push(Step::note(
                    self.show(),
                    format!(
                        "Swap R{} and R{} (the determinant changes sign)",
                        col + 1,
                        p + 1
                    ),
                ));
            }
            for i in (col + 1)..n {
                let f = self.m.at(i, col) / self.m.at(col, col);
                if f.is_zero() {
                    continue;
                }
                self.add_multiple(i, col, &-&f);
                let (s, mag) = if f.is_positive() {
                    ("-", f.clone())
                } else {
                    ("+", -&f)
                };
                let coef = if mag.is_one() {
                    String::new()
                } else {
                    format!("{} * ", paren(&t(&mag)))
                };
                steps.push(Step::note(
                    self.show(),
                    format!(
                        "R{} -> R{} {s} {coef}R{} (the determinant is unchanged)",
                        i + 1,
                        i + 1,
                        col + 1
                    ),
                ));
            }
        }
        (0..n).fold(sign, |acc, i| acc * self.m.at(i, i))
    }
}

// ----- entry points ----------------------------------------------------------

fn finish(mut ctx: Matrices<'_>, input: Item, result: MVal) -> Solution {
    let answer = match (&result, ctx.symbolic.take()) {
        _ if ctx.answer_override.is_some() => ctx.answer_override.take().expect("checked"),
        (MVal::Scalar(_), Some((exact, approx))) => Answer::Symbolic { exact, approx },
        (MVal::Scalar(s), None) => Answer::Value(Value::exact(s.clone())),
        (other, _) => Answer::Items(vec![val_item(other)]),
    };
    let verification = combine(std::mem::take(&mut ctx.checks));
    Solution {
        layout: Layout::Steps,
        title: ctx.title.take(),
        input,
        fractions: ctx.fractions,
        steps: ctx.steps,
        answer,
        verification,
        notices: std::mem::take(&mut ctx.extra_notices),
        evidence: Vec::new(),
    }
}

/// Evaluates an expression involving vectors and matrices.
pub fn evaluate(
    expr: &Expr,
    vars: &super::Variables,
    fractions: bool,
    angle: Angle,
) -> Result<Solution, EvalError> {
    let mut ctx = Matrices::new(vars, fractions);
    ctx.angle = angle;
    let result = ctx.eval(expr)?;
    if ctx.title.is_none() {
        ctx.title = Some(match expr {
            Expr::Binary { op: BinOp::Add, .. } => "Add".into(),
            Expr::Binary { op: BinOp::Sub, .. } => "Subtract".into(),
            Expr::Binary { op: BinOp::Mul, .. } => "Multiply".into(),
            Expr::Binary { op: BinOp::Pow, .. } => "Matrix power".into(),
            _ => "Evaluate".into(),
        });
    }
    Ok(finish(ctx, Item::Expr(expr.clone()), result))
}

fn solved_to_answer(names: &[String], solved: &Solved, fractions: bool) -> (Answer, Vec<String>) {
    let _ = fractions;
    match solved {
        Solved::Unique(x) => (
            Answer::Items(
                names
                    .iter()
                    .zip(x)
                    .map(|(n, v)| Item::Equation(Expr::var(n), Expr::Num(v.clone())))
                    .collect(),
            ),
            Vec::new(),
        ),
        Solved::None => (
            Answer::Items(vec![Item::Text(
                "No solution (the equations contradict each other)".into(),
            )]),
            Vec::new(),
        ),
        Solved::Parametric(sol) => (
            Answer::Items(
                names
                    .iter()
                    .zip(sol)
                    .map(|(n, p)| Item::Equation(Expr::var(n), p.to_expr(None)))
                    .collect(),
            ),
            vec!["Infinitely many solutions: the free variables can be any number.".to_string()],
        ),
    }
}

/// Solves a system of linear equations.
pub fn solve_system(
    equations: &[(Expr, Expr)],
    vars: &super::Variables,
    fractions: bool,
) -> Result<Solution, EvalError> {
    let mut names: Vec<String> = Vec::new();
    for (l, r) in equations {
        for v in l.variables().into_iter().chain(r.variables()) {
            if !names.contains(&v) {
                names.push(v);
            }
        }
    }
    names.sort();
    if names.is_empty() {
        return Err(EvalError::Invalid("the system has no unknowns".into()));
    }
    if names.len() > MAX_DIM || equations.len() > MAX_DIM {
        return Err(EvalError::Unsupported(format!(
            "systems with up to {MAX_DIM} unknowns and equations are supported"
        )));
    }
    let mut rows: Vec<Vec<BigRational>> = Vec::new();
    let mut standard: Vec<String> = Vec::new();
    for (l, r) in equations {
        let diff = Poly::from_expr(&Expr::minus(Expr::group(l.clone()), Expr::group(r.clone())))
            .ok_or_else(|| {
                EvalError::Unsupported(
                    "systems are supported for linear equations with numeric coefficients".into(),
                )
            })?;
        if diff.total_degree() > 1 {
            return Err(EvalError::Unsupported(
                "this system is not linear (it multiplies or raises unknowns); only linear systems are supported".into(),
            ));
        }
        let coefs: Vec<BigRational> = names
            .iter()
            .map(|v| diff.coeff_in(v, 1).as_constant().unwrap_or_default())
            .collect();
        let constant = diff.coeff_in("", 0).as_constant().unwrap_or_default();
        let constant = diff.as_constant().unwrap_or_else(|| {
            let mut c = diff.clone();
            for v in &names {
                c = c.sub(&diff.coeff_in(v, 1).mul(&Poly::var(v)));
            }
            c.as_constant().unwrap_or(constant.clone())
        });
        let lhs_poly = names
            .iter()
            .zip(&coefs)
            .fold(Poly::zero(), |acc, (v, c)| acc.add(&Poly::var(v).scale(c)));
        standard.push(format!(
            "{} = {}",
            crate::render::expr_text(&lhs_poly.to_expr(None), fractions),
            rational_text(&-&constant, fractions)
        ));
        let mut row = coefs;
        row.push(-constant);
        rows.push(row);
    }
    let a = Mat::from_rows(rows.iter().map(|r| r[..names.len()].to_vec()).collect());
    let b: Vec<BigRational> = rows.iter().map(|r| r[names.len()].clone()).collect();
    let mut ctx = Matrices::new(vars, fractions);
    ctx.steps.push(Step::note(
        Item::Text(standard.join("\n")),
        "Write each equation with the unknowns on the left and the number on the right",
    ));
    let solved = ctx.gauss_solve(&a, &b, &names)?;
    let (answer, notices) = solved_to_answer(&names, &solved, fractions);
    // Verify against the original equations (exactly).
    let verification = match &solved {
        Solved::Unique(x) => {
            let values: std::collections::BTreeMap<String, BigRational> =
                names.iter().cloned().zip(x.iter().cloned()).collect();
            let ok =
                equations
                    .iter()
                    .all(|(l, r)| match (Poly::from_expr(l), Poly::from_expr(r)) {
                        (Some(pl), Some(pr)) => {
                            pl.eval(&values).is_some() && pl.eval(&values) == pr.eval(&values)
                        }
                        _ => false,
                    });
            if ok {
                Verification::Verified("substituting the solution into every original equation gives left side = right side".into())
            } else {
                Verification::Failed("the solution does not satisfy an original equation".into())
            }
        }
        Solved::Parametric(sol) => {
            let env: std::collections::BTreeMap<String, Poly> =
                names.iter().cloned().zip(sol.iter().cloned()).collect();
            let ok = equations.iter().all(|(l, r)| {
                let sub = |e: &Expr| -> Option<Poly> { substitute_poly(e, &env) };
                sub(l).is_some() && sub(l) == sub(r)
            });
            if ok {
                Verification::Verified(
                    "the parametric solution satisfies every original equation identically".into(),
                )
            } else {
                Verification::Failed(
                    "the parametric solution does not satisfy an original equation".into(),
                )
            }
        }
        Solved::None => Verification::Verified(combine(ctx.checks.clone()).to_string_detail()),
    };
    let input = Item::Text(
        equations
            .iter()
            .map(|(l, r)| {
                format!(
                    "{} = {}",
                    crate::render::expr_text(l, fractions),
                    crate::render::expr_text(r, fractions)
                )
            })
            .collect::<Vec<_>>()
            .join("\n"),
    );
    let mut s = steps_solution(
        "Solve the system of equations",
        input,
        ctx.steps,
        answer,
        verification,
        fractions,
    );
    s.notices = notices;
    Ok(s)
}

/// Evaluates a linear expression after replacing each unknown by a polynomial.
fn substitute_poly(e: &Expr, env: &std::collections::BTreeMap<String, Poly>) -> Option<Poly> {
    Some(match e {
        Expr::Num(n) => Poly::constant(n.clone()),
        Expr::Ident(n) => env.get(n)?.clone(),
        Expr::Group(i) => substitute_poly(i, env)?,
        Expr::Neg(i) => substitute_poly(i, env)?.neg(),
        Expr::Binary { op, lhs, rhs } => {
            let (a, b) = (substitute_poly(lhs, env)?, substitute_poly(rhs, env)?);
            match op {
                BinOp::Add => a.add(&b),
                BinOp::Sub => a.sub(&b),
                BinOp::Mul => a.mul(&b),
                BinOp::Div => a.scale(&b.as_constant().filter(|d| !d.is_zero())?.recip()),
                BinOp::Pow => {
                    let n = b.as_constant()?;
                    a.pow(n.to_integer().to_u32()?)?
                }
            }
        }
        _ => return None,
    })
}

trait VerificationDetail {
    fn to_string_detail(&self) -> String;
}

impl VerificationDetail for Verification {
    fn to_string_detail(&self) -> String {
        match self {
            Verification::Verified(d)
            | Verification::ApproximatelyChecked(d)
            | Verification::Unverified(d)
            | Verification::Failed(d) => d.clone(),
        }
    }
}

/// `A = [[...]]` stores a matrix or vector for later use.
pub fn assignment(
    name: &str,
    value: &Expr,
    vars: &super::Variables,
    fractions: bool,
) -> Result<(Solution, Expr), EvalError> {
    let mut ctx = Matrices::new(vars, fractions);
    let evaluated = ctx.eval(value)?;
    let stored = match &evaluated {
        MVal::Matrix(m) => Expr::Matrix(m.items(None)),
        MVal::Vector(v) => Expr::Vector(v.iter().map(|x| Expr::Num(x.clone())).collect()),
        MVal::Scalar(_) => {
            return Err(EvalError::Invalid(
                "only vectors and matrices can be stored".into(),
            ));
        }
    };
    let item = label(name, val_item(&evaluated));
    let solution = Solution {
        layout: Layout::Steps,
        title: Some(format!("Store {name}")),
        input: Item::Expr(Expr::Eq(Box::new(Expr::var(name)), Box::new(value.clone()))),
        fractions,
        steps: ctx.steps,
        answer: Answer::Items(vec![item]),
        verification: Verification::Verified("entries are exact numbers".into()),
        notices: vec![format!(
            "Stored as {name}. Use it in later calculations; /vars lists stored values."
        )],
        evidence: Vec::new(),
    };
    Ok((solution, stored))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{ParseOptions, parse};

    fn run(s: &str) -> Result<Solution, EvalError> {
        let e = parse(
            s,
            ParseOptions {
                shorthand: true,
                units: false,
            },
        )
        .unwrap();
        evaluate(&e, &super::super::Variables::new(), true, Angle::Degrees)
    }

    fn mat(rows: &[&[i64]]) -> Mat {
        Mat::from_rows(
            rows.iter()
                .map(|r| r.iter().map(|x| q(*x)).collect())
                .collect(),
        )
    }

    fn answer_mat(s: &Solution) -> Vec<Vec<String>> {
        let Answer::Items(items) = &s.answer else {
            panic!("items expected: {:?}", s.answer)
        };
        let Item::Matrix(rows) = &items[0] else {
            panic!("matrix expected")
        };
        rows.iter()
            .map(|r| {
                r.iter()
                    .map(|e| crate::render::expr_text(e, true))
                    .collect()
            })
            .collect()
    }

    fn scalar(s: &Solution) -> BigRational {
        match &s.answer {
            Answer::Value(v) => v.as_rational().unwrap().clone(),
            other => panic!("scalar expected: {other:?}"),
        }
    }

    #[test]
    fn determinants() {
        assert_eq!(scalar(&run("det([[1, 2], [3, 4]])").unwrap()), q(-2));
        assert_eq!(
            scalar(&run("det([[2, 0, 1], [1, 3, 2], [1, 1, 2]])").unwrap()),
            q(6)
        );
        assert_eq!(
            scalar(&run("det([[2, 0, 1], [1, 3, 2], [1, 1, 1]])").unwrap()),
            q(0)
        );
        assert_eq!(
            scalar(&run("det([[1, 2, 3, 4], [5, 6, 7, 8], [2, 6, 4, 8], [3, 1, 1, 2]])").unwrap()),
            q(72)
        );
        assert_eq!(scalar(&run("det([[1, 2], [2, 4]])").unwrap()), q(0));
        assert_eq!(scalar(&run("det([[7]])").unwrap()), q(7));
        let s = run("det([[1, 2], [3, 4]])").unwrap();
        assert!(matches!(s.verification, Verification::Verified(_)));
        assert!(run("det([[1, 2, 3], [4, 5, 6]])").is_err());
    }

    #[test]
    fn arithmetic_on_matrices() {
        let s = run("[[1, 2], [3, 4]] * [[5, 6], [7, 8]]").unwrap();
        assert_eq!(answer_mat(&s), vec![vec!["19", "22"], vec!["43", "50"]]);
        assert!(matches!(s.verification, Verification::Verified(_)));
        let s = run("[[1, 2], [3, 4]] + [[1, 1], [1, 1]]").unwrap();
        assert_eq!(answer_mat(&s), vec![vec!["2", "3"], vec!["4", "5"]]);
        let s = run("2 * [[1, 2], [3, 4]]").unwrap();
        assert_eq!(answer_mat(&s), vec![vec!["2", "4"], vec!["6", "8"]]);
        let s = run("[[1, 1], [1, 0]]^5").unwrap();
        assert_eq!(answer_mat(&s), vec![vec!["8", "5"], vec!["5", "3"]]);
        assert!(run("[[1, 2]] * [[1, 2]]").is_err());
        assert!(run("[[1, 2]] + [[1], [2]]").is_err());
    }

    #[test]
    fn multiplication_shows_the_intermediate_matrix() {
        let s = run("[[1, 2], [3, 4]] * [[5, 6], [7, 8]]").unwrap();
        let shown: Vec<_> = s
            .steps
            .iter()
            .filter_map(|st| match &st.item {
                Item::Matrix(r) => Some(crate::render::expr_text(&r[0][0], true)),
                _ => None,
            })
            .collect();
        assert!(shown.contains(&"1 * 5 + 2 * 7".to_string()), "{shown:?}");
    }

    #[test]
    fn transpose_inverse_and_identity() {
        let s = run("transpose([[1, 2, 3], [4, 5, 6]])").unwrap();
        assert_eq!(
            answer_mat(&s),
            vec![vec!["1", "4"], vec!["2", "5"], vec!["3", "6"]]
        );
        let s = run("inv([[4, 7], [2, 6]])").unwrap();
        assert_eq!(
            answer_mat(&s),
            vec![vec!["3/5", "-7/10"], vec!["-1/5", "2/5"]]
        );
        assert!(matches!(s.verification, Verification::Verified(_)));
        let s = run("inv([[2, 0, 0], [0, 4, 0], [0, 0, 5]])").unwrap();
        assert_eq!(answer_mat(&s)[1], vec!["0", "1/4", "0"]);
        let err = run("inv([[1, 2], [2, 4]])").unwrap_err();
        assert!(err.to_string().contains("singular"));
        assert_eq!(answer_mat(&run("identity(3)").unwrap()).len(), 3);
    }

    #[test]
    fn inverse_working_shows_row_operations() {
        let s = run("inv([[2, 1], [1, 1]])").unwrap();
        let notes: Vec<String> = s
            .steps
            .iter()
            .filter_map(|st| match &st.op {
                crate::solution::Op::Note(n) => Some(n.clone()),
                _ => None,
            })
            .collect();
        assert!(
            notes.iter().any(|n| n.starts_with("R1 -> R1 / 2")),
            "{notes:?}"
        );
        assert!(notes.iter().any(|n| n.contains("R2 -> R2 - ")), "{notes:?}");
        // Each row operation shows the full augmented matrix.
        let aug = s
            .steps
            .iter()
            .filter(|st| matches!(&st.item, Item::Matrix(r) if r[0].contains(&Expr::var("|"))))
            .count();
        assert!(aug >= 4);
    }

    #[test]
    fn row_reduction_and_rank() {
        let s = run("rref([[1, 2, 3], [4, 5, 6], [7, 8, 9]])").unwrap();
        assert_eq!(
            answer_mat(&s),
            vec![
                vec!["1", "0", "-1"],
                vec!["0", "1", "2"],
                vec!["0", "0", "0"]
            ]
        );
        assert!(
            matches!(s.verification, Verification::Verified(_)),
            "{:?}",
            s.verification
        );
        assert_eq!(
            scalar(&run("rank([[1, 2, 3], [4, 5, 6], [7, 8, 9]])").unwrap()),
            q(2)
        );
        assert_eq!(scalar(&run("rank([[1, 0], [0, 1]])").unwrap()), q(2));
        let s = run("ref([[2, 4], [1, 3]])").unwrap();
        assert_eq!(answer_mat(&s), vec![vec!["1", "2"], vec!["0", "1"]]);
        assert_eq!(scalar(&run("trace([[1, 2], [3, 4]])").unwrap()), q(5));
    }

    #[test]
    fn solves_matrix_equations() {
        let s = run("linsolve([[2, 1], [1, 3]], [5, 10])").unwrap();
        let Answer::Items(items) = &s.answer else {
            panic!()
        };
        assert_eq!(
            crate::render::expr_text(
                match &items[0] {
                    Item::Expr(e) => e,
                    _ => panic!(),
                },
                true
            ),
            "[1, 3]"
        );
        assert!(matches!(s.verification, Verification::Verified(_)));
        assert!(run("linsolve([[1, 1], [2, 2]], [1, 3])").is_err());
        assert!(run("linsolve([[1, 1], [2, 2]], [1, 2])").is_err());
    }

    #[test]
    fn vector_operations() {
        let v = |s: &str| -> String {
            let sol = run(s).unwrap();
            let Answer::Items(items) = &sol.answer else {
                panic!("{:?}", sol.answer)
            };
            let Item::Expr(e) = &items[0] else { panic!() };
            crate::render::expr_text(e, true)
        };
        assert_eq!(v("[1, 2, 3] + [4, 5, 6]"), "[5, 7, 9]");
        assert_eq!(v("[1, 2, 3] - [4, 5, 6]"), "[-3, -3, -3]");
        assert_eq!(v("3 * [1, 2]"), "[3, 6]");
        assert_eq!(v("[2, 4] / 2"), "[1, 2]");
        assert_eq!(v("cross([1, 0, 0], [0, 1, 0])"), "[0, 0, 1]");
        assert_eq!(v("cross([2, 3, 4], [5, 6, 7])"), "[-3, 6, -3]");
        assert_eq!(v("proj([1, 0], [3, 4])"), "[3, 0]");
        assert_eq!(v("unit([3, 4])"), "[3/5, 4/5]");
        let sol = run("unit([1, 1])").unwrap();
        let Answer::Items(items) = &sol.answer else {
            panic!()
        };
        assert!(matches!(&items[0], Item::Expr(Expr::Vector(c)) if c.len() == 2));
        assert_eq!(scalar(&run("dot([1, 2, 3], [4, 5, 6])").unwrap()), q(32));
        assert_eq!(scalar(&run("mag([3, 4])").unwrap()), q(5));
        assert!(run("dot([1, 2], [1, 2, 3])").is_err());
        assert!(run("cross([1, 2], [3, 4])").is_err());
        assert!(run("[1, 2] * [3, 4]").is_err());
        let s = run("cross([2, 3, 4], [5, 6, 7])").unwrap();
        assert!(matches!(s.verification, Verification::Verified(_)));
    }

    #[test]
    fn magnitude_of_irrational_length_is_symbolic() {
        let s = run("mag([1, 2, 3])").unwrap();
        let Answer::Symbolic { exact, approx } = &s.answer else {
            panic!("{:?}", s.answer)
        };
        assert_eq!(crate::render::expr_text(exact, true), "sqrt(14)");
        assert!((approx - 14f64.sqrt()).abs() < 1e-12);
        assert!(matches!(
            s.verification,
            Verification::ApproximatelyChecked(_)
        ));
        let s = run("mag([2, 2, 2])").unwrap();
        let Answer::Symbolic { exact, .. } = &s.answer else {
            panic!()
        };
        assert_eq!(crate::render::expr_text(exact, true), "2sqrt(3)");
    }

    #[test]
    fn angle_between_vectors() {
        let s = run("angle([1, 0], [0, 1])").unwrap();
        assert!(
            matches!(&s.answer, Answer::Items(i) if matches!(&i[0], Item::Text(t) if t.contains("90 degrees"))),
            "{:?}",
            s.answer
        );
        let s = run("angle([1, 0], [1, 1])").unwrap();
        let Answer::Items(items) = &s.answer else {
            panic!()
        };
        assert!(matches!(&items[0], Item::Approx { value, .. } if (value - 45.0).abs() < 1e-9));
        assert!(matches!(
            s.verification,
            Verification::ApproximatelyChecked(_)
        ));
    }

    #[test]
    fn systems_of_equations() {
        let eqs = |s: &str| -> Vec<(Expr, Expr)> {
            let e = parse(
                s,
                ParseOptions {
                    shorthand: true,
                    units: false,
                },
            )
            .unwrap();
            let items = match e {
                Expr::Call { args, .. } => args,
                other => vec![other],
            };
            items
                .into_iter()
                .map(|i| match i {
                    Expr::Eq(l, r) => (*l, *r),
                    _ => panic!(),
                })
                .collect()
        };
        let vars = super::super::Variables::new();
        let s = solve_system(&eqs("x + y = 3; x - y = 1"), &vars, true).unwrap();
        let Answer::Items(items) = &s.answer else {
            panic!()
        };
        let text: Vec<_> = items
            .iter()
            .map(|i| match i {
                Item::Equation(l, r) => format!(
                    "{} = {}",
                    crate::render::expr_text(l, true),
                    crate::render::expr_text(r, true)
                ),
                _ => String::new(),
            })
            .collect();
        assert_eq!(text, ["x = 2", "y = 1"]);
        assert!(matches!(s.verification, Verification::Verified(_)));
        let s = solve_system(
            &eqs("2x + 3y - z = 1; x - y + z = 4; 3x + y + 2z = 11"),
            &vars,
            true,
        )
        .unwrap();
        assert!(
            matches!(s.verification, Verification::Verified(_)),
            "{:?}",
            s.verification
        );
        let s = solve_system(&eqs("x + y = 1; x + y = 2"), &vars, true).unwrap();
        let Answer::Items(items) = &s.answer else {
            panic!()
        };
        assert!(matches!(&items[0], Item::Text(t) if t.contains("No solution")));
        let s = solve_system(&eqs("x + y = 3; 2x + 2y = 6"), &vars, true).unwrap();
        let Answer::Items(items) = &s.answer else {
            panic!()
        };
        assert_eq!(items.len(), 2);
        assert!(s.notices.iter().any(|n| n.contains("Infinitely many")));
        assert!(matches!(s.verification, Verification::Verified(_)));
        assert!(solve_system(&eqs("x*y = 3; x + y = 4"), &vars, true).is_err());
    }

    #[test]
    fn stored_matrices_are_used_in_expressions() {
        let mut vars = super::super::Variables::new();
        let (_, stored) = assignment(
            "A",
            &parse("[[1, 2], [3, 4]]", ParseOptions::default()).unwrap(),
            &vars,
            true,
        )
        .unwrap();
        vars.insert("A".into(), stored);
        let e = parse(
            "A * A",
            ParseOptions {
                shorthand: true,
                units: false,
            },
        )
        .unwrap();
        let s = evaluate(&e, &vars, true, Angle::Degrees).unwrap();
        assert_eq!(answer_mat(&s), vec![vec!["7", "10"], vec!["15", "22"]]);
        let e = parse(
            "det(A)",
            ParseOptions {
                shorthand: true,
                units: false,
            },
        )
        .unwrap();
        assert_eq!(
            scalar(&evaluate(&e, &vars, true, Angle::Degrees).unwrap()),
            q(-2)
        );
    }

    #[test]
    fn rejects_non_numeric_entries_and_oversize_requests() {
        assert!(run("det([[x, 1], [2, 3]])").is_err());
        assert!(run("[[1, 2], [3, 4]]^1000").is_err());
        assert!(run("identity(0)").is_err());
        let _ = mat(&[&[1]]);
    }
}
