//! Recursive-descent parser producing an [`Expr`].
//!
//! Grammar (lowest to highest precedence):
//! ```text
//! input   := eq (";" eq)*                       several equations form a system
//! eq      := convert ("=" convert)?
//! convert := ratio ("to" | "in" unit)?          (shorthand only)
//! ratio   := add (":" add)?
//! add     := mul (("+" | "-") mul)*
//! mul     := unary (("*" | "/" | "of" | implicit) unary)*   (of, implicit: shorthand only)
//! unary   := ("-" | "+") unary | power
//! power   := postfix ("^" unary)?               right associative
//! postfix := atom ("%" | "!")*
//! atom    := number unit? | name | name "(" args ")" | "(" convert ")" | "[" list "]"
//! ```

use num_traits::Zero;

use crate::error::ParseError;
use crate::expr::{BinOp, Expr, Rel};
use crate::lexer::{Spanned, Token, lex};
use crate::mode::is_function_name;
use crate::units::{self, Unit};
use crate::value::Scalar;

#[derive(Debug, Clone, Copy)]
pub struct ParseOptions {
    /// Accept `x% of y`, `to`/`in` conversions and implicit multiplication.
    pub shorthand: bool,
    /// Treat a known unit after a number as part of a quantity (`5 km`).
    pub units: bool,
}

impl Default for ParseOptions {
    fn default() -> Self {
        Self {
            shorthand: false,
            units: true,
        }
    }
}

pub fn parse(input: &str, options: ParseOptions) -> Result<Expr, ParseError> {
    let tokens = lex(input)?;
    if tokens.is_empty() {
        return Err(ParseError::new("empty expression", 0));
    }
    check_size(&tokens)?;
    let mut parser = Parser {
        tokens,
        pos: 0,
        end: input.len(),
        options,
    };
    let mut statements = vec![parser.eq()?];
    while matches!(parser.peek_token(), Some(Token::Semi)) {
        parser.bump();
        if parser.peek().is_none() {
            break;
        }
        statements.push(parser.eq()?);
    }
    match parser.peek() {
        None => {}
        Some(Spanned {
            token: Token::RParen,
            offset,
        }) => {
            return Err(ParseError::new("unmatched `)`", *offset));
        }
        Some(s) => {
            let thousands = matches!(s.token, Token::Comma)
                && parser.pos > 0
                && matches!(parser.tokens[parser.pos - 1].token, Token::Number(_))
                && matches!(parser.tokens.get(parser.pos + 1), Some(n) if matches!(n.token, Token::Number(_)));
            let misspelled = match parser.pos.checked_sub(1).map(|p| &parser.tokens[p].token) {
                Some(Token::Ident(name)) => {
                    crate::mode::closest_name(name).map(|near| (name.clone(), near))
                }
                _ => None,
            };
            let message = if thousands {
                "unexpected `,` (write 1000 or 1_000, not 1,000)".to_string()
            } else if let Some((name, near)) = misspelled {
                format!(
                    "unexpected {}; `{name}` is not known, did you mean `{near}`?",
                    s.token.describe()
                )
            } else {
                format!("unexpected {}", s.token.describe())
            };
            return Err(ParseError::new(message, s.offset));
        }
    }
    Ok(if statements.len() == 1 {
        statements.pop().expect("one statement")
    } else {
        Expr::Call {
            name: "system".into(),
            args: statements,
        }
    })
}

/// Longest input, in tokens, and deepest bracket or prefix-sign nesting that is accepted.
/// Evaluation and printing recurse over the expression tree; these bounds keep that
/// recursion far below the stack size, so hostile input is an error rather than a crash.
const MAX_TOKENS: usize = 4000;
const MAX_NESTING: usize = 100;

fn check_size(tokens: &[Spanned]) -> Result<(), ParseError> {
    if let Some(extra) = tokens.get(MAX_TOKENS) {
        return Err(ParseError::new(
            format!("the expression is too long (more than {MAX_TOKENS} symbols)"),
            extra.offset,
        ));
    }
    let (mut depth, mut signs) = (0usize, 0usize);
    for t in tokens {
        match t.token {
            Token::LParen | Token::LBracket => depth += 1,
            Token::RParen | Token::RBracket => depth = depth.saturating_sub(1),
            _ => {}
        }
        signs = if matches!(t.token, Token::Minus | Token::Plus) {
            signs + 1
        } else {
            0
        };
        if depth > MAX_NESTING || signs > MAX_NESTING {
            return Err(ParseError::new(
                format!("the expression is nested too deeply (more than {MAX_NESTING} levels)"),
                t.offset,
            ));
        }
    }
    Ok(())
}

