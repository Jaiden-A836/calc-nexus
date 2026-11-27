//! Quick reference shown by `/ref`: what a symbol, constant or function means, and how to type
//! it here. Every `try_it` line is run by the test suite, so the page cannot drift away from
//! what the calculator accepts.

use crate::engine::formulas;
use crate::render::Renderer;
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

/// The topic called `name`, or whose name starts with it.
pub fn find_topic(name: &str) -> Option<&'static Topic> {
    let name = name.trim().to_lowercase();
    TOPICS.iter().find(|t| t.name == name).or_else(|| {
        (name.len() >= 2)
            .then(|| TOPICS.iter().find(|t| t.name.starts_with(&name)))
            .flatten()
    })
}

/// The entries (with their topic) that go by `name`.
fn find_entries(name: &str) -> Vec<(&'static Topic, &'static Entry)> {
    let name = name.trim().to_lowercase();
    TOPICS
        .iter()
        .flat_map(|t| t.entries.iter().map(move |en| (t, en)))
        .filter(|(_, en)| en.names.iter().any(|n| n.to_lowercase() == name))
        .fold(Vec::new(), |mut hits, hit| {
            // The same thing listed on two pages (pi) is shown once.
            if !hits
                .iter()
                .any(|(_, seen): &(_, &Entry)| seen.names.contains(&hit.1.names[0]))
            {
                hits.push(hit);
            }
            hits
        })
}

/// `/ref`: the list of pages and the lookup syntax.
pub fn overview(r: &Renderer) -> String {
    let mut rows: Vec<(String, String)> = TOPICS
        .iter()
        .map(|t| (format!("/ref {}", t.name), t.title.to_string()))
        .collect();
    rows.push(("/ref formulas".into(), "every formula, by name".into()));
    rows.push(("/ref units".into(), "every unit".into()));
    let mut out = r.list("Reference: what things mean and how to type them", &rows);
    out.push_str("\n\n");
    out.push_str(&r.notice(
        "Look up one thing by name: /ref pi   /ref √   /ref sin   /ref ideal_gas   /ref kg",
    ));
    out
}

/// A topic page: one row per entry, then the line to copy.
fn topic_page(r: &Renderer, topic: &Topic) -> String {
    let mut out = String::new();
    for (i, en) in topic.entries.iter().enumerate() {
        if i == 0 {
            out.push_str(&r.list(topic.title, &[]));
        }
        out.push_str("\n\n");
        out.push_str(&r.list(
            &en.names.join("  "),
            &[
                ("is".into(), en.meaning.into()),
                ("type".into(), en.type_it.into()),
                ("try".into(), en.try_it.into()),
            ],
        ));
    }
    out
}

fn entry_page(r: &Renderer, hits: &[(&Topic, &Entry)]) -> String {
    hits.iter()
        .map(|(_, en)| {
            r.list(
                &en.names.join("  "),
                &[
                    ("is".into(), en.meaning.into()),
                    ("type".into(), en.type_it.into()),
                    ("try".into(), en.try_it.into()),
                ],
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n")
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
    let args: Vec<String> = f
        .vars
        .iter()
        .take(2)
        .map(|v| format!("{} = ...", v.symbol))
        .collect();
    rows.push((
        "use".into(),
        format!(
            "{}({}, ...)   give every value but one and it solves for that one",
            f.id,
            args.join(", ")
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
    if let Some(topic) = find_topic(&lower) {
        return Ok(topic_page(r, topic));
    }
    let hits = find_entries(&lower);
    if !hits.is_empty() {
        return Ok(entry_page(r, &hits));
    }
    if let Some(f) = formulas::find(&lower).or_else(|| formulas::find(query)) {
        return Ok(formula_page(r, f));
    }
    if let Some(def) = units::lookup(query).or_else(|| units::lookup(&lower)) {
        return Ok(unit_page(r, def));
    }
    // Close names: entries and formulas that start with what was typed.
    let mut near: Vec<String> = TOPICS
        .iter()
        .flat_map(|t| t.entries.iter().flat_map(|en| en.names.iter()))
        .chain(TOPICS.iter().map(|t| &t.name))
        .filter(|n| {
            let n = n.to_lowercase();
            n.starts_with(&lower) || (n.len() >= 2 && lower.starts_with(&n))
        })
        .map(|n| (*n).to_string())
        .collect();
    near.extend(
        formulas::all()
            .iter()
            .filter(|f| f.id.starts_with(&lower))
            .map(|f| f.id.to_string()),
    );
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
