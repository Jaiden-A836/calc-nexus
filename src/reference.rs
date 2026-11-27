//! Quick reference shown by `/ref`: what a symbol, constant or function means, and how to type
//! it here. Every `try_it` line is run by the test suite, so the page cannot drift away from
//! what the calculator accepts.
//!
//! **Always update this file when the calculator gains a symbol, function, command, constant or
//! formula** (see "Keeping `/ref` up to date" in docs/ARCHITECTURE.md). Constants and helpers
//! live in `shortcuts.rs` and appear here by themselves. `every_known_name_has_a_reference_page`
//! fails when a name is missing.

use crate::engine::formulas;
use crate::render::Renderer;
use crate::shortcuts;
use crate::units::{self, dim_name};

/// One symbol, constant, operator or function.
pub struct Entry {
    /// Names it can be looked up by: `/ref pi`, `/ref π`.
    pub names: &'static [&'static str],
    /// What it is, in plain words.
    pub meaning: &'static str,
    /// How to write it in this calculator.
    pub type_it: &'static str,
    /// A line to copy that uses it.
    pub try_it: &'static str,
}

/// A page of related entries.
pub struct Topic {
    pub name: &'static str,
    pub title: &'static str,
    pub entries: &'static [Entry],
}

const fn e(
    names: &'static [&'static str],
    meaning: &'static str,
    type_it: &'static str,
    try_it: &'static str,
) -> Entry {
    Entry {
        names,
        meaning,
        type_it,
        try_it,
    }
}

