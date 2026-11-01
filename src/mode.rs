//! The three calculation modes.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// Primary calculation mode. Each mode is a superset of the previous one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Simple,
    Scientific,
    Solver,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Simple, Mode::Scientific, Mode::Solver];

    pub fn name(self) -> &'static str {
        match self {
            Mode::Simple => "Simple",
            Mode::Scientific => "Scientific",
            Mode::Solver => "Solver",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Mode::Simple => "everyday arithmetic, fractions, percentages",
            Mode::Scientific => "roots, trigonometry, logarithms, constants",
            Mode::Solver => "algebra, matrices, calculus, physics, units",
        }
    }
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Mode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "simple" | "s" => Ok(Mode::Simple),
            "scientific" | "sci" => Ok(Mode::Scientific),
            "solver" | "solve" => Ok(Mode::Solver),
            other => Err(format!(
                "unknown mode `{other}` (expected simple, scientific or solver)"
            )),
        }
    }
}

/// Mathematical constants available as bare names.
pub fn is_constant(name: &str) -> bool {
    matches!(name, "pi" | "e")
}

const SCIENTIFIC_FUNCTIONS: &[&str] = &[
    "sqrt", "cbrt", "root", "abs", "exp", "ln", "log", "log2", "log10", "sin", "cos", "tan",
    "asin", "acos", "atan", "sinh", "cosh", "tanh", "fact", "floor", "ceil", "round", "min", "max",
    "rad", "deg", "pi", "e", "conj", "re", "im", "arg",
];

/// Commands that are worked out by a Solver engine rather than the arithmetic reducer.
pub const SOLVER_COMMANDS: &[&str] = &[
    "solve",
    "system",
    "expand",
    "factor",
    "simplify",
    "diff",
    "integrate",
    "limit",
    "det",
    "inv",
    "transpose",
    "rref",
    "ref",
    "rank",
    "trace",
    "linsolve",
    "eigenvalues",
    "eigenvectors",
    "eig",
    "identity",
    "dot",
    "cross",
    "mag",
    "norm",
    "angle",
    "proj",
    "unit",
    "mean",
    "median",
    "mode",
    "var",
    "varp",
    "stdev",
    "stdevp",
    "sum",
    "range",
    "convert",
    "dim",
    "physics",
    "formula",
    "formulas",
];

/// Every function, constant, command and formula name, for completion.
pub fn all_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = SCIENTIFIC_FUNCTIONS
        .iter()
        .chain(SOLVER_COMMANDS)
        .copied()
        .collect();
    names.extend(crate::engine::formulas::all().iter().map(|f| f.id));
    names.sort_unstable();
    names.dedup();
    names
}

/// True for names that are called like functions (`sin(x)`, `solve(...)`).
pub fn is_function_name(name: &str) -> bool {
    (SCIENTIFIC_FUNCTIONS.contains(&name) && !is_constant(name))
        || SOLVER_COMMANDS.contains(&name)
        || crate::engine::formulas::find(name).is_some()
}

/// The lowest mode in which a named function, constant or command is offered.
/// Returns `None` for names Calc-Nexus does not know at all.
pub fn required_mode(name: &str) -> Option<Mode> {
    if SCIENTIFIC_FUNCTIONS.contains(&name) {
        Some(Mode::Scientific)
    } else if SOLVER_COMMANDS.contains(&name) || crate::engine::formulas::find(name).is_some() {
        Some(Mode::Solver)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_names_and_aliases() {
        assert_eq!("Simple".parse(), Ok(Mode::Simple));
        assert_eq!("sci".parse(), Ok(Mode::Scientific));
        assert_eq!(" SOLVER ".parse(), Ok(Mode::Solver));
        assert!("fast".parse::<Mode>().is_err());
    }

    #[test]
    fn required_mode_classifies_names() {
        assert_eq!(required_mode("sqrt"), Some(Mode::Scientific));
        assert_eq!(required_mode("solve"), Some(Mode::Solver));
        assert_eq!(required_mode("nonsense"), None);
    }

    #[test]
    fn modes_are_ordered_by_capability() {
        assert!(Mode::Simple < Mode::Scientific && Mode::Scientific < Mode::Solver);
    }
}
