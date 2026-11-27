//! Converts input text into tokens.

use num_bigint::BigInt;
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
    Bang,
    Colon,
    Eq,
    Lt,
    Le,
    Gt,
    Ge,
    Semi,
    LParen,
    RParen,
    Bar,
    LBracket,
    RBracket,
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
            Token::Bang => "`!`".into(),
            Token::Colon => "`:`".into(),
            Token::Eq => "`=`".into(),
            Token::Lt => "`<`".into(),
            Token::Le => "`<=`".into(),
            Token::Gt => "`>`".into(),
            Token::Ge => "`>=`".into(),
            Token::Semi => "`;`".into(),
            Token::Bar => "`|`".into(),
            Token::LParen => "`(`".into(),
            Token::RParen => "`)`".into(),
            Token::LBracket => "`[`".into(),
            Token::RBracket => "`]`".into(),
            Token::Comma => "`,`".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spanned {
    pub token: Token,
    pub offset: usize,
}

/// Largest accepted power of ten in scientific notation.
const MAX_E_NOTATION: u32 = 1000;

fn is_ident_start(c: char) -> bool {
    c.is_alphabetic() || c == '_' || c == '°'
}

fn is_ident_char(c: char) -> bool {
    (c.is_alphanumeric() && !matches!(c, '²' | '³')) || c == '_' || c == '°'
}