pub static TOPICS: &[Topic] = &[
    Topic {
        name: "symbols",
        title: "Math symbols and how to type them",
        entries: &[
            e(
                &["π", "pi"],
                "pi, 3.14159..., the ratio of a circle's circumference to its diameter",
                "pi   (or paste π)",
                "2 pi",
            ),
            e(
                &["√", "sqrt", "root"],
                "square root",
                "sqrt(16)   sqrt 16   √16",
                "√16",
            ),
            e(
                &["×", "*", "times"],
                "multiplication",
                "*   or just write them together: 2x, 2(3+4)",
                "3×4",
            ),
            e(
                &["÷", "/", "divide"],
                "division; fractions stay exact",
                "/",
                "1/3 + 1/4",
            ),
            e(
                &["−", "-", "minus"],
                "subtraction, or the sign of a negative number",
                "-   (the long dash − is accepted too)",
                "5 − 8",
            ),
            e(
                &["^", "**", "power", "²"],
                "power: 2^3 is 2 × 2 × 2",
                "^   or **   (x² is accepted too)",
                "2**10",
            ),
            e(
                &["°", "degree", "degrees", "deg"],
                "degrees of angle",
                "30°   or 30 deg   (/angle deg|rad sets the default)",
                "sin(30°)",
            ),
            e(
                &["!", "factorial"],
                "factorial: 5! is 5 × 4 × 3 × 2 × 1",
                "5!   or fact(5)",
                "5!",
            ),
            e(
                &["%", "percent"],
                "percent of a number, or the remainder after dividing",
                "15% of 80   200 + 10%   7 % 3",
                "15% of 80",
            ),
            e(
                &["|", "abs", "absolute"],
                "absolute value: the distance from zero",
                "abs(-3)   or |-3|",
                "|−3|",
            ),
            e(
                &["∫", "integral", "integrate"],
                "integral: the area under a curve (antiderivative)",
                "integrate x^2   or integral of x^2 dx   or ∫x dx",
                "integral of x^2 dx",
            ),
            e(
                &["d/dx", "derivative", "diff"],
                "derivative: the slope of a curve",
                "diff x^2   or derivative of x^2   or d/dx x^2",
                "d/dx x^3",
            ),
            e(
                &["∑", "sum", "sigma"],
                "sum of a pattern over a range",
                "sum(2k+1, k, 1, 10)",
                "sum(2k+1, k, 1, 10)",
            ),
            e(
                &["≤", "<="],
                "less than or equal to",
                "<=   (≤ is accepted too)",
                "solve x^2 <= 4",
            ),
            e(
                &["≥", ">="],
                "greater than or equal to",
                ">=   (≥ is accepted too)",
                "solve x^2 >= 4",
            ),
            e(
                &["≠", "!=", "ne", "notequal"],
                "not equal to; it cannot be typed as input",
                "write the two sides and solve: solve x^2 = 4",
                "solve x^2 = 4",
            ),
            e(
                &["≈", "approx"],
                "approximately equal to; answers show it before a rounded value",
                "not typed: every inexact answer shows ≈ and the decimal",
                "sqrt(2)",
            ),
            e(
                &["±", "plusminus"],
                "plus or minus: two answers at once",
                "not typed: quadratic answers show both roots (x = 2 and x = 3)",
                "solve x^2 - 5x + 6 = 0",
            ),
            e(
                &["<", ">", "<=", ">=", "inequality"],
                "less than, greater than; solve gives the range",
                "<   >   <=   >=",
                "solve x - 3 > 2",
            ),
            e(
                &["=", "equals", "equation"],
                "an equation; with one unknown it is solved for you",
                "2x + 3 = 11   (with several unknowns say which: solve(..., x))",
                "2x + 3 = 11",
            ),
            e(
                &["(", ")", "brackets", "parentheses"],
                "brackets: work this part out first",
                "( )   two things written together also multiply: 2(3 + 4)",
                "2(3 + 4)",
            ),
            e(
                &["[", "]", "matrix", "vector"],
                "square brackets write a vector or a matrix; [[ ]] is a matrix of rows",
                "[1, 2, 3]   [[1,2],[3,4]]",
                "[[1,2],[3,4]] * [[5,6],[7,8]]",
            ),
            e(
                &["_", "underscore"],
                "a digit separator in long numbers (commas are not accepted)",
                "1_000_000",
                "1_000_000 / 7",
            ),
            e(
                &["1e3", "exponent", "scientific"],
                "scientific notation: 1e3 is 1000",
                "1e3   6.02e23   2.5e-4",
                "6.02e23 / 2",
            ),
            e(
                &["lim", "limit"],
                "limit: the value a function approaches",
                "limit sin(x)/x as x->0   or  lim x->0 sin(x)/x",
                "limit sin(x)/x as x->0",
            ),
        ],
    },
    Topic {
        name: "constants",
        title: "Built-in constants",
        entries: &[
            e(
                &["pi", "π"],
                "3.14159265...; exact in answers, so 2 pi stays 2π",
                "pi   or π",
                "2 pi",
            ),
            e(
                &["e", "euler"],
                "Euler's number 2.71828...; the base of ln",
                "e   (e^x is the exponential)",
                "e^2",
            ),
            e(
                &["i", "imaginary"],
                "the imaginary unit, where i × i = −1",
                "i   (3 + 4i)",
                "(2+3i)(1-i)",
            ),
            e(
                &["inf", "infinity", "∞"],
                "infinity, for limits and improper integrals",
                "inf   (the ∞ symbol cannot be typed)",
                "limit(1/x, x, inf)",
            ),
        ],
    },
    Topic {
        name: "functions",
        title: "Common functions",
        entries: &[
            e(
                &["sin", "cos", "tan"],
                "sine, cosine, tangent; degrees unless /angle rad",
                "sin(30)   sin 30   cos(60) + tan(45)",
                "sin 30",
            ),
            e(
                &["asin", "acos", "atan"],
                "inverse trigonometry: the angle with that sine, cosine or tangent",
                "asin(1/2)",
                "asin(1/2)",
            ),
            e(
                &["ln"],
                "natural logarithm (base e)",
                "ln(5)   ln 5",
                "ln(e)",
            ),
            e(
                &["log"],
                "logarithm base 10; log(a, b) is base a of b",
                "log(1000)   log(2, 8)",
                "log(1000)",
            ),
            e(&["exp"], "e to a power: exp(x) is e^x", "exp(2)", "exp(0)"),
            e(&["abs"], "absolute value", "abs(-3)", "abs(-3)"),
            e(
                &["floor", "ceil", "round"],
                "round down, up, or to the nearest whole number",
                "floor(2.7)   ceil(2.1)   round(2.5)",
                "floor(2.7)",
            ),
            e(
                &["mod"],
                "remainder after dividing",
                "17 mod 5   or mod(17, 5)   or 17 % 5",
                "17 mod 5",
            ),
            e(
                &["gcd", "lcm"],
                "greatest common divisor, least common multiple",
                "gcd(12, 18)   lcm(4, 6)",
                "gcd(12, 18)",
            ),
            e(
                &["ncr", "choose", "npr"],
                "combinations (choose) and permutations",
                "5 choose 2   ncr(5, 2)   npr(5, 2)",
                "5 choose 2",
            ),
            e(
                &["det", "inv", "matrix"],
                "determinant and inverse of a matrix; rows are written inside [[ ]]",
                "det([[1,2],[3,4]])   inv([[1,2],[3,4]])",
                "det([[1,2],[3,4]])",
            ),
            e(
                &["mean", "median", "stdev", "var"],
                "average, middle value, spread of a list",
                "mean(2, 4, 4, 5, 9)   or   mean of 2,4,4,5,9",
                "mean of 2,4,4,5,9",
            ),
        ],
    },
    Topic {
        name: "greek",
        title: "Greek letters: any letter can be a name",
        entries: &[
            e(
                &["θ", "theta"],
                "theta, the usual name for an angle",
                "θ  or  theta   (any letter or word works as an unknown)",
                "solve θ + 1 = 5",
            ),
            e(
                &["α", "alpha", "β", "beta", "γ", "gamma"],
                "alpha, beta, gamma: angles, coefficients, rates",
                "α  β  γ   or the spelled-out names",
                "solve 2 alpha = 8",
            ),
            e(
                &["Δ", "delta", "δ"],
                "delta, a change in something",
                "Δ  δ  or  delta   (Δx is a name; pctchange(old, new) works out a change)",
                "solve 3 delta = 12",
            ),
            e(
                &[
                    "λ", "lambda", "μ", "mu", "ρ", "rho", "σ", "sigma", "ω", "omega",
                ],
                "wavelength, friction, density, stress, angular speed",
                "paste the letter, or write its name",
                "solve 2 omega = 6",
            ),
        ],
    },
    Topic {
        name: "numbers",
        title: "Whole-number helpers (primes, factors, Fibonacci)",
        entries: &[
            e(
                &["is_prime", "isprime", "prime"],
                "tests whether a whole number is prime",
                "is_prime(97)   is 97 prime?",
                "is_prime(97)",
            ),
            e(
                &["prime_factors", "factors", "primefactors", "factor"],
                "prime factorisation of a whole number",
                "prime_factors(360)   prime factors of 360   factor(360)",
                "prime factors of 360",
            ),
            e(
                &["divisors"],
                "every number that divides evenly into it",
                "divisors(36)   divisors of 36",
                "divisors of 36",
            ),
            e(
                &["next_prime", "nextprime"],
                "the first prime after a number",
                "next_prime(100)   next prime after 100",
                "next prime after 100",
            ),
            e(
                &["euler_totient", "totient", "phi_n"],
                "Euler's totient: how many numbers up to n share no factor with n",
                "euler_totient(36)",
                "euler_totient(36)",
            ),
            e(
                &["fibonacci", "fib"],
                "the n-th Fibonacci number (0, 1, 1, 2, 3, 5, ...)",
                "fibonacci(30)   fibonacci 30",
                "fibonacci(30)",
            ),
            e(
                &["digit_sum", "digsum"],
                "sum of the digits of a whole number",
                "digit_sum(12345)",
                "digit_sum(12345)",
            ),
        ],
    },
    Topic {
        name: "more",
        title: "More functions: powers, logs, hyperbolics, complex numbers, conversion",
        entries: &[
            e(
                &["fact", "factorial"],
                "factorial written as a function",
                "fact(5)   or 5!",
                "fact(5)",
            ),
            e(&["cbrt"], "cube root", "cbrt(27)", "cbrt(27)"),
            e(
                &["log2", "log10"],
                "logarithm base 2 and base 10",
                "log2(8)   log10(1000)",
                "log2(8)",
            ),
            e(
                &["sinh", "cosh", "tanh"],
                "hyperbolic sine, cosine, tangent",
                "sinh(1)   cosh(0)",
                "cosh(0)",
            ),
            e(&["rad"], "degrees to radians", "rad(180)", "rad(180)"),
            e(
                &["max", "min"],
                "the largest or smallest of the values",
                "max(3, 9)   min(3, 9)",
                "max(3, 9)",
            ),
            e(
                &["re", "im", "conj", "arg"],
                "real part, imaginary part, conjugate and angle of a complex number",
                "re(3+4i)   im(3+4i)   conj(3+4i)   arg(3+4i)",
                "conj(3+4i)",
            ),
            e(
                &["convert"],
                "convert units written as a call",
                "convert(10 km, mi)   or   10 km to mi",
                "convert(10 km, mi)",
            ),
            e(
                &["dim"],
                "what kind of quantity something is",
                "dim(5 N)",
                "dim(5 N)",
            ),
            e(
                &["physics"],
                "a formula by name, with named values",
                "physics(circle_area, r = 3)   (or call the formula: circle_area(3))",
                "physics(circle_area, r = 3)",
            ),
        ],
    },
    Topic {
        name: "algebra",
        title: "Algebra and calculus commands",
        entries: &[
            e(
                &["solve"],
                "find the value that makes an equation true",
                "solve 2x+3=11   solve x^2-5x+6   solve for x: 2x+1=5",
                "solve 2x+3=11",
            ),
            e(
                &["system"],
                "solve several equations at once",
                "solve 2x + 3y = 12; x - y = 1   or   system(x + y = 3, x - y = 1)",
                "system(x + y = 3, x - y = 1)",
            ),
            e(
                &["linsolve"],
                "solve a matrix equation A x = b",
                "linsolve([[1,1],[1,-1]], [3,1])",
                "linsolve([[1,1],[1,-1]], [3,1])",
            ),
            e(
                &["expand"],
                "multiply out brackets",
                "expand((x+1)^2)   or   expand (x+1)^2",
                "expand((x+1)^2)",
            ),
            e(
                &["simplify"],
                "tidy an expression",
                "simplify((x^2-1)/(x-1))   or   (x^2-1)/(x-1) simplify",
                "simplify((x^2-1)/(x-1))",
            ),
            e(
                &["taylor", "maclaurin"],
                "a polynomial that approximates a function near a point",
                "taylor(sin(x), x, 0, 5)   maclaurin(e^x, 4)",
                "maclaurin(e^x, 4)",
            ),
        ],
    },
    Topic {
        name: "matrices",
        title: "Matrices and vectors",
        entries: &[
            e(
                &["identity"],
                "the identity matrix of a given size",
                "identity(3)",
                "identity(3)",
            ),
            e(
                &["transpose"],
                "swap rows and columns",
                "transpose([[1,2],[3,4]])",
                "transpose([[1,2],[3,4]])",
            ),
            e(
                &["rref", "ref"],
                "row-reduced form (ref: echelon form, rref: reduced)",
                "rref([[1,2],[3,4]])",
                "rref([[1,2],[3,4]])",
            ),
            e(
                &["rank"],
                "how many rows are independent",
                "rank([[1,2],[2,4]])",
                "rank([[1,2],[2,4]])",
            ),
            e(
                &["trace"],
                "the sum of the diagonal",
                "trace([[1,2],[3,4]])",
                "trace([[1,2],[3,4]])",
            ),
            e(
                &["eigenvalues", "eigenvectors", "eig"],
                "the special numbers (and directions) a matrix only stretches",
                "eigenvalues([[2,0],[0,3]])",
                "eigenvalues([[2,0],[0,3]])",
            ),
            e(
                &["dot", "cross"],
                "dot product (a number) and cross product (a vector)",
                "dot([1,2,3],[4,5,6])   cross([1,0,0],[0,1,0])",
                "dot([1,2,3],[4,5,6])",
            ),
            e(
                &["mag", "norm"],
                "the length of a vector",
                "mag([3,4])",
                "mag([3,4])",
            ),
            e(
                &["proj"],
                "projection of one vector onto another",
                "proj([1,2],[3,0])",
                "proj([1,2],[3,0])",
            ),
            e(
                &["angle"],
                "the angle between two vectors",
                "angle([1,0],[0,1])",
                "angle([1,0],[0,1])",
            ),
        ],
    },
    Topic {
        name: "stats",
        title: "Statistics and series",
        entries: &[
            e(
                &["mode"],
                "the value that appears most often",
                "mode(1, 2, 2, 3)   (the /mode command switches modes)",
                "mode(1, 2, 2, 3)",
            ),
            e(
                &["range"],
                "largest minus smallest",
                "range(3, 9, 4)",
                "range(3, 9, 4)",
            ),
            e(
                &["varp", "stdevp"],
                "variance and standard deviation of a whole population",
                "varp(2, 4, 4, 5, 9)   stdevp(2, 4, 4, 5, 9)",
                "varp(2, 4, 4, 5, 9)",
            ),
            e(
                &["prod", "product"],
                "multiply a pattern over a range, like sum does for adding",
                "prod(k, k, 1, 5)",
                "prod(k, k, 1, 5)",
            ),
        ],
    },
    Topic {
        name: "shortcuts",
        title: "Typing shortcuts",
        entries: &[
            e(&["ans"], "the previous answer", "ans   (ans * 2)", "2 + 3"),
            e(
                &["let"],
                "remember a value under a name",
                "let r = 5   then use r",
                "let r = 5",
            ),
            e(
                &["to", "in"],
                "convert units or number bases",
                "10 km to mi   255 to hex   0xff + 1",
                "10 km to mi",
            ),
            e(
                &["tab"],
                "complete a name; press twice to list every match",
                "Tab   (the grey text after a name shows its shape, Right arrow accepts)",
                "10 km to mi",
            ),
            e(
                &["hex", "binary", "octal"],
                "number bases: 0xFF, 0b101, 0o17 as input; hex 255 as a question",
                "hex 255   255 to binary   0xff",
                "hex 255",
            ),
        ],
    },
];

