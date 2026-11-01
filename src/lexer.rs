//! Converts input text into tokens.

use num_rational::BigRational;

use crate::error::ParseError;
use crate::number::parse_decimal;

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Number(BigRational),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Percent,
    LParen,
    RParen,
    Comma,
}

impl Token {
    pub fn describe(&self) -> String {
        match self {
            Token::Number(_) => "a number".into(),
            Token::Ident(name) => format!("`{name}`"),
            Token::Plus => "`+`".into(),
            Token::Minus => "`-`".into(),
            Token::Star => "`*`".into(),
            Token::Slash => "`/`".into(),
            Token::Caret => "`^`".into(),
            Token::Percent => "`%`".into(),
            Token::LParen => "`(`".into(),
            Token::RParen => "`)`".into(),
            Token::Comma => "`,`".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spanned {
    pub token: Token,
    pub offset: usize,
}

pub fn lex(input: &str) -> Result<Vec<Spanned>, ParseError> {
    let mut tokens = Vec::new();
    let mut chars = input.char_indices().peekable();

    while let Some(&(offset, c)) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        if c.is_ascii_digit() || c == '.' {
            let mut end = offset;
            let mut dots = 0;
            while let Some(&(i, ch)) = chars.peek() {
                if ch == '.' {
                    dots += 1;
                } else if !ch.is_ascii_digit() && ch != '_' {
                    break;
                }
                end = i + ch.len_utf8();
                chars.next();
            }
            let text = input[offset..end].replace('_', "");
            let value = (dots <= 1)
                .then(|| parse_decimal(&text))
                .flatten()
                .ok_or_else(|| {
                    ParseError::new(format!("invalid number `{}`", &input[offset..end]), offset)
                })?;
            tokens.push(Spanned {
                token: Token::Number(value),
                offset,
            });
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let mut end = offset;
            while let Some(&(i, ch)) = chars.peek() {
                if !(ch.is_alphanumeric() || ch == '_') {
                    break;
                }
                end = i + ch.len_utf8();
                chars.next();
            }
            let name = input[offset..end].to_lowercase();
            tokens.push(Spanned {
                token: Token::Ident(name),
                offset,
            });
            continue;
        }
        chars.next();
        let token = match c {
            '+' => Token::Plus,
            '-' | '−' => Token::Minus,
            '*' | '×' | '·' => Token::Star,
            '/' | '÷' => Token::Slash,
            '^' => Token::Caret,
            '%' => Token::Percent,
            '(' => Token::LParen,
            ')' => Token::RParen,
            ',' => Token::Comma,
            other => {
                return Err(ParseError::new(
                    format!("unexpected character `{other}`"),
                    offset,
                ));
            }
        };
        tokens.push(Spanned { token, offset });
    }
    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(input: &str) -> Vec<Token> {
        lex(input).unwrap().into_iter().map(|s| s.token).collect()
    }

    #[test]
    fn lexes_operators_and_unicode_aliases() {
        assert_eq!(kinds("1 × 2 ÷ 3 − 4"), kinds("1 * 2 / 3 - 4"),);
    }

    #[test]
    fn lowercases_identifiers() {
        assert_eq!(kinds("Of"), vec![Token::Ident("of".into())]);
    }

    #[test]
    fn rejects_malformed_numbers_and_characters() {
        assert!(lex("1.2.3").is_err());
        assert!(lex(".").is_err());
        assert_eq!(lex("2 $ 3").unwrap_err().offset, 2);
    }
}