pub fn lex(input: &str) -> Result<Vec<Spanned>, ParseError> {
    let mut tokens = Vec::new();
    let mut chars = input.char_indices().peekable();

    while let Some(&(offset, c)) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        if c == '0' {
            // 0xFF, 0b1010, 0o17
            let mut look = chars.clone();
            look.next();
            let radix = match look.next() {
                Some((_, 'x' | 'X')) => 16,
                Some((_, 'b' | 'B')) => 2,
                Some((_, 'o' | 'O')) => 8,
                _ => 0,
            };
            if radix != 0 {
                let start = offset + 2;
                let mut end = start;
                while let Some(&(i, ch)) = look.peek() {
                    if !(ch.is_digit(radix) || ch == '_') {
                        break;
                    }
                    end = i + ch.len_utf8();
                    look.next();
                }
                let digits = input[start..end].replace('_', "");
                if digits.is_empty() || input[end..].starts_with(|ch: char| ch.is_alphanumeric()) {
                    return Err(ParseError::new(
                        format!("invalid number `{}`", &input[offset..end.max(start)]),
                        offset,
                    ));
                }
                let value = BigInt::parse_bytes(digits.as_bytes(), radix)
                    .ok_or_else(|| ParseError::new("invalid number", offset))?;
                chars = look;
                tokens.push(Spanned {
                    token: Token::Number(BigRational::from_integer(value)),
                    offset,
                });
                continue;
            }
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
            let invalid =
                || ParseError::new(format!("invalid number `{}`", &input[offset..end]), offset);
            let mut value = (dots <= 1)
                .then(|| parse_decimal(&text))
                .flatten()
                .ok_or_else(invalid)?;

            // Scientific notation: 1.5e3, 2E-4 (the exponent must have digits).
            let rest = &input[end..];
            if let Some(len) = exponent_len(rest) {
                let digits: String = rest[1..len].to_string();
                let exp: i32 = digits.parse().map_err(|_| invalid())?;
                if exp.unsigned_abs() > MAX_E_NOTATION {
                    return Err(ParseError::new("exponent is too large", end));
                }
                let scale = BigRational::from_integer(BigInt::from(10).pow(exp.unsigned_abs()));
                value = if exp < 0 {
                    value / scale
                } else {
                    value * scale
                };
                for _ in 0..rest[..len].chars().count() {
                    chars.next();
                }
            }
            tokens.push(Spanned {
                token: Token::Number(value),
                offset,
            });
            continue;
        }
        if is_ident_start(c) {
            let mut end = offset;
            while let Some(&(i, ch)) = chars.peek() {
                if !is_ident_char(ch) {
                    break;
                }
                end = i + ch.len_utf8();
                chars.next();
            }
            let name = match &input[offset..end] {
                "π" => "pi",
                other => other,
            };
            tokens.push(Spanned {
                token: Token::Ident(name.to_string()),
                offset,
            });
            continue;
        }
        chars.next();
        match c {
            '√' => {
                tokens.push(Spanned {
                    token: Token::Ident("sqrt".into()),
                    offset,
                });
                continue;
            }
            '∛' => {
                tokens.push(Spanned {
                    token: Token::Ident("cbrt".into()),
                    offset,
                });
                continue;
            }
            '²' | '³' => {
                tokens.push(Spanned {
                    token: Token::Caret,
                    offset,
                });
                tokens.push(Spanned {
                    token: Token::Number(BigRational::from_integer(BigInt::from(if c == '²' {
                        2
                    } else {
                        3
                    }))),
                    offset,
                });
                continue;
            }
            _ => {}
        }
        let token = match c {
            '+' => Token::Plus,
            '-' | '−' => Token::Minus,
            '*' if matches!(chars.peek(), Some(&(_, '*'))) => {
                chars.next();
                Token::Caret
            }
            '*' | '×' | '·' => Token::Star,
            '/' | '÷' => Token::Slash,
            '^' => Token::Caret,
            '%' => Token::Percent,
            '!' => Token::Bang,
            ':' => Token::Colon,
            '=' => Token::Eq,
            '<' | '>' => {
                let or_equal = matches!(chars.peek(), Some(&(_, '=')));
                if or_equal {
                    chars.next();
                }
                match (c, or_equal) {
                    ('<', false) => Token::Lt,
                    ('<', true) => Token::Le,
                    (_, false) => Token::Gt,
                    (_, true) => Token::Ge,
                }
            }
            '≤' => Token::Le,
            '≥' => Token::Ge,
            ';' => Token::Semi,
            '|' => Token::Bar,
            '(' => Token::LParen,
            ')' => Token::RParen,
            '[' => Token::LBracket,
            ']' => Token::RBracket,
            ',' => Token::Comma,
            'π' => Token::Ident("pi".into()),
            '√' => Token::Ident("sqrt".into()),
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

/// Length in bytes of an `e[+-]digits` suffix at the start of `rest`, if any.
fn exponent_len(rest: &str) -> Option<usize> {
    let mut it = rest.char_indices();
    let (_, first) = it.next()?;
    if first != 'e' && first != 'E' {
        return None;
    }
    let mut len = 1;
    let mut next = it.next()?;
    if next.1 == '+' || next.1 == '-' {
        len += 1;
        next = it.next()?;
    }
    if !next.1.is_ascii_digit() {
        return None;
    }
    len += 1;
    for (_, c) in it {
        if c.is_ascii_digit() {
            len += 1;
        } else {
            break;
        }
    }
    // `2e3x` is fine, but `2ex` is not an exponent; the check above handles it.
    Some(len)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(input: &str) -> Vec<Token> {
        lex(input).unwrap().into_iter().map(|s| s.token).collect()
    }

    fn num(s: &str) -> Token {
        Token::Number(parse_decimal(s).unwrap())
    }

    #[test]
    fn lexes_operators_and_unicode_aliases() {
        assert_eq!(kinds("1 × 2 ÷ 3 − 4"), kinds("1 * 2 / 3 - 4"));
        assert_eq!(
            kinds("√ π"),
            vec![Token::Ident("sqrt".into()), Token::Ident("pi".into())]
        );
    }

    #[test]
    fn preserves_identifier_case() {
        assert_eq!(
            kinds("Of N"),
            vec![Token::Ident("Of".into()), Token::Ident("N".into())]
        );
        assert_eq!(kinds("°C"), vec![Token::Ident("°C".into())]);
    }

    #[test]
    fn scientific_notation() {
        assert_eq!(kinds("1.5e3"), vec![num("1500")]);
        assert_eq!(kinds("2E-4"), vec![num("0.0002")]);
        assert_eq!(kinds("3e+2"), vec![num("300")]);
        // Not an exponent: `2e` is two tokens (2 and the constant e).
        assert_eq!(kinds("2e"), vec![num("2"), Token::Ident("e".into())]);
        assert!(lex("1e99999").is_err());
    }

    #[test]
    fn rejects_malformed_numbers_and_characters() {
        assert!(lex("1.2.3").is_err());
        assert!(lex(".").is_err());
        assert_eq!(lex("2 $ 3").unwrap_err().offset, 2);
    }
}