/// One thing to show: its names, what it is, how to type it, a line to copy.
pub struct Card {
    pub names: Vec<String>,
    pub meaning: String,
    pub type_it: String,
    pub try_it: String,
}

impl Card {
    fn from_entry(en: &Entry) -> Card {
        Card {
            names: en.names.iter().map(|n| (*n).to_string()).collect(),
            meaning: en.meaning.into(),
            type_it: en.type_it.into(),
            try_it: en.try_it.into(),
        }
    }
}

fn constant_cards(group: &str) -> Vec<Card> {
    shortcuts::CONSTANTS
        .iter()
        .filter(|c| c.group == group)
        .map(|c| Card {
            names: vec![c.name.to_string()],
            meaning: c.meaning.into(),
            type_it: format!("{}   (stands for {})", c.name, c.text),
            try_it: c.example.into(),
        })
        .collect()
}

fn helper_cards() -> Vec<Card> {
    let mut out: Vec<Card> = shortcuts::HELPERS
        .iter()
        .map(|helper| {
            let mut names = vec![helper.name.to_string()];
            names.extend(helper.aliases.iter().map(|a| (*a).to_string()));
            Card {
                names,
                meaning: helper.meaning.into(),
                type_it: format!("{}({})", helper.name, helper.params.join(", ")),
                try_it: helper.example.into(),
            }
        })
        .collect();
    out.extend(
        shortcuts::ALIASES
            .iter()
            .map(|(alias, target, example)| Card {
                names: vec![(*alias).to_string()],
                meaning: format!("another name for {target}"),
                type_it: format!("{alias}(...)   is the same as {target}(...)"),
                try_it: (*example).into(),
            }),
    );
    out
}

