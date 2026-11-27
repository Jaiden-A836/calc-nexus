//! Number bases and bit operations: `255 to hex`, `0xFF to bin`, `12 xor 10`, `twos(-5, 8)`.

use num_bigint::BigInt;
use num_integer::Integer;
use num_traits::{Num, Signed, ToPrimitive, Zero};

use crate::error::EvalError;
use crate::solution::{Answer, Item, Solution, Step, Verification};

use super::algebra::steps_solution;

fn base_of(word: &str) -> Option<(u32, String)> {
    let word = word.trim();
    let named = match word {
        "hex" | "hexadecimal" => Some((16, "hexadecimal")),
        "bin" | "binary" => Some((2, "binary")),
        "oct" | "octal" => Some((8, "octal")),
        "dec" | "decimal" => Some((10, "decimal")),
        _ => None,
    };
    if let Some((b, n)) = named {
        return Some((b, n.to_string()));
    }
    let digits = word.strip_prefix("base")?;
    let b: u32 = digits
        .trim()
        .parse()
        .ok()
        .filter(|b| (2..=36).contains(b))?;
    Some((b, format!("base {b}")))
}

/// A whole number in `radix`. In base 10 a `0x`, `0b` or `0o` prefix is also read.
fn parse_number(text: &str, radix: u32) -> Option<BigInt> {
    let t = text.trim().replace('_', "");
    let (negative, t) = match t.strip_prefix('-') {
        Some(rest) => (true, rest.trim().to_string()),
        None => (false, t),
    };
    let lower = t.to_ascii_lowercase();
    let mut value = None;
    if radix == 10 {
        for (prefix, r) in [("0x", 16), ("0b", 2), ("0o", 8)] {
            if let Some(rest) = lower.strip_prefix(prefix) {
                value = Some(BigInt::from_str_radix(rest, r).ok()?);
                break;
            }
        }
    }
    let value = match value {
        Some(v) => v,
        None if !lower.is_empty() && lower.chars().all(|c| c.is_digit(radix)) => {
            BigInt::from_str_radix(&lower, radix).ok()?
        }
        None => return None,
    };
    Some(if negative { -value } else { value })
}

pub enum Request {
    Convert {
        n: BigInt,
        base: u32,
        name: String,
    },
    Bitwise {
        op: &'static str,
        a: BigInt,
        b: BigInt,
    },
    Shift {
        left: bool,
        a: BigInt,
        by: u32,
    },
    Not {
        a: BigInt,
    },
    Twos {
        n: BigInt,
        bits: u32,
    },
}

pub fn request(input: &str) -> Option<Request> {
    let lower = input.trim().to_ascii_lowercase();
    // `255 to hex`, `0xFF to bin`, `1010 bin to dec`, `zz base 36 to dec`.
    if let Some((left, word)) = lower
        .rsplit_once(" to ")
        .or_else(|| lower.rsplit_once(" in "))
    {
        let (base, name) = base_of(word)?;
        let (num, from) = match left.rfind(" base ") {
            Some(at) => (&left[..at], base_of(&left[at + 1..])?.0),
            None => match left.rsplit_once(' ') {
                Some((num, w)) if base_of(w).is_some() => (num, base_of(w)?.0),
                _ => (left, 10),
            },
        };
        return Some(Request::Convert {
            n: parse_number(num, from)?,
            base,
            name,
        });
    }
    for (token, op) in [
        (" and ", "AND"),
        (" or ", "OR"),
        (" xor ", "XOR"),
        (" & ", "AND"),
        (" | ", "OR"),
    ] {
        if let Some((a, b)) = lower.split_once(token)
            && let (Some(a), Some(b)) = (parse_number(a, 10), parse_number(b, 10))
        {
            return Some(Request::Bitwise { op, a, b });
        }
    }
    for (token, left) in [("<<", true), (">>", false)] {
        if let Some((a, b)) = lower.split_once(token)
            && let (Some(a), Some(b)) = (parse_number(a, 10), parse_number(b, 10))
            && let Some(by) = b.to_u32().filter(|b| *b <= 4096)
        {
            return Some(Request::Shift { left, a, by });
        }
    }
    let open = lower.find('(')?;
    let inner = lower[open + 1..].strip_suffix(')')?;
    let name = lower[..open].trim();
    if let Some((base, nm)) = base_of(name) {
        return Some(Request::Convert {
            n: parse_number(inner, 10)?,
            base,
            name: nm,
        });
    }
    let args: Vec<&str> = inner.split(',').map(str::trim).collect();
    let num = |i: usize| args.get(i).and_then(|t| parse_number(t, 10));
    match (name, args.len()) {
        ("and" | "or" | "xor", 2) => Some(Request::Bitwise {
            op: match name {
                "and" => "AND",
                "or" => "OR",
                _ => "XOR",
            },
            a: num(0)?,
            b: num(1)?,
        }),
        ("shl" | "shr", 2) => Some(Request::Shift {
            left: name == "shl",
            a: num(0)?,
            by: num(1)?.to_u32().filter(|b| *b <= 4096)?,
        }),
        ("not", 1) => Some(Request::Not { a: num(0)? }),
        ("twos" | "twos_complement", 2) => Some(Request::Twos {
            n: num(0)?,
            bits: num(1)?.to_u32().filter(|b| (1..=128).contains(b))?,
        }),
        ("twos" | "twos_complement", 1) => Some(Request::Twos {
            n: num(0)?,
            bits: 8,
        }),
        _ => None,
    }
}