struct Parser {
    tokens: Vec<Spanned>,
    pos: usize,
    end: usize,
    options: ParseOptions,
}

fn is_keyword(name: &str) -> bool {
    matches!(name.to_ascii_lowercase().as_str(), "of" | "to" | "in")
}

impl Parser {
    fn peek(&self) -> Option<&Spanned> {
        self.tokens.get(self.pos)
    }

    fn peek_token(&self) -> Option<&Token> {
        self.peek().map(|s| &s.token)
    }

    fn peek_at(&self, ahead: usize) -> Option<&Token> {
        self.tokens.get(self.pos + ahead).map(|s| &s.token)
    }

    fn bump(&mut self) -> Option<Spanned> {
        let t = self.tokens.get(self.pos).cloned();
        self.pos += 1;
        t
    }

    fn offset(&self) -> usize {
        self.peek().map_or(self.end, |s| s.offset)
    }

    /// True when the token `ahead` places on can begin an operand (so `10 % 3` is a remainder,
    /// while `20% of 50` and `5%` are percentages).
    fn starts_operand(&self, ahead: usize) -> bool {
        match self.peek_at(ahead) {
            Some(Token::Number(_) | Token::LParen | Token::LBracket) => true,
            Some(Token::Ident(w)) => !is_keyword(w),
            Some(Token::Minus) => matches!(
                self.peek_at(ahead + 1),
                Some(Token::Number(_) | Token::LParen | Token::Ident(_))
            ),
            _ => false,
        }
    }

    fn peek_keyword(&self, word: &str) -> bool {
        matches!(self.peek_token(), Some(Token::Ident(n)) if n.eq_ignore_ascii_case(word))
    }

    fn eq(&mut self) -> Result<Expr, ParseError> {
        let lhs = self.convert()?;
        if matches!(self.peek_token(), Some(Token::Eq)) {
            self.bump();
            let rhs = self.convert()?;
            return Ok(Expr::Eq(Box::new(lhs), Box::new(rhs)));
        }
        let rel = match self.peek_token() {
            Some(Token::Lt) => Some(Rel::Lt),
            Some(Token::Le) => Some(Rel::Le),
            Some(Token::Gt) => Some(Rel::Gt),
            Some(Token::Ge) => Some(Rel::Ge),
            _ => None,
        };
        if let Some(rel) = rel {
            self.bump();
            let rhs = self.convert()?;
            if matches!(
                self.peek_token(),
                Some(Token::Lt | Token::Le | Token::Gt | Token::Ge | Token::Eq)
            ) {
                return Err(ParseError::new(
                    "an inequality compares two sides; write a chain such as 1 < x < 5 as two inequalities",
                    self.offset(),
                ));
            }
            return Ok(Expr::Ineq(Box::new(lhs), rel, Box::new(rhs)));
        }
        Ok(lhs)
    }

    fn convert(&mut self) -> Result<Expr, ParseError> {
        let expr = self.ratio()?;
        if self.options.shorthand && (self.peek_keyword("to") || self.peek_keyword("in")) {
            self.bump();
            let unit = self.unit_expr()?;
            return Ok(Expr::Convert(Box::new(expr), unit));
        }
        Ok(expr)
    }

    fn ratio(&mut self) -> Result<Expr, ParseError> {
        let a = self.add()?;
        if matches!(self.peek_token(), Some(Token::Colon)) {
            self.bump();
            let b = self.add()?;
            return Ok(Expr::Ratio(Box::new(a), Box::new(b)));
        }
        Ok(a)
    }

    fn add(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.mul()?;
        while let Some(op) = match self.peek_token() {
            Some(Token::Plus) => Some(BinOp::Add),
            Some(Token::Minus) => Some(BinOp::Sub),
            _ => None,
        } {
            self.bump();
            let rhs = self.mul()?;
            lhs = Expr::binary(op, lhs, rhs);
        }
        Ok(lhs)
    }