/// The pages `/ref` offers by name, with their one-line titles.
pub fn page_names() -> Vec<(String, String)> {
    let mut pages: Vec<(String, String)> = TOPICS
        .iter()
        .map(|t| (t.name.to_string(), t.title.to_string()))
        .collect();
    pages.push((
        "physical".into(),
        "Physical constants: speed_of_light, avogadro, ...".into(),
    ));
    pages.push((
        "helpers".into(),
        "Short helper functions: hypot, pct, c_to_f, ... and alternative names".into(),
    ));
    pages.push(("formulas".into(), "Every formula, by name".into()));
    pages.push(("units".into(), "Every unit".into()));
    pages
}

/// The cards on a page, for pages made of cards.
fn page_cards(name: &str) -> Option<(String, Vec<Card>)> {
    let mut cards: Vec<Card>;
    let title: String;
    match name {
        "physical" => {
            title = "Physical constants (use the name; the value carries its units)".into();
            cards = constant_cards("physical");
        }
        "helpers" => {
            title = "Short helper functions and alternative names".into();
            cards = helper_cards();
        }
        other => {
            let topic = find_topic(other)?;
            title = topic.title.to_string();
            cards = topic.entries.iter().map(Card::from_entry).collect();
            if topic.name == "constants" {
                cards.extend(constant_cards("math"));
            }
        }
    }
    Some((title, cards))
}

