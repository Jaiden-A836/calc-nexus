//! Expression syntax tree.

use num_rational::BigRational;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

/// A parsed expression. `Group` preserves the user's parentheses so displayed
/// working matches what was typed.
#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Num(BigRational),
    Ident(String),
    Call {
        name: String,
        args: Vec<Expr>,
    },
    Neg(Box<Expr>),
    Percent(Box<Expr>),
    Group(Box<Expr>),
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
    },
}

impl Expr {
    pub fn binary(op: BinOp, lhs: Expr, rhs: Expr) -> Expr {
        Expr::Binary {
            op,
            lhs: Box::new(lhs),
            rhs: Box::new(rhs),
        }
    }

    pub fn as_num(&self) -> Option<&BigRational> {
        match self {
            Expr::Num(n) => Some(n),
            _ => None,
        }
    }

    /// Names of every identifier or function used, in source order.
    pub fn names(&self) -> Vec<&str> {
        let mut out = Vec::new();
        self.collect_names(&mut out);
        out
    }

    fn collect_names<'a>(&'a self, out: &mut Vec<&'a str>) {
        match self {
            Expr::Num(_) => {}
            Expr::Ident(n) => out.push(n),
            Expr::Call { name, args } => {
                out.push(name);
                args.iter().for_each(|a| a.collect_names(out));
            }
            Expr::Neg(e) | Expr::Percent(e) | Expr::Group(e) => e.collect_names(out),
            Expr::Binary { lhs, rhs, .. } => {
                lhs.collect_names(out);
                rhs.collect_names(out);
            }
        }
    }
}