    fn mul(&mut self) -> Result<Expr, ParseError> {
        let mut lhs = self.unary()?;
        loop {
            match self.peek_token() {
                Some(Token::Percent) => {
                    self.bump();
                    let rhs = self.unary()?;
                    lhs = Expr::Call {
                        name: "mod".into(),
                        args: vec![lhs, rhs],
                    };
                    continue;
                }
                Some(Token::Ident(w))
                    if (w.eq_ignore_ascii_case("mod") || w.eq_ignore_ascii_case("choose"))
                        && self.starts_operand(1) =>
                {
                    let name = if w.eq_ignore_ascii_case("mod") {
                        "mod"
                    } else {
                        "ncr"
                    };
                    self.bump();
                    let rhs = self.unary()?;
                    lhs = Expr::Call {
                        name: name.into(),
                        args: vec![lhs, rhs],
                    };
                    continue;
                }
                Some(Token::Star) => {
                    self.bump();
                }
                Some(Token::Slash) => {
                    self.bump();
                    let rhs = self.unary()?;
                    let next_is_name = matches!(self.peek_token(), Some(Token::Ident(n))
                        if !is_keyword(n)
                            && !n.eq_ignore_ascii_case("mod")
                            && !n.eq_ignore_ascii_case("choose"));
                    if self.options.shorthand
                        && (next_is_name || matches!(self.peek_token(), Some(Token::LParen)))
                        && self.can_imply_multiplication(&rhs)
                    {
                        return Err(ParseError::new(
                            "ambiguous: a division followed by a product; add brackets, for example (a/b)c or a/(bc)",
                            self.offset(),
                        ));
                    }
                    lhs = Expr::binary(BinOp::Div, lhs, rhs);
                    continue;
                }
                Some(Token::Ident(_)) if self.options.shorthand && self.peek_keyword("of") => {
                    self.bump();
                }
                Some(Token::Ident(name))
                    if self.options.shorthand
                        && !is_keyword(name)
                        && self.can_imply_multiplication(&lhs) => {}
                Some(Token::LParen)
                    if self.options.shorthand && self.can_imply_multiplication(&lhs) => {}
                // `3! 2!`: a number after a factorial.
                Some(Token::Number(_))
                    if self.options.shorthand && matches!(lhs, Expr::Factorial(_)) => {}
                _ => break,
            }
            let rhs = self.unary()?;
            lhs = Expr::binary(BinOp::Mul, lhs, rhs);
        }
        Ok(lhs)
    }

    /// Implicit multiplication follows a number, name, call or parenthesised group.
    fn can_imply_multiplication(&self, lhs: &Expr) -> bool {
        let tail = match lhs {
            Expr::Binary {
                op: BinOp::Mul,
                rhs,
                ..
            } => rhs,
            Expr::Neg(inner) => inner,
            other => other,
        };
        matches!(
            tail,
            Expr::Num(_)
                | Expr::Group(_)
                | Expr::Ident(_)
                | Expr::Call { .. }
                | Expr::Factorial(_)
                | Expr::Qty(..)
                | Expr::Binary { op: BinOp::Pow, .. }
        )
    }

    fn unary(&mut self) -> Result<Expr, ParseError> {
        match self.peek_token() {
            Some(Token::Minus) => {
                self.bump();
                let operand = self.unary()?;
                Ok(match operand {
                    Expr::Num(n) if !n.is_zero() => Expr::Num(-n),
                    Expr::Qty(s, u) if !s.is_zero() => Expr::Qty(s.neg(), u),
                    other => Expr::Neg(Box::new(other)),
                })
            }
            Some(Token::Plus) => {
                self.bump();
                self.unary()
            }
            _ => self.power(),
        }
    }

    fn power(&mut self) -> Result<Expr, ParseError> {
        let base = self.postfix()?;
        if matches!(self.peek_token(), Some(Token::Caret)) {
            self.bump();
            let exponent = self.unary()?;
            return Ok(Expr::binary(BinOp::Pow, base, exponent));
        }
        Ok(base)
    }