/// Every card on every page, for lookup by name and for the tests.
pub fn all_cards() -> Vec<Card> {
    let mut out: Vec<Card> = TOPICS
        .iter()
        .flat_map(|t| t.entries.iter().map(Card::from_entry))
        .collect();
    out.extend(constant_cards("math"));
    out.extend(constant_cards("physical"));
    out.extend(helper_cards());
    out
}

/// The topic called `name`, or whose name starts with it.
pub fn find_topic(name: &str) -> Option<&'static Topic> {
    let name = name.trim().to_lowercase();
    TOPICS.iter().find(|t| t.name == name).or_else(|| {
        (name.len() >= 2)
            .then(|| TOPICS.iter().find(|t| t.name.starts_with(&name)))
            .flatten()
    })
}

fn find_cards(name: &str) -> Vec<Card> {
    let name = name.trim().to_lowercase();
    let mut hits: Vec<Card> = Vec::new();
    for card in all_cards() {
        if card.names.iter().any(|n| n.to_lowercase() == name)
            && !hits.iter().any(|seen| seen.names.contains(&card.names[0]))
        {
            hits.push(card);
        }
    }
    hits
}

fn card_rows(card: &Card) -> Vec<(String, String)> {
    vec![
        ("is".into(), card.meaning.clone()),
        ("type".into(), card.type_it.clone()),
        ("try".into(), card.try_it.clone()),
    ]
}

