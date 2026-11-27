//! Molar mass and mass percent of a chemical formula such as `Ca(OH)2` or `CuSO4·5H2O`.

use std::collections::BTreeMap;

use num_bigint::BigInt;
use num_rational::BigRational;
use num_traits::{ToPrimitive, Zero};

use crate::error::EvalError;
use crate::render::rational_text;
use crate::solution::{Answer, Item, Solution, Step, Verification};

use super::algebra::steps_solution;

/// Standard atomic weights in g/mol, rounded to the usual textbook precision.
const ELEMENTS: &[(&str, &str)] = &[
    ("H", "1.008"),
    ("He", "4.0026"),
    ("Li", "6.94"),
    ("Be", "9.0122"),
    ("B", "10.81"),
    ("C", "12.011"),
    ("N", "14.007"),
    ("O", "15.999"),
    ("F", "18.998"),
    ("Ne", "20.180"),
    ("Na", "22.990"),
    ("Mg", "24.305"),
    ("Al", "26.982"),
    ("Si", "28.085"),
    ("P", "30.974"),
    ("S", "32.06"),
    ("Cl", "35.45"),
    ("Ar", "39.948"),
    ("K", "39.098"),
    ("Ca", "40.078"),
    ("Sc", "44.956"),
    ("Ti", "47.867"),
    ("V", "50.942"),
    ("Cr", "51.996"),
    ("Mn", "54.938"),
    ("Fe", "55.845"),
    ("Co", "58.933"),
    ("Ni", "58.693"),
    ("Cu", "63.546"),
    ("Zn", "65.38"),
    ("Ga", "69.723"),
    ("Ge", "72.630"),
    ("As", "74.922"),
    ("Se", "78.971"),
    ("Br", "79.904"),
    ("Kr", "83.798"),
    ("Rb", "85.468"),
    ("Sr", "87.62"),
    ("Y", "88.906"),
    ("Zr", "91.224"),
    ("Nb", "92.906"),
    ("Mo", "95.95"),
    ("Ru", "101.07"),
    ("Rh", "102.91"),
    ("Pd", "106.42"),
    ("Ag", "107.87"),
    ("Cd", "112.41"),
    ("In", "114.82"),
    ("Sn", "118.71"),
    ("Sb", "121.76"),
    ("Te", "127.60"),
    ("I", "126.90"),
    ("Xe", "131.29"),
    ("Cs", "132.91"),
    ("Ba", "137.33"),
    ("La", "138.91"),
    ("Ce", "140.12"),
    ("Pr", "140.91"),
    ("Nd", "144.24"),
    ("Sm", "150.36"),
    ("Eu", "151.96"),
    ("Gd", "157.25"),
    ("Tb", "158.93"),
    ("Dy", "162.50"),
    ("Ho", "164.93"),
    ("Er", "167.26"),
    ("Tm", "168.93"),
    ("Yb", "173.05"),
    ("Lu", "174.97"),
    ("Hf", "178.49"),
    ("Ta", "180.95"),
    ("W", "183.84"),
    ("Re", "186.21"),
    ("Os", "190.23"),
    ("Ir", "192.22"),
    ("Pt", "195.08"),
    ("Au", "196.97"),
    ("Hg", "200.59"),
    ("Tl", "204.38"),
    ("Pb", "207.2"),
    ("Bi", "208.98"),
    ("Rn", "222"),
    ("Ra", "226"),
    ("Th", "232.04"),
    ("U", "238.03"),
    ("Pu", "244"),
];

fn decimal(text: &str) -> BigRational {
    let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
    let digits: BigInt = format!("{whole}{frac}").parse().unwrap_or_default();
    BigRational::new(digits, BigInt::from(10).pow(frac.len() as u32))
}

fn weight(symbol: &str) -> Option<BigRational> {
    ELEMENTS
        .iter()
        .find(|(s, _)| *s == symbol)
        .map(|(_, w)| decimal(w))
}