    fn postfix(&mut self) -> Result<Expr, ParseError> {
        let mut expr = self.atom()?;
        loop {
            match self.peek_token() {
                Some(Token::Percent) if self.starts_operand(1) => break,
                Some(Token::Percent) => expr = Expr::Percent(Box::new(expr)),
                Some(Token::Bang) => expr = Expr::Factorial(Box::new(expr)),
                _ => break,
            }
            self.bump();
        }
        Ok(expr)
    }

    fn atom(&mut self) -> Result<Expr, ParseError> {
        let offset = self.offset();
        let Some(spanned) = self.bump() else {
            return Err(ParseError::new(
                "expected a value but the expression ended",
                offset,
            ));
        };
        match spanned.token {
            Token::Number(n) => {
                // `30 deg` is 30 degrees, written as 30 * pi / 180 (read back as 30 in degree mode).
                if matches!(self.peek_token(), Some(Token::Ident(w)) if matches!(w.to_lowercase().as_str(), "deg" | "degree" | "degrees"))
                    && !matches!(self.peek_at(1), Some(Token::LParen))
                {
                    self.bump();
                    return Ok(Expr::group(Expr::over(
                        Expr::times(Expr::Num(n), Expr::var("pi")),
                        Expr::int(180),
                    )));
                }
                if self.options.units && self.at_unit() {
                    let unit = self.unit_expr()?;
                    return Ok(Expr::Qty(Scalar::Exact(n), unit));
                }
                Ok(Expr::Num(n))
            }
            Token::Ident(name) => self.name(name),
            Token::LParen => {
                let inner = self.convert()?;
                self.expect(&Token::RParen, spanned.offset, "missing `)` for this `(`")?;
                Ok(Expr::Group(Box::new(inner)))
            }
            Token::LBracket => self.bracket(spanned.offset),
            Token::Bar => {
                let inner = self.convert()?;
                self.expect(&Token::Bar, spanned.offset, "missing the closing `|`")?;
                Ok(Expr::call("abs", vec![inner]))
            }
            other => Err(ParseError::new(
                format!("expected a value but found {}", other.describe()),
                spanned.offset,
            )),
        }
    }

    fn name(&mut self, raw: String) -> Result<Expr, ParseError> {
        let called = matches!(self.peek_token(), Some(Token::LParen));
        let aliased = if called {
            long_name(&raw.to_lowercase())
        } else {
            None
        };
        let raw = aliased.map_or(raw, str::to_string);
        let lower = raw.to_lowercase();
        let reciprocal = called
            && matches!(
                lower.as_str(),
                "sec"
                    | "csc"
                    | "cot"
                    | "hypot"
                    | "degrees"
                    | "radians"
                    | "factorial"
                    | "ph"
                    | "poh"
            );
        let known_fn = is_function_name(&lower) || reciprocal;
        // `x(y + 1)` is multiplication unless `x` names a function (or shorthand is off).
        if called && (known_fn || !self.options.shorthand) {
            let open = self.offset();
            self.bump();
            let name = if known_fn { lower } else { raw };
            if name == "convert" {
                let value = self.eq()?;
                self.expect(
                    &Token::Comma,
                    open,
                    "convert expects a value and a target unit",
                )?;
                let unit = self.unit_expr()?;
                self.expect(&Token::RParen, open, "missing `)` for this `(`")?;
                return Ok(Expr::Convert(Box::new(value), unit));
            }
            let args = self.arguments(open)?;
            if reciprocal && name == "hypot" && args.len() == 2 {
                let square = |e: &Expr| Expr::power(Expr::group(e.clone()), Expr::int(2));
                return Ok(Expr::call(
                    "sqrt",
                    vec![Expr::plus(square(&args[0]), square(&args[1]))],
                ));
            }
            if reciprocal && args.len() == 1 {
                let arg = args[0].clone();
                return Ok(match name.as_str() {
                    // sec = 1/cos, csc = 1/sin, cot = cos/sin.
                    "sec" => Expr::group(Expr::over(Expr::int(1), Expr::call("cos", args))),
                    "csc" => Expr::group(Expr::over(Expr::int(1), Expr::call("sin", args))),
                    "cot" => Expr::group(Expr::over(
                        Expr::call("cos", args.clone()),
                        Expr::call("sin", args),
                    )),
                    // pH = -log10([H+]), and pOH the same for [OH-].
                    "ph" | "poh" => Expr::group(Expr::negated(Expr::call("log", args))),
                    "degrees" => Expr::group(Expr::over(
                        Expr::times(Expr::group(arg), Expr::int(180)),
                        Expr::var("pi"),
                    )),
                    "radians" => Expr::group(Expr::over(
                        Expr::times(Expr::group(arg), Expr::var("pi")),
                        Expr::int(180),
                    )),
                    _ => Expr::Factorial(Box::new(Expr::group(arg))),
                });
            }
            return Ok(Expr::Call { name, args });
        }
        // `sinn(30)`, `newtn2(...)`: a misspelled function is an error, not a product.
        if called
            && !known_fn
            && raw.chars().count() >= 3
            && self.options.shorthand
            && let Some(near) = crate::mode::closest_name(&raw)
        {
            let at = self.pos.checked_sub(1).map_or(0, |p| self.tokens[p].offset);
            return Err(ParseError::new(
                format!("unknown function `{raw}`; did you mean `{near}`?"),
                at,
            ));
        }
        // `sin 30`, `sqrt 16`: a one-argument function written without brackets.
        if known_fn
            && !called
            && crate::engine::functions::arity(&lower) == Some((1, 1))
            && self.starts_operand(0)
        {
            let arg = self.unary()?;
            return Ok(Expr::Call {
                name: lower,
                args: vec![arg],
            });
        }
        Ok(Expr::Ident(match lower.as_str() {
            "pi" => lower,
            _ => raw,
        }))
    }