/// `/ref`: the list of pages and the lookup syntax.
pub fn overview(r: &Renderer) -> String {
    let rows: Vec<(String, String)> = page_names()
        .into_iter()
        .map(|(name, title)| (format!("/ref {name}"), title))
        .collect();
    let mut out = r.list("Reference: what things mean and how to type them", &rows);
    out.push_str("\n\n");
    out.push_str(&r.notice(
        "Look up one thing by name: /ref pi   /ref √   /ref sin   /ref hypot   /ref ideal_gas   /ref kg",
    ));
    out
}

fn cards_page(r: &Renderer, title: &str, cards: &[Card]) -> String {
    let mut out = r.list(title, &[]);
    for card in cards {
        out.push_str("\n\n");
        out.push_str(&r.list(&card.names.join("  "), &card_rows(card)));
    }
    out
}

fn formula_page(r: &Renderer, f: &formulas::Formula) -> String {
    let mut rows: Vec<(String, String)> = vec![("equation".into(), f.equation.into())];
    for v in f.vars {
        let mut note = v.name.to_string();
        if !v.unit.is_empty() {
            note.push_str(&format!(" ({})", v.unit));
        }
        if let Some(default) = v.default {
            note.push_str(&format!(", default {default}"));
        }
        rows.push((v.symbol.into(), note));
    }
    let inputs = formulas::positional_variables(f, &[]);
    let named: Vec<String> = f
        .vars
        .iter()
        .skip(1)
        .filter(|v| v.default.is_none())
        .take(2)
        .map(|v| format!("{} = ...", v.symbol))
        .collect();
    rows.push((
        "short".into(),
        format!(
            "{}({})   finds {}",
            f.id,
            inputs.join(", "),
            f.vars.first().map_or("", |v| v.symbol)
        ),
    ));
    rows.push((
        "named".into(),
        format!(
            "{}({}, ...)   give every value but one and it solves for that one",
            f.id,
            named.join(", ")
        ),
    ));
    r.list(&format!("{}  ({})", f.title, f.id), &rows)
}

