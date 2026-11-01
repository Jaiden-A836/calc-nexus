//! Pratt-style parser producing an [`Expr`].
//!
//! Grammar (lowest to highest precedence):
//! ```text
//! add     := mul (("+" | "-") mul)*
//! mul     := unary (("*" | "/" | "of"* | implicit) unary)*
//! unary   := ("-" | "+") unary | power
//! power   := postfix ("^" unary)?          (right associative)
//! postfix := atom "%"*
//! atom    := number | name | name "(" args ")" | "(" add ")"
//! ```
//! `*` marks operators only accepted when [`ParseOptions::shorthand`] is set.

use num_traits::Zero;

use crate::error::ParseError;
use crate::expr::{BinOp, Expr};
use crate::lexer::{Spanned, Token, lex};

#[derive(Debug, Clone, Copy, Default)]
pub struct ParseOptions {
    /// Accept `x% of y` and implicit multiplication such as `2(3+4)`.
    pub shorthand: bool,
}

pub fn parse(input: &str, options: ParseOptions) -> Result<Expr, ParseError> {
    let tokens = lex(input)?;
    if tokens.is_empty() {
        return Err(ParseError::new("empty expression", 0));
    }
    let mut parser = Parser {
        tokens,
        pos: 0,
        end: input.len(),
        options,
    };
    let expr = parser.add()?;
    match parser.peek() {
        None => Ok(expr),
        Some(Spanned {
            token: Token::RParen,
            offset,
        }) => Err(ParseError::new("unmatched `)`", *offset)),
        Some(s) => Err(ParseError::new(
            format!("unexpected {}", s.token.describe()),
            s.offset,
        )),
    }
}

struct Parser {
    tokens: Vec<Spanned>,
    pos: usize,
    end: usize,
    options: ParseOptions,
}

impl Parser {
    fn peek(&self) -> Option<&Spanned> {
        self.tokens.get(self.pos)
    }

    fn peek_token(&self) -> Option<&Token> {
        self.peek().map(|s| &s.token)
    }

    fn bump(&mut self) -> Option<Spanned> {
        let t = self.tokens.get(self.pos).cloned();
        self.pos += 1;
        t
    }

    fn offset(&self) -> usize {
        self.peek().map_or(self.end, |s| s.offset)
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
                Some(Token::Star) => {
                    self.bump();
                }
                Some(Token::Slash) => {
                    self.bump();
                    let rhs = self.unary()?;
                    lhs = Expr::binary(BinOp::Div, lhs, rhs);
                    continue;
                }
                Some(Token::Ident(name)) if self.options.shorthand && name == "of" => {
                    self.bump();
                }
                Some(Token::LParen | Token::Ident(_))
                    if self.options.shorthand && self.can_imply_multiplication(&lhs) => {}
                _ => break,
            }
            let rhs = self.unary()?;
            lhs = Expr::binary(BinOp::Mul, lhs, rhs);
        }
        Ok(lhs)
    }

    /// Implicit multiplication follows a number or a parenthesised group.
    fn can_imply_multiplication(&self, lhs: &Expr) -> bool {
        matches!(lhs, Expr::Num(_) | Expr::Group(_))
            || matches!(lhs, Expr::Binary { op: BinOp::Mul, rhs, .. }
                if matches!(**rhs, Expr::Num(_) | Expr::Group(_)))
    }

    fn unary(&mut self) -> Result<Expr, ParseError> {
        match self.peek_token() {
            Some(Token::Minus) => {
                self.bump();
                let operand = self.unary()?;
                Ok(match operand {
                    Expr::Num(n) if !n.is_zero() => Expr::Num(-n),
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
        while matches!(self.peek_token(), Some(Token::Percent)) {
            self.bump();
            expr = Expr::Percent(Box::new(expr));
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
            Token::Number(n) => Ok(Expr::Num(n)),
            Token::Ident(name) => {
                if matches!(self.peek_token(), Some(Token::LParen)) {
                    self.bump();
                    let args = self.arguments()?;
                    Ok(Expr::Call { name, args })
                } else {
                    Ok(Expr::Ident(name))
                }
            }
            Token::LParen => {
                let inner = self.add()?;
                self.expect_rparen(spanned.offset)?;
                Ok(Expr::Group(Box::new(inner)))
            }
            other => Err(ParseError::new(
                format!("expected a value but found {}", other.describe()),
                spanned.offset,
            )),
        }
    }

    fn arguments(&mut self) -> Result<Vec<Expr>, ParseError> {
        let open = self.tokens[self.pos - 1].offset;
        let mut args = Vec::new();
        if matches!(self.peek_token(), Some(Token::RParen)) {
            self.bump();
            return Ok(args);
        }
        loop {
            args.push(self.add()?);
            if matches!(self.peek_token(), Some(Token::Comma)) {
                self.bump();
            } else {
                self.expect_rparen(open)?;
                return Ok(args);
            }
        }
    }

    fn expect_rparen(&mut self, open_offset: usize) -> Result<(), ParseError> {
        match self.peek_token() {
            Some(Token::RParen) => {
                self.bump();
                Ok(())
            }
            _ => Err(ParseError::new("missing `)` for this `(`", open_offset)),
        }
    }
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
        parse(input, ParseOptions { shorthand: true })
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
        assert_eq!(
            ps("20% of 50").unwrap(),
            Expr::binary(BinOp::Mul, Expr::Percent(Box::new(num(20))), num(50))
        );
        assert!(ps("2(3 + 4)").is_ok());
        assert!(ps("(1 + 2)(3 + 4)").is_ok());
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
    fn parses_calls() {
        assert_eq!(
            p("max(1, 2)"),
            Expr::Call {
                name: "max".into(),
                args: vec![num(1), num(2)]
            }
        );
    }
}