    fn arguments(&mut self, open: usize) -> Result<Vec<Expr>, ParseError> {
        let mut args = Vec::new();
        if matches!(self.peek_token(), Some(Token::RParen)) {
            self.bump();
            return Ok(args);
        }
        loop {
            args.push(self.eq()?);
            if matches!(self.peek_token(), Some(Token::Comma)) {
                self.bump();
            } else {
                self.expect(&Token::RParen, open, "missing `)` for this `(`")?;
                return Ok(args);
            }
        }
    }

    fn expect(&mut self, token: &Token, at: usize, message: &str) -> Result<(), ParseError> {
        if self.peek_token() == Some(token) {
            self.bump();
            Ok(())
        } else {
            Err(ParseError::new(message, at))
        }
    }

    /// Parses `[1, 2, 3]` (vector), `[[1, 2], [3, 4]]` or `[1, 2; 3, 4]` (matrix).
    fn bracket(&mut self, open: usize) -> Result<Expr, ParseError> {
        let mut rows: Vec<Vec<Expr>> = Vec::new();
        let nested = matches!(self.peek_token(), Some(Token::LBracket));
        if nested {
            loop {
                let row_open = self.offset();
                self.expect(
                    &Token::LBracket,
                    row_open,
                    "expected `[` to start a matrix row",
                )?;
                rows.push(self.elements(row_open)?);
                if matches!(self.peek_token(), Some(Token::Comma)) {
                    self.bump();
                } else {
                    break;
                }
            }
            self.expect(&Token::RBracket, open, "missing `]` for this `[`")?;
        } else {
            rows.push(Vec::new());
            loop {
                if matches!(self.peek_token(), Some(Token::RBracket))
                    && rows.last().is_some_and(Vec::is_empty)
                {
                    self.bump();
                    break;
                }
                let item = self.convert()?;
                rows.last_mut().expect("row exists").push(item);
                match self.peek_token() {
                    Some(Token::Comma) => {
                        self.bump();
                    }
                    Some(Token::Semi) => {
                        self.bump();
                        rows.push(Vec::new());
                    }
                    _ => {
                        self.expect(&Token::RBracket, open, "missing `]` for this `[`")?;
                        break;
                    }
                }
            }
        }
        if rows.iter().any(Vec::is_empty) {
            return Err(ParseError::new("empty vector or matrix row", open));
        }
        if rows.iter().any(|r| r.len() != rows[0].len()) {
            return Err(ParseError::new(
                "matrix rows must all have the same length",
                open,
            ));
        }
        Ok(if rows.len() == 1 && !nested {
            Expr::Vector(rows.pop().expect("one row"))
        } else {
            Expr::Matrix(rows)
        })
    }