fn unit_page(r: &Renderer, def: &units::UnitDef) -> String {
    r.list(
        &def.names.join(", "),
        &[
            ("measures".into(), dim_name(&def.dim)),
            (
                "use".into(),
                format!(
                    "10 {} to ...   convert between units of the same kind",
                    def.symbol()
                ),
            ),
        ],
    )
}

/// What `/ref [query]` prints. `Err` carries the message for an unknown query.
pub fn lookup(r: &Renderer, query: Option<&str>) -> Result<String, String> {
    let Some(query) = query.map(str::trim).filter(|q| !q.is_empty()) else {
        return Ok(overview(r));
    };
    let lower = query.to_lowercase();
    if lower == "formulas" || lower == "formula" {
        let rows: Vec<_> = formulas::all()
            .iter()
            .map(|f| (f.id.to_string(), f.title.to_string()))
            .collect();
        return Ok(r.list("Formulas: /ref <name> shows the variables", &rows));
    }
    if lower == "units" || lower == "unit" {
        let rows: Vec<_> = units::all()
            .iter()
            .map(|d| (d.names.join(", "), dim_name(&d.dim)))
            .collect();
        return Ok(r.list("Units: /ref <name> shows what one measures", &rows));
    }
    if let Some((title, cards)) = page_cards(&lower) {
        return Ok(cards_page(r, &title, &cards));
    }
    let hits = find_cards(&lower);
    if !hits.is_empty() {
        return Ok(hits
            .iter()
            .map(|card| r.list(&card.names.join("  "), &card_rows(card)))
            .collect::<Vec<_>>()
            .join("\n\n"));
    }
    if let Some(f) = formulas::find(&lower).or_else(|| formulas::find(query)) {
        return Ok(formula_page(r, f));
    }
    if let Some(def) = units::lookup(query).or_else(|| units::lookup(&lower)) {
        return Ok(unit_page(r, def));
    }
    // Close names: cards, pages and formulas that start with what was typed.
    let mut near: Vec<String> = all_cards()
        .into_iter()
        .flat_map(|c| c.names)
        .chain(page_names().into_iter().map(|(n, _)| n))
        .chain(formulas::all().iter().map(|f| f.id.to_string()))
        .filter(|n| {
            let n = n.to_lowercase();
            n.starts_with(&lower) || (n.len() >= 2 && lower.starts_with(&n))
        })
        .collect();
    near.sort();
    near.dedup();
    near.truncate(6);
    Err(if near.is_empty() {
        format!("nothing called `{query}`; /ref lists the pages")
    } else {
        format!(
            "nothing called `{query}`; did you mean {}?",
            near.join(", ")
        )
    })
}
