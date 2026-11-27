//! Typing savers: named constants (`speed_of_light`, `phi`), one-line helper functions
//! (`hypot(3, 4)`, `pct(5, 20)`, `c_to_f(37)`) and plain aliases (`avg`, `stddev`).
//!
//! Each one is written out as ordinary calculator input before the line is worked out, so the
//! working shows exactly what was calculated and the usual checks still apply.
//!
//! **Keep `/ref` in step.** `/ref` builds its pages from these tables, so anything added here
//! appears there by itself. A test fails when a name is missing a meaning or an example, and
//! another runs every example.

use std::collections::BTreeMap;

/// A named constant, written out in place.
pub struct Constant {
    pub name: &'static str,
    /// What the name stands for, as calculator input.
    pub text: &'static str,
    pub meaning: &'static str,
    /// `math` or `physical`: the `/ref` page it is listed on.
    pub group: &'static str,
    pub example: &'static str,
}

const fn k(
    name: &'static str,
    text: &'static str,
    meaning: &'static str,
    group: &'static str,
    example: &'static str,
) -> Constant {
    Constant {
        name,
        text,
        meaning,
        group,
        example,
    }
}

pub static CONSTANTS: &[Constant] = &[
    k(
        "tau",
        "(2 pi)",
        "tau = 2π = 6.28318..., one full turn in radians",
        "math",
        "tau / 4",
    ),
    k(
        "phi",
        "((1 + sqrt(5)) / 2)",
        "the golden ratio, 1.61803...",
        "math",
        "phi^2 - phi",
    ),
    k(
        "speed_of_light",
        "(299792458 m/s)",
        "speed of light in a vacuum, c",
        "physical",
        "speed_of_light * 2 s",
    ),
    k(
        "gravity",
        "(9.80665 m/s^2)",
        "standard acceleration of gravity on Earth, g",
        "physical",
        "gravity * 10 kg",
    ),
    k(
        "planck",
        "(6.62607015e-34 J*s)",
        "Planck constant, h",
        "physical",
        "planck * 1 Hz",
    ),
    k(
        "boltzmann",
        "(1.380649e-23 J/K)",
        "Boltzmann constant, k",
        "physical",
        "boltzmann * 300 K",
    ),
    k(
        "avogadro",
        "(6.02214076e23 mol^-1)",
        "Avogadro constant: particles in one mole",
        "physical",
        "avogadro * 2 mol",
    ),
    k(
        "gas_constant",
        "(8.314462618 J/(mol*K))",
        "molar gas constant, R",
        "physical",
        "gas_constant * 300 K * 1 mol",
    ),
    k(
        "elementary_charge",
        "(1.602176634e-19 C)",
        "charge of one proton, e",
        "physical",
        "elementary_charge * 6",
    ),
    k(
        "electron_mass",
        "(9.1093837015e-31 kg)",
        "mass of an electron",
        "physical",
        "electron_mass * 2",
    ),
    k(
        "proton_mass",
        "(1.67262192369e-27 kg)",
        "mass of a proton",
        "physical",
        "proton_mass * 2",
    ),
    k(
        "neutron_mass",
        "(1.67492749804e-27 kg)",
        "mass of a neutron",
        "physical",
        "neutron_mass * 2",
    ),
    k(
        "gravitational_constant",
        "(6.6743e-11 m^3/(kg*s^2))",
        "Newton's gravitational constant, G",
        "physical",
        "gravitational_constant * 2 kg",
    ),
    k(
        "stefan_boltzmann",
        "(5.670374419e-8 W/(m^2*K^4))",
        "Stefan-Boltzmann constant, σ",
        "physical",
        "stefan_boltzmann * 2 m^2 * 300 K^4",
    ),
    k(
        "earth_mass",
        "(5.9722e24 kg)",
        "mass of the Earth",
        "physical",
        "earth_mass / 1 kg",
    ),
    k(
        "earth_radius",
        "(6371 km)",
        "mean radius of the Earth",
        "physical",
        "earth_radius to mi",
    ),
    k(
        "sun_mass",
        "(1.98847e30 kg)",
        "mass of the Sun",
        "physical",
        "sun_mass / 1 kg",
    ),
    k(
        "atmosphere",
        "(101325 Pa)",
        "standard atmospheric pressure",
        "physical",
        "atmosphere to psi",
    ),
];

/// A helper function written out as input: `hypot(3, 4)` is `sqrt(3^2 + 4^2)`.
pub struct Helper {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub params: &'static [&'static str],
    /// The input it stands for, with each parameter written by name.
    pub body: &'static str,
    pub meaning: &'static str,
    pub example: &'static str,
}