    fn elements(&mut self, open: usize) -> Result<Vec<Expr>, ParseError> {
        let mut out = Vec::new();
        loop {
            out.push(self.convert()?);
            if matches!(self.peek_token(), Some(Token::Comma)) {
                self.bump();
            } else {
                self.expect(&Token::RBracket, open, "missing `]` for this `[`")?;
                return Ok(out);
            }
        }
    }

    fn at_unit(&self) -> bool {
        match (self.peek_token(), self.peek_at(1)) {
            // `3 in` is three inches; `3 ft in m` is a conversion.
            (Some(Token::Ident(n)), next) if n == "in" => {
                !matches!(next, Some(Token::Ident(m)) if m != "to")
            }
            (Some(Token::Ident(n)), next) => {
                !is_keyword(n) && units::lookup(n).is_some() && !matches!(next, Some(Token::LParen))
            }
            _ => false,
        }
    }

    fn unit_expr(&mut self) -> Result<Unit, ParseError> {
        let mut unit = self.unit_factor()?;
        while matches!(self.peek_token(), Some(Token::Star | Token::Slash))
            && (matches!(self.peek_at(1), Some(Token::Ident(n)) if units::lookup(n).is_some())
                || (matches!(self.peek_at(1), Some(Token::LParen))
                    && matches!(self.peek_at(2), Some(Token::Ident(n)) if units::lookup(n).is_some())))
        {
            let divide = matches!(self.bump().map(|s| s.token), Some(Token::Slash));
            let next = self.unit_factor()?;
            unit = if divide {
                unit.div(&next)
            } else {
                unit.mul(&next)
            };
        }
        Ok(unit)
    }

    fn unit_factor(&mut self) -> Result<Unit, ParseError> {
        let offset = self.offset();
        let mut unit = if matches!(self.peek_token(), Some(Token::LParen)) {
            self.bump();
            let inner = self.unit_expr()?;
            self.expect(&Token::RParen, offset, "missing `)` for this `(`")?;
            inner
        } else {
            let Some(Spanned {
                token: Token::Ident(name),
                ..
            }) = self.bump()
            else {
                return Err(ParseError::new("expected a unit", offset));
            };
            let name = if name == "in" {
                "inch".to_string()
            } else {
                name
            };
            let def = units::lookup(&name)
                .ok_or_else(|| ParseError::new(format!("unknown unit `{name}`"), offset))?;
            Unit::of(def)
        };
        if matches!(self.peek_token(), Some(Token::Caret)) {
            self.bump();
            let negative = matches!(self.peek_token(), Some(Token::Minus));
            if negative {
                self.bump();
            }
            let at = self.offset();
            match self.bump().map(|s| s.token) {
                Some(Token::Number(n)) if n.is_integer() => {
                    let exp = i32::try_from(n.to_integer())
                        .map_err(|_| ParseError::new("unit exponent is too large", at))?;
                    unit = unit.powi(if negative { -exp } else { exp });
                }
                _ => return Err(ParseError::new("unit exponents must be whole numbers", at)),
            }
        }
        Ok(unit)
    }
}

