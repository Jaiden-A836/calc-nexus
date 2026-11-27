//! Whole numbers written in binary, octal and hexadecimal: `255 to hex`, `bin(10)`.

use num_bigint::BigInt;
use num_traits::{Num, ToPrimitive, Zero};

use crate::error::EvalError;
use crate::solution::{Answer, Item, Solution, Step, Verification};

use super::algebra::steps_solution;

fn base_of(word: &str) -> Option<(u32, &'static str)> {
    match word {
        "hex" | "hexadecimal" => Some((16, "hexadecimal")),
        "bin" | "binary" => Some((2, "binary")),
        "oct" | "octal" => Some((8, "octal")),
        "dec" | "decimal" => Some((10, "decimal")),
        _ => None,
    }
}

fn parse_number(text: &str) -> Option<BigInt> {
    let t = text.trim().replace('_', "");
    let lower = t.to_ascii_lowercase();
    for (prefix, radix) in [("0x", 16), ("0b", 2), ("0o", 8)] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            return BigInt::from_str_radix(rest, radix).ok();
        }
    }
    (!t.is_empty() && t.chars().all(|c| c.is_ascii_digit())).then(|| t.parse().ok())?
}

/// `(number, target base)` for `255 to hex`, `0xFF to dec` and `hex(255)`.
pub fn request(input: &str) -> Option<(BigInt, u32, &'static str)> {
    let lower = input.trim().to_ascii_lowercase();
    if let Some((num, word)) = lower
        .rsplit_once(" to ")
        .or_else(|| lower.rsplit_once(" in "))
    {
        let (base, name) = base_of(word.trim())?;
        return Some((parse_number(num)?, base, name));
    }
    let open = lower.find('(')?;
    let inner = lower[open + 1..].strip_suffix(')')?;
    let (base, name) = base_of(&lower[..open])?;
    Some((parse_number(inner)?, base, name))
}

pub fn convert(n: &BigInt, base: u32, name: &str) -> Result<Solution, EvalError> {
    let text = n.to_str_radix(base).to_uppercase();
    let mut steps = Vec::new();
    if base != 10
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
    let verification = if back == *n || (n.is_zero() && text == "0") {
        Verification::Verified(format!("reading {text} back in base {base} gives {n}"))
    } else {
        Verification::Failed("the converted digits do not read back to the same number".into())
    };
    Ok(steps_solution(
        &format!("Convert to {name}"),
        Item::Text(n.to_string()),
        steps,
        Answer::Items(vec![Item::Text(format!(
            "{n} = {text} ({name}, base {base})"
        ))]),
        verification,
        false,
    ))
}