fn forms(n: &BigInt) -> String {
    format!(
        "decimal {n}, hexadecimal {}, binary {}, octal {}",
        n.to_str_radix(16).to_uppercase(),
        n.to_str_radix(2),
        n.to_str_radix(8)
    )
}

pub fn run(request: &Request) -> Result<Solution, EvalError> {
    match request {
        Request::Convert { n, base, name } => convert(n, *base, name),
        Request::Bitwise { op, a, b } => bitwise(op, a, b),
        Request::Shift { left, a, by } => {
            let symbol = if *left { "<<" } else { ">>" };
            let result = if *left { a << *by } else { a >> *by };
            let factor = BigInt::from(1) << *by;
            let check = if *left {
                a * &factor
            } else {
                a.div_floor(&factor)
            };
            Ok(steps_solution(
                &format!("{a} {symbol} {by}"),
                Item::Text(format!("{a} {symbol} {by}")),
                vec![Step::note(
                    Item::Text(format!(
                        "{} 2^{by} = {factor}",
                        if *left {
                            "multiply by"
                        } else {
                            "divide (rounding down) by"
                        }
                    )),
                    "A shift moves every bit; one place is a factor of 2",
                )],
                Answer::Items(vec![Item::Text(forms(&result))]),
                if check == result {
                    Verification::Verified(
                        "multiplying or dividing by a power of 2 gives the same result".into(),
                    )
                } else {
                    Verification::Failed("the shift differs from the power-of-2 result".into())
                },
                false,
            ))
        }
        Request::Not { a } => {
            let result: BigInt = -a.clone() - 1;
            Ok(steps_solution(
                &format!("NOT {a}"),
                Item::Text(format!("NOT {a}")),
                vec![Step::note(
                    Item::Text(format!("NOT {a} = -{a} - 1 = {result}")),
                    "Flipping every bit of a whole number (two's complement) gives -n - 1",
                )],
                Answer::Items(vec![Item::Text(result.to_string())]),
                if &result + a + 1 == BigInt::zero() {
                    Verification::Verified("NOT n + n + 1 = 0".into())
                } else {
                    Verification::Failed("NOT n + n + 1 is not 0".into())
                },
                false,
            ))
        }
        Request::Twos { n, bits } => twos(n, *bits),
    }
}

fn bitwise(op: &str, a: &BigInt, b: &BigInt) -> Result<Solution, EvalError> {
    if a.is_negative() || b.is_negative() {
        return Err(EvalError::Invalid(
            "bitwise operations need whole numbers that are zero or more; use twos(n, bits) for negative numbers".into(),
        ));
    }
    let result = match op {
        "AND" => a & b,
        "OR" => a | b,
        _ => a ^ b,
    };
    let width = a.bits().max(b.bits()).max(result.bits()).max(1) as usize;
    let row = |x: &BigInt| format!("{:>width$}", x.to_str_radix(2));
    let working = format!(
        "    {}\n{op:<4}{}\n    {}\n    {}",
        row(a),
        row(b),
        "-".repeat(width),
        row(&result)
    );
    // Independent check: rebuild the result one bit at a time.
    let mut again = BigInt::zero();
    for k in 0..width as u64 {
        let (x, y) = (a.bit(k), b.bit(k));
        let bit = match op {
            "AND" => x && y,
            "OR" => x || y,
            _ => x != y,
        };
        if bit {
            again += BigInt::from(1) << k;
        }
    }
    Ok(steps_solution(
        &format!("{a} {op} {b}"),
        Item::Text(format!("{a} {op} {b}")),
        vec![Step::note(
            Item::Text(working),
            format!("Write both numbers in binary and apply {op} to each pair of bits"),
        )],
        Answer::Items(vec![Item::Text(forms(&result))]),
        if again == result {
            Verification::Verified("rebuilding the result bit by bit gives the same number".into())
        } else {
            Verification::Failed("the bit-by-bit result differs".into())
        },
        false,
    ))
}