const fn h(
    name: &'static str,
    aliases: &'static [&'static str],
    params: &'static [&'static str],
    body: &'static str,
    meaning: &'static str,
    example: &'static str,
) -> Helper {
    Helper {
        name,
        aliases,
        params,
        body,
        meaning,
        example,
    }
}

pub static HELPERS: &[Helper] = &[
    h(
        "secant",
        &["sec"],
        &["value"],
        "(1 / cos(value))",
        "secant: 1 / cos",
        "secant(60)",
    ),
    h(
        "cosecant",
        &["csc"],
        &["value"],
        "(1 / sin(value))",
        "cosecant: 1 / sin",
        "cosecant(30)",
    ),
    h(
        "cotangent",
        &["cot"],
        &["value"],
        "(1 / tan(value))",
        "cotangent: 1 / tan",
        "cotangent(45)",
    ),
    h(
        "square",
        &["sqr"],
        &["value"],
        "(value^2)",
        "the number times itself",
        "square(7)",
    ),
    h(
        "cube",
        &[],
        &["value"],
        "(value^3)",
        "the number times itself three times",
        "cube(3)",
    ),
    h(
        "power",
        &["pow"],
        &["base", "exponent"],
        "(base^exponent)",
        "base to the power of exponent",
        "power(2, 10)",
    ),
    h(
        "hypotenuse",
        &["hypot"],
        &["a", "b"],
        "sqrt(a^2 + b^2)",
        "the long side of a right triangle with sides a and b",
        "hypotenuse(3, 4)",
    ),
    h(
        "midpoint",
        &["mid"],
        &["a", "b"],
        "((a + b) / 2)",
        "the number halfway between a and b",
        "midpoint(3, 10)",
    ),
    h(
        "linear_interpolate",
        &["lerp"],
        &["a", "b", "fraction"],
        "(a + (b - a) * fraction)",
        "the point a fraction t of the way from a to b",
        "linear_interpolate(10, 20, 1/4)",
    ),
    h(
        "clamp",
        &[],
        &["value", "low", "high"],
        "min(max(value, low), high)",
        "x, but kept between lo and hi",
        "clamp(15, 0, 10)",
    ),
    h(
        "triangular_number",
        &["triangular"],
        &["n"],
        "(n * (n + 1) / 2)",
        "1 + 2 + ... + n",
        "triangular_number(100)",
    ),
    h(
        "percent_of",
        &["pct", "percent_of_total"],
        &["part", "whole"],
        "(part / whole * 100)",
        "what percent part is of whole",
        "percent_of(5, 20)",
    ),
    h(
        "percent_change",
        &["pctchange"],
        &["old", "new"],
        "((new - old) / old * 100)",
        "percent change from old to new",
        "percent_change(80, 100)",
    ),
    h(
        "increase_by_percent",
        &["increase"],
        &["value", "percent"],
        "(value * (1 + percent / 100))",
        "x raised by p percent",
        "increase_by_percent(200, 10)",
    ),
    h(
        "decrease_by_percent",
        &["decrease", "discount"],
        &["value", "percent"],
        "(value * (1 - percent / 100))",
        "x lowered by p percent",
        "decrease_by_percent(80, 25)",
    ),
    h(
        "tip_amount",
        &["tip"],
        &["bill", "percent"],
        "(bill * percent / 100)",
        "p percent of a bill",
        "tip_amount(48, 18)",
    ),
    h(
        "simple_interest",
        &[],
        &["principal", "rate", "years"],
        "(principal * rate * years / 100)",
        "interest earned at a yearly rate in percent, not compounded",
        "simple_interest(1000, 5, 3)",
    ),
    h(
        "compound_balance",
        &["compound"],
        &["principal", "rate", "years"],
        "(principal * (1 + rate / 100)^years)",
        "balance after compounding yearly at a rate in percent",
        "compound_balance(1000, 5, 3)",
    ),
    h(
        "body_mass_index",
        &["bmi"],
        &["kilograms", "metres"],
        "(kilograms / metres^2)",
        "body mass index from kilograms and metres",
        "body_mass_index(70, 1.75)",
    ),
    h(
        "celsius_to_fahrenheit",
        &["c_to_f"],
        &["celsius"],
        "(celsius * 9 / 5 + 32)",
        "degrees Celsius to Fahrenheit",
        "celsius_to_fahrenheit(37)",
    ),
    h(
        "fahrenheit_to_celsius",
        &["f_to_c"],
        &["fahrenheit"],
        "((fahrenheit - 32) * 5 / 9)",
        "degrees Fahrenheit to Celsius",
        "fahrenheit_to_celsius(212)",
    ),
    h(
        "celsius_to_kelvin",
        &["c_to_k"],
        &["celsius"],
        "(celsius + 273.15)",
        "degrees Celsius to kelvin",
        "celsius_to_kelvin(25)",
    ),
    h(
        "kelvin_to_celsius",
        &["k_to_c"],
        &["kelvin"],
        "(kelvin - 273.15)",
        "kelvin to degrees Celsius",
        "kelvin_to_celsius(300)",
    ),
];