/// Atom counts of a formula, in order of first appearance.
fn parse_formula(text: &str) -> Result<Vec<(String, u64)>, EvalError> {
    let bad = |why: &str| EvalError::Invalid(format!("cannot read the formula `{text}`: {why}"));
    // Hydrates: `CuSO4·5H2O` is CuSO4 + 5 H2O.
    let mut total: Vec<(String, u64)> = Vec::new();
    let add = |total: &mut Vec<(String, u64)>, sym: String, n: u64| match total
        .iter_mut()
        .find(|(s, _)| *s == sym)
    {
        Some(slot) => slot.1 += n,
        None => total.push((sym, n)),
    };
    for part in text.split(['·', '.', '*']) {
        let part = part.trim();
        let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
        let lead: u64 = if digits.is_empty() {
            1
        } else {
            digits.parse().map_err(|_| bad("the number is too large"))?
        };
        let body: Vec<char> = part[digits.len()..].chars().collect();
        // A stack of groups; each holds counts for the atoms inside the bracket.
        let mut stack: Vec<Vec<(String, u64)>> = vec![Vec::new()];
        let mut i = 0;
        let number = |i: &mut usize| -> Result<u64, EvalError> {
            let start = *i;
            while *i < body.len() && body[*i].is_ascii_digit() {
                *i += 1;
            }
            if start == *i {
                Ok(1)
            } else {
                body[start..*i]
                    .iter()
                    .collect::<String>()
                    .parse()
                    .map_err(|_| bad("the number is too large"))
            }
        };
        while i < body.len() {
            let c = body[i];
            if c.is_ascii_uppercase() {
                let mut sym = c.to_string();
                i += 1;
                if i < body.len() && body[i].is_ascii_lowercase() {
                    sym.push(body[i]);
                    i += 1;
                }
                if weight(&sym).is_none() {
                    // `Co` versus `CO`: try the single capital letter first.
                    if sym.len() == 2 && weight(&sym[..1]).is_some() {
                        return Err(bad(&format!(
                            "`{sym}` is not an element; for {} then {} write `{}{}`",
                            &sym[..1],
                            sym[1..].to_uppercase(),
                            &sym[..1],
                            sym[1..].to_uppercase()
                        )));
                    }
                    return Err(bad(&format!("`{sym}` is not an element symbol")));
                }
                let n = number(&mut i)?;
                let top = stack.last_mut().ok_or_else(|| bad("unbalanced brackets"))?;
                add(top, sym, n);
            } else if matches!(c, '(' | '[' | '{') {
                stack.push(Vec::new());
                i += 1;
            } else if matches!(c, ')' | ']' | '}') {
                i += 1;
                let n = number(&mut i)?;
                let inner = stack.pop().ok_or_else(|| bad("unbalanced brackets"))?;
                let outer = stack.last_mut().ok_or_else(|| bad("unbalanced brackets"))?;
                for (sym, k) in inner {
                    add(outer, sym, k * n);
                }
            } else if c.is_whitespace() {
                i += 1;
            } else {
                return Err(bad(&format!(
                    "unexpected `{c}`; write element symbols with a capital first letter, such as NaCl"
                )));
            }
        }
        if stack.len() != 1 {
            return Err(bad("unbalanced brackets"));
        }
        for (sym, k) in stack.pop().unwrap_or_default() {
            add(&mut total, sym, k * lead);
        }
    }
    if total.is_empty() {
        return Err(bad("it is empty"));
    }
    Ok(total)
}

/// The formula named by `molar mass of NaCl`, `molar_mass(NaCl)` and similar.
pub fn request(input: &str) -> Option<String> {
    let text = input.trim();
    let lower = text.to_ascii_lowercase();
    for prefix in [
        "molar mass of ",
        "molar mass ",
        "molecular weight of ",
        "molar_mass(",
        "molarmass(",
        "mw(",
        "mm(",
    ] {
        if lower.starts_with(prefix) {
            let rest = text[prefix.len()..].trim();
            let rest = if prefix.ends_with('(') {
                rest.strip_suffix(')')?.trim()
            } else {
                rest
            };
            return (!rest.is_empty()).then(|| rest.to_string());
        }
    }
    None
}