/// Spelled-out names beginners type, mapped to the short command names.
fn long_name(lower: &str) -> Option<&'static str> {
    Some(match lower {
        "inverse" => "inv",
        "determinant" => "det",
        "derivative" | "differentiate" => "diff",
        "integral" => "integrate",
        "eigenvals" => "eigenvalues",
        "eigenvecs" => "eigenvectors",
        "magnitude" | "length" => "mag",
        "perm" | "permutations" => "npr",
        "choose" | "combinations" => "ncr",
        "nroot" => "root",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use num_rational::BigRational;

    fn num(n: i64) -> Expr {
        Expr::Num(BigRational::from_integer(n.into()))
    }

    fn p(input: &str) -> Expr {
        parse(input, ParseOptions::default()).unwrap()
    }

    fn ps(input: &str) -> Result<Expr, ParseError> {
        parse(
            input,
            ParseOptions {
                shorthand: true,
                units: true,
            },
        )
    }

    #[test]
    fn respects_precedence() {
        assert_eq!(
            p("1 + 2 * 3"),
            Expr::binary(BinOp::Add, num(1), Expr::binary(BinOp::Mul, num(2), num(3)))
        );
    }

    #[test]
    fn power_is_right_associative_and_binds_tighter_than_negation() {
        assert_eq!(
            p("2^3^2"),
            Expr::binary(BinOp::Pow, num(2), Expr::binary(BinOp::Pow, num(3), num(2)))
        );
        assert_eq!(
            p("-3^2"),
            Expr::Neg(Box::new(Expr::binary(BinOp::Pow, num(3), num(2))))
        );
        assert_eq!(p("2^-1"), Expr::binary(BinOp::Pow, num(2), num(-1)));
    }

    #[test]
    fn subtraction_is_left_associative() {
        assert_eq!(
            p("8 - 3 - 2"),
            Expr::binary(BinOp::Sub, Expr::binary(BinOp::Sub, num(8), num(3)), num(2))
        );
    }

    #[test]
    fn shorthand_is_gated() {
        assert!(parse("20% of 50", ParseOptions::default()).is_err());
        assert!(parse("2(3)", ParseOptions::default()).is_err());
        assert!(parse("5 km to m", ParseOptions::default()).is_err());
        assert_eq!(
            ps("20% of 50").unwrap(),
            Expr::binary(BinOp::Mul, Expr::Percent(Box::new(num(20))), num(50))
        );
        assert!(ps("2(3 + 4)").is_ok());
        assert!(ps("(1 + 2)(3 + 4)").is_ok());
        assert!(matches!(ps("5 km to m").unwrap(), Expr::Convert(..)));
    }

    #[test]
    fn implicit_multiplication_with_names() {
        assert_eq!(
            ps("2x").unwrap(),
            Expr::binary(BinOp::Mul, num(2), Expr::var("x"))
        );
        assert_eq!(ps("2(x + 1)").unwrap().names(), vec!["x"]);
        // `x(x + 1)` is a product, not a call to a function named x.
        assert!(matches!(
            ps("x(x + 1)").unwrap(),
            Expr::Binary { op: BinOp::Mul, .. }
        ));
        assert!(matches!(ps("sin(30)").unwrap(), Expr::Call { .. }));
    }

    #[test]
    fn reports_error_positions() {
        assert_eq!(parse("2 +", ParseOptions::default()).unwrap_err().offset, 3);
        assert_eq!(
            parse("(1 + 2", ParseOptions::default()).unwrap_err().offset,
            0
        );
        assert_eq!(
            parse("1 + 2)", ParseOptions::default()).unwrap_err().offset,
            5
        );
        assert!(parse("", ParseOptions::default()).is_err());
    }

    #[test]
    fn parses_calls_equations_and_systems() {
        assert_eq!(
            p("max(1, 2)"),
            Expr::Call {
                name: "max".into(),
                args: vec![num(1), num(2)]
            }
        );
        assert!(matches!(ps("2x = 4").unwrap(), Expr::Eq(..)));
        assert!(
            matches!(ps("x + y = 3; x - y = 1").unwrap(), Expr::Call { name, args } if name == "system" && args.len() == 2)
        );
    }

    #[test]
    fn parses_quantities_and_units() {
        let q = p("5 km/h");
        assert!(matches!(q, Expr::Qty(..)));
        // A division by a plain number is not part of the unit.
        assert!(matches!(
            p("10 m / 2 s"),
            Expr::Binary { op: BinOp::Div, .. }
        ));
        assert!(matches!(p("-5 m"), Expr::Qty(s, _) if s.to_f64() == -5.0));
    }

    #[test]
    fn parses_ratios_factorials_and_percent() {
        assert!(matches!(p("3:4"), Expr::Ratio(..)));
        assert!(matches!(p("5!"), Expr::Factorial(..)));
        assert!(matches!(p("5%"), Expr::Percent(..)));
    }

    #[test]
    fn parses_vectors_and_matrices() {
        assert!(matches!(p("[1, 2, 3]"), Expr::Vector(v) if v.len() == 3));
        assert!(matches!(p("[[1, 2], [3, 4]]"), Expr::Matrix(m) if m.len() == 2));
        assert!(matches!(p("[1, 2; 3, 4]"), Expr::Matrix(m) if m.len() == 2));
        assert!(matches!(p("[[1, 2, 3]]"), Expr::Matrix(m) if m.len() == 1));
        assert!(parse("[[1, 2], [3]]", ParseOptions::default()).is_err());
        assert!(parse("[1, 2", ParseOptions::default()).is_err());
    }
}