fn twos(n: &BigInt, bits: u32) -> Result<Solution, EvalError> {
    let modulus = BigInt::from(1) << bits;
    let lo = -(BigInt::from(1) << (bits - 1));
    let hi = (BigInt::from(1) << (bits - 1)) - 1;
    if *n < lo || *n > hi {
        return Err(EvalError::Domain(format!(
            "{n} does not fit in {bits} bits; the range is {lo} to {hi}"
        )));
    }
    let pattern = if n.is_negative() {
        n + &modulus
    } else {
        n.clone()
    };
    let text = format!(
        "{:0>width$}",
        pattern.to_str_radix(2),
        width = bits as usize
    );
    let hex = format!(
        "{:0>width$}",
        pattern.to_str_radix(16).to_uppercase(),
        width = (bits as usize).div_ceil(4)
    );
    let back = {
        let p = BigInt::from_str_radix(&text, 2).unwrap_or_default();
        if p > hi { p - &modulus } else { p }
    };
    Ok(steps_solution(
        &format!("{bits}-bit two's complement"),
        Item::Text(n.to_string()),
        vec![Step::note(
            Item::Text(if n.is_negative() {
                format!("{n} + 2^{bits} = {n} + {modulus} = {pattern}")
            } else {
                format!("{n} is not negative, so it is written as usual")
            }),
            "A negative number is stored as n + 2^bits",
        )],
        Answer::Items(vec![Item::Text(format!(
            "{n} = {text} (binary) = {hex} (hex), in {bits} bits"
        ))]),
        if back == *n {
            Verification::Verified(
                "reading the bits back as a signed number gives the same value".into(),
            )
        } else {
            Verification::Failed("the bits do not read back to the same value".into())
        },
        false,
    ))
}

pub fn convert(n: &BigInt, base: u32, name: &str) -> Result<Solution, EvalError> {
    let text = n.to_str_radix(base).to_uppercase();
    let mut steps = Vec::new();
    if base != 10
        && !n.is_negative()
        && let Some(mut value) = n.to_u128()
    {
        let mut rows = Vec::new();
        while value > 0 && rows.len() < 130 {
            let digit = value % u128::from(base);
            rows.push(format!(
                "{value} ÷ {base} = {} remainder {digit}",
                value / u128::from(base)
            ));
            value /= u128::from(base);
        }
        if !rows.is_empty() {
            steps.push(Step::note(
                Item::Text(rows.join("\n")),
                format!("Divide by {base} repeatedly and keep the remainders"),
            ));
            steps.push(Step::note(
                Item::Text(text.clone()),
                "Read the remainders from last to first (10 is A, 11 is B, and so on)",
            ));
        }
    }
    let back = BigInt::from_str_radix(&text, base).unwrap_or_default();
    let verification = if back == *n {
        Verification::Verified(format!("reading {text} back in base {base} gives {n}"))
    } else {
        Verification::Failed("the converted digits do not read back to the same number".into())
    };
    let mut solution = steps_solution(
        &format!("Convert to {name}"),
        Item::Text(n.to_string()),
        steps,
        Answer::Items(vec![Item::Text(if name.starts_with("base") {
            format!("{n} = {text} ({name})")
        } else {
            format!("{n} = {text} ({name}, base {base})")
        })]),
        verification,
        false,
    );
    if base != 10 && !n.is_zero() && !n.is_negative() {
        solution.notices.push(format!("All forms: {}", forms(n)));
    }
    Ok(solution)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(input: &str) -> String {
        let r = request(input).expect("recognised");
        let s = run(&r).expect("runs");
        match s.answer {
            Answer::Items(items) => format!("{:?}", items),
            _ => String::new(),
        }
    }

    #[test]
    fn converts_between_bases() {
        assert!(answer("255 to hex").contains("FF"));
        assert!(answer("0xFF to bin").contains("11111111"));
        assert!(answer("1010 bin to dec").contains("10 = 10"));
        assert!(answer("zz base 36 to dec").contains("1295"));
    }

    #[test]
    fn bit_operations() {
        assert!(answer("12 and 10").contains("decimal 8"));
        assert!(answer("12 xor 10").contains("decimal 6"));
        assert!(answer("1 << 4").contains("decimal 16"));
        assert!(answer("twos(-5, 8)").contains("11111011"));
    }

    #[test]
    fn leaves_other_input_alone() {
        assert!(request("2 + 2").is_none());
        assert!(request("5 km to mi").is_none());
        assert!(request("x or y").is_none());
    }
}