pub fn molar_mass(formula: &str, fractions: bool) -> Result<Solution, EvalError> {
    let atoms = parse_formula(formula)?;
    let mut steps = Vec::new();
    steps.push(Step::note(
        Item::Text(
            atoms
                .iter()
                .map(|(s, n)| format!("{s}: {n}"))
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        "Count the atoms of each element",
    ));
    let mut rows = Vec::new();
    let mut parts: Vec<(String, BigRational)> = Vec::new();
    for (sym, n) in &atoms {
        let w = weight(sym).unwrap_or_else(BigRational::zero);
        let sub = &w * BigRational::from_integer(BigInt::from(*n));
        rows.push(format!(
            "{sym}: {n} × {} = {}",
            rational_text(&w, fractions && false),
            rational_text(&sub, false)
        ));
        parts.push((sym.clone(), sub));
    }
    steps.push(Step::note(
        Item::Text(rows.join("\n")),
        "Multiply each count by its atomic weight (g/mol)",
    ));
    let total: BigRational = parts.iter().map(|(_, m)| m.clone()).sum();
    steps.push(Step::note(
        Item::Text(format!(
            "{} = {}",
            parts
                .iter()
                .map(|(_, m)| rational_text(m, false))
                .collect::<Vec<_>>()
                .join(" + "),
            rational_text(&total, false)
        )),
        "Add them",
    ));
    // Independent check: add the atoms one at a time.
    let mut again = BigRational::zero();
    for (sym, n) in &atoms {
        for _ in 0..*n {
            again += weight(sym).unwrap_or_else(BigRational::zero);
        }
    }
    let verification = if again == total {
        Verification::Verified("adding every atom's weight one by one gives the same total".into())
    } else {
        Verification::Failed("adding the atoms one by one gives a different total".into())
    };
    let percent = |m: &BigRational| -> String {
        let p = (m / &total).to_f64().unwrap_or(0.0) * 100.0;
        format!("{p:.2}%")
    };
    let mut items = vec![Item::Text(format!(
        "molar mass of {formula} = {} g/mol",
        rational_text(&total, false)
    ))];
    if parts.len() > 1 {
        let by_element: BTreeMap<usize, String> = parts
            .iter()
            .enumerate()
            .map(|(i, (s, m))| (i, format!("{s} {}", percent(m))))
            .collect();
        items.push(Item::Text(format!(
            "mass percent: {}",
            by_element.into_values().collect::<Vec<_>>().join(", ")
        )));
    }
    let mut solution = steps_solution(
        "Molar mass",
        Item::Text(formula.to_string()),
        steps,
        Answer::Items(items),
        verification,
        fractions,
    );
    solution
        .notices
        .push("Atomic weights are standard values rounded as in a textbook table.".into());
    Ok(solution)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mass(f: &str) -> f64 {
        let atoms = parse_formula(f).unwrap();
        atoms
            .iter()
            .map(|(s, n)| weight(s).unwrap().to_f64().unwrap() * *n as f64)
            .sum()
    }

    #[test]
    fn known_masses() {
        assert!((mass("H2O") - 18.015).abs() < 1e-9);
        assert!((mass("NaCl") - 58.44).abs() < 1e-9);
        assert!((mass("Ca(OH)2") - 74.092).abs() < 1e-9);
        assert!((mass("C6H12O6") - 180.156).abs() < 1e-9);
        assert!((mass("CuSO4·5H2O") - 249.677).abs() < 1e-9);
        assert!((mass("Al2(SO4)3") - 342.132).abs() < 1e-9);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse_formula("Xx2").is_err());
        assert!(parse_formula("Ca(OH").is_err());
        assert!(parse_formula("").is_err());
    }

    #[test]
    fn recognises_requests() {
        assert_eq!(request("molar mass of NaCl").as_deref(), Some("NaCl"));
        assert_eq!(request("molar_mass(H2O)").as_deref(), Some("H2O"));
        assert_eq!(request("2+2"), None);
    }
}