/// Plain renames: the same call under a name people tend to type.
pub static ALIASES: &[(&str, &str, &str)] = &[
    ("avg", "mean", "avg(2, 4, 9)"),
    ("average", "mean", "average(2, 4, 9)"),
    ("stddev", "stdev", "stddev(2, 4, 4, 5, 9)"),
    ("variance", "var", "variance(2, 4, 4, 5, 9)"),
    ("lg", "log2", "lg(8)"),
    ("arcsin", "asin", "arcsin(1/2)"),
    ("arccos", "acos", "arccos(1/2)"),
    ("arctan", "atan", "arctan(1)"),
    ("factorial", "fact", "factorial(5)"),
    ("perm", "npr", "perm(5, 2)"),
    ("choose", "ncr", "choose(5, 2)"),
    ("cuberoot", "cbrt", "cuberoot(27)"),
    ("radians", "rad", "radians(180)"),
    ("degrees", "deg", "degrees(pi)"),
    ("maximum", "max", "maximum(3, 9)"),
    ("minimum", "min", "minimum(3, 9)"),
    ("remainder", "mod", "remainder(17, 5)"),
    ("ceiling", "ceil", "ceiling(2.1)"),
    ("determinant", "det", "determinant([[1,2],[3,4]])"),
    ("inverse", "inv", "inverse([[1,2],[3,4]])"),
    ("derivative", "diff", "derivative(x^3, x)"),
    ("differentiate", "diff", "differentiate(x^3, x)"),
    ("integral", "integrate", "integral(x^2, x)"),
];

/// The constants as a name-to-text map, leaving out any name the user has taken for their own.
pub fn constants(taken: &dyn Fn(&str) -> bool) -> BTreeMap<String, String> {
    CONSTANTS
        .iter()
        .filter(|c| !taken(c.name))
        .map(|c| (c.name.to_string(), c.text.to_string()))
        .collect()
}

pub fn find_helper(name: &str) -> Option<&'static Helper> {
    HELPERS
        .iter()
        .find(|h| h.name == name || h.aliases.contains(&name))
}

pub fn find_alias(name: &str) -> Option<&'static str> {
    ALIASES
        .iter()
        .find(|(a, _, _)| *a == name)
        .map(|(_, t, _)| *t)
}

pub fn find_constant(name: &str) -> Option<&'static Constant> {
    CONSTANTS.iter().find(|c| c.name == name)
}

/// Every name this module adds, for completion.
pub fn names() -> Vec<&'static str> {
    let mut out: Vec<&'static str> = CONSTANTS.iter().map(|c| c.name).collect();
    for helper in HELPERS {
        out.push(helper.name);
        out.extend(helper.aliases.iter().copied());
    }
    out.extend(ALIASES.iter().map(|(a, _, _)| *a));
    out
}

/// Splits `text` at the commas that are not inside brackets.
fn split_arguments(text: &str) -> Vec<String> {
    let (mut depth, mut current, mut out) = (0i32, String::new(), Vec::new());
    for c in text.chars() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    out.push(current);
    out.into_iter().map(|a| a.trim().to_string()).collect()
}

/// Replaces each whole word of `body` that is a parameter by its argument in brackets.
fn fill(body: &str, params: &[&str], args: &[String]) -> String {
    let chars: Vec<char> = body.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_alphabetic() || chars[i] == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            match params.iter().position(|p| *p == word) {
                Some(at) => {
                    // A plain number or name needs no brackets.
                    let plain = args[at]
                        .chars()
                        .all(|c| c.is_alphanumeric() || c == '.' || c == '_');
                    if plain {
                        out.push_str(&args[at]);
                    } else {
                        out.push_str(&format!("({})", args[at]));
                    }
                }
                None => out.push_str(&word),
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// Writes helper calls and aliases out as ordinary input. `taken` says which names the user has
/// defined for themselves; those are left alone.
pub fn expand(line: &str, taken: &dyn Fn(&str) -> bool) -> Result<String, String> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if !(chars[i].is_alphabetic() || chars[i] == '_') {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
            i += 1;
        }
        let word: String = chars[start..i].iter().collect();
        let lower = word.to_lowercase();
        let called = chars.get(i) == Some(&'(');
        let known = called
            && !taken(&lower)
            && (find_helper(&lower).is_some() || find_alias(&lower).is_some());
        if !known {
            out.push_str(&word);
            continue;
        }
        // Find the matching bracket.
        let (mut depth, mut end) = (0i32, None);
        for (j, c) in chars.iter().enumerate().skip(i) {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(j);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end else {
            // Unbalanced: leave it for the parser to report.
            out.push_str(&word);
            continue;
        };
        let inner: String = chars[i + 1..end].iter().collect();
        let args: Vec<String> = split_arguments(&inner)
            .iter()
            .map(|a| expand(a, taken))
            .collect::<Result<_, _>>()?;
        if let Some(helper) = find_helper(&lower) {
            if args.len() != helper.params.len() || args.iter().any(String::is_empty) {
                return Err(format!(
                    "{} takes {}: {}({})",
                    helper.name,
                    match helper.params.len() {
                        1 => "1 value".to_string(),
                        n => format!("{n} values"),
                    },
                    helper.name,
                    helper.params.join(", ")
                ));
            }
            out.push_str(&fill(helper.body, helper.params, &args));
        } else if let Some(target) = find_alias(&lower) {
            out.push_str(&format!("{target}({})", args.join(", ")));
        }
        i = end + 1;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nothing(_: &str) -> bool {
        false
    }

    #[test]
    fn writes_helpers_out_with_their_arguments_in_brackets() {
        assert_eq!(expand("hypot(3, 4)", &nothing).unwrap(), "sqrt(3^2 + 4^2)");
        assert_eq!(
            expand("square(hypot(3, 4))", &nothing).unwrap(),
            "((sqrt(3^2 + 4^2))^2)"
        );
        assert_eq!(expand("avg(1, 2)", &nothing).unwrap(), "mean(1, 2)");
        assert_eq!(expand("sin(30)", &nothing).unwrap(), "sin(30)");
        assert_eq!(expand("hypot", &nothing).unwrap(), "hypot");
    }

    #[test]
    fn wrong_argument_counts_say_what_is_needed() {
        let message = expand("hypot(3)", &nothing).unwrap_err();
        assert!(
            message.contains("takes 2 values: hypotenuse(a, b)"),
            "{message}"
        );
    }

    /// The naming rules in docs/ARCHITECTURE.md: a new programmer should know what a name does.
    #[test]
    fn names_follow_the_naming_rules() {
        let snake = |n: &str| {
            !n.is_empty()
                && n.starts_with(|c: char| c.is_ascii_lowercase())
                && n.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
                && !n.contains("__")
                && !n.ends_with('_')
        };
        let short_ok = ["square", "cube", "power", "clamp", "tau", "phi", "divisors"];
        for helper in HELPERS {
            assert!(snake(helper.name), "{} is not snake_case", helper.name);
            assert!(
                helper.name.len() >= 5 || short_ok.contains(&helper.name),
                "{} is too short to be self-explanatory; spell it out",
                helper.name
            );
            for param in helper.params {
                assert!(
                    snake(param),
                    "parameter {param} of {} is not snake_case",
                    helper.name
                );
                assert!(
                    param.len() > 1 || ["a", "b", "n"].contains(param),
                    "parameter {param} of {} needs a descriptive name",
                    helper.name
                );
            }
        }
        for constant in CONSTANTS {
            assert!(snake(constant.name), "{} is not snake_case", constant.name);
        }
    }

    #[test]
    fn user_names_win() {
        assert_eq!(
            expand("square(3)", &|n| n == "square").unwrap(),
            "square(3)"
        );
    }

    #[test]
    fn nothing_is_missing_its_text() {
        for c in CONSTANTS {
            assert!(!c.meaning.is_empty() && !c.example.is_empty(), "{}", c.name);
        }
        for helper in HELPERS {
            assert!(
                !helper.meaning.is_empty() && !helper.example.is_empty(),
                "{}",
                helper.name
            );
            for p in helper.params {
                assert!(helper.body.contains(p), "{} never uses {p}", helper.name);
            }
        }
    }
}
