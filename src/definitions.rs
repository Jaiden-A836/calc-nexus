//! User-defined units and formulas, read from `definitions.toml` beside the config file.
//!
//! ```toml
//! [[unit]]
//! names = ["furlong", "furlongs"]
//! value = "201.168 m"
//!
//! [[formula]]
//! id = "hooke"
//! title = "Hooke's law"
//! equation = "F = k*x"
//! vars = [
//!     { symbol = "F", name = "force", unit = "N" },
//!     { symbol = "k", name = "spring constant", unit = "N/m" },
//!     { symbol = "x", name = "extension", unit = "m" },
//! ]
//! ```
//!
//! Units are measured in terms of units that already exist. A formula's rearrangements are
//! derived when the equation is a polynomial that is linear in the variable; otherwise they are
//! given in a `[formula.solve]` table.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use num_traits::Zero;
use serde::{Deserialize, Serialize};

use crate::config::Angle;
use crate::engine::arithmetic::{Env, simplify};
use crate::engine::formulas::{self, FormulaSpec};
use crate::expr::Expr;
use crate::mode::{is_constant, is_function_name, required_mode};
use crate::parser::{ParseOptions, parse};
use crate::solution::Answer;
use crate::units::{self, DIMENSIONLESS};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Definitions {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unit: Vec<UnitEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub formula: Vec<FormulaEntry>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnitEntry {
    pub names: Vec<String>,
    /// How much one of this unit is, in units that already exist (`"201.168 m"`).
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FormulaEntry {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default = "custom")]
    pub category: String,
    pub equation: String,
    pub vars: Vec<VarEntry>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub solve: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VarEntry {
    pub symbol: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
}

fn custom() -> String {
    "custom".into()
}

/// `definitions.toml` beside the config file.
pub fn path_beside(config: &Path) -> PathBuf {
    config.with_file_name("definitions.toml")
}

impl Definitions {
    /// A missing file is empty; an unreadable or invalid one is an error message.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
        };
        toml::from_str(&text).map_err(|e| format!("invalid {}: {}", path.display(), e.message()))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        }
        let text = toml::to_string_pretty(self).map_err(|e| e.to_string())?;
        let mut temp = path.as_os_str().to_owned();
        temp.push(".tmp");
        let temp = PathBuf::from(temp);
        fs::write(&temp, text).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        fs::rename(&temp, path).map_err(|e| {
            let _ = fs::remove_file(&temp);
            format!("cannot write {}: {e}", path.display())
        })
    }

    /// Registers every definition; the returned messages describe the ones that were rejected.
    pub fn install(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for entry in &self.unit {
            if let Err(e) = define_unit(&entry.names, &entry.value) {
                problems.push(e);
            }
        }
        for entry in &self.formula {
            let spec = FormulaSpec {
                id: entry.id.clone(),
                title: entry.title.clone(),
                category: entry.category.clone(),
                equation: entry.equation.clone(),
                vars: entry
                    .vars
                    .iter()
                    .map(|v| {
                        (
                            v.symbol.clone(),
                            v.name.clone(),
                            v.unit.clone(),
                            v.default.clone(),
                        )
                    })
                    .collect(),
                solve: entry.solve.clone().into_iter().collect(),
            };
            if let Err(e) = formulas::define_formula(&spec) {
                problems.push(e);
            }
        }
        problems
    }
}

/// Defines a unit from its names and a value written with existing units, such as
/// `201.168 m` or `1/8 mi`.
pub fn define_unit(names: &[String], value: &str) -> Result<(), String> {
    let first = names.first().map_or("unit", String::as_str);
    let expr = parse(
        value,
        ParseOptions {
            shorthand: true,
            units: true,
        },
    )
    .map_err(|e| format!("{first}: the value `{value}` is not valid ({e})"))?;
    if matches!(expr, Expr::Eq(..)) {
        return Err(format!(
            "{first}: the value `{value}` must be an amount, not an equation"
        ));
    }
    let simplified = simplify(
        &expr,
        &Env {
            angle: Angle::Degrees,
            auto: false,
        },
    )
    .map_err(|e| format!("{first}: {e}"))?;
    let Answer::Value(v) = simplified.answer else {
        return Err(format!(
            "{first}: the value `{value}` must be an exact amount such as 201.168 m"
        ));
    };
    let Some(exact) = v.scalar.exact().cloned() else {
        return Err(format!(
            "{first}: the value `{value}` must be exact, not an approximation"
        ));
    };
    let (factor, dim) = match &v.unit {
        Some(unit) if unit.is_offset_scale() => {
            return Err(format!(
                "{first}: units on a temperature scale (degC, degF) cannot be a base for a new unit"
            ));
        }
        Some(unit) => (exact * unit.factor(), unit.dim()),
        None => (exact, DIMENSIONLESS),
    };
    if factor.is_zero() {
        return Err(format!("{first}: a unit cannot be zero"));
    }
    units::define_unit(names, dim, &factor, &|n| {
        is_function_name(n)
            || is_constant(n)
            || required_mode(n).is_some()
            || matches!(n, "of" | "to" | "in")
    })
    .map(|_| ())
    .map_err(|e| format!("{first}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::lookup;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_unit_is_measured_in_existing_units() {
        define_unit(&names(&["testfurlong", "testfurlongs"]), "201.168 m").unwrap();
        let def = lookup("testfurlongs").unwrap();
        assert_eq!(def.dim, lookup("m").unwrap().dim);
        assert_eq!(
            def.factor(),
            num_rational::BigRational::new(201_168.into(), 1000.into())
        );
        // A unit can be built from another user unit, and from a compound unit.
        define_unit(&names(&["testleague"]), "3 testfurlong").unwrap();
        define_unit(&names(&["testrpm"]), "1 Hz / 60").unwrap();
        assert_eq!(lookup("testrpm").unwrap().dim, lookup("Hz").unwrap().dim);
    }

    #[test]
    fn bad_units_are_rejected_with_a_reason() {
        let err = |n: &[&str], v: &str| define_unit(&names(n), v).unwrap_err();
        assert!(err(&["m"], "2 ft").contains("already a unit"));
        assert!(err(&["sin"], "2 m").contains("function"));
        assert!(err(&["to"], "2 m").contains("keyword"));
        assert!(err(&["bad name"], "2 m").contains("not a valid unit name"));
        assert!(err(&["testzero"], "0 m").contains("zero"));
        assert!(err(&["testnoise"], "2 nonsense").contains("unknown name `nonsense`"));
        assert!(err(&["testtemp"], "5 degC").contains("temperature"));
    }

    #[test]
    fn formulas_get_derived_rearrangements() {
        let defs: Definitions = toml::from_str(
            r#"
            [[formula]]
            id = "testspring"
            equation = "F = k*x"
            vars = [
              { symbol = "F", unit = "N" },
              { symbol = "k", unit = "N/m" },
              { symbol = "x", unit = "m" },
            ]
            "#,
        )
        .unwrap();
        assert!(defs.install().is_empty());
        let f = formulas::find("testspring").unwrap();
        let solved: Vec<&str> = f.solutions.iter().map(|(s, _)| *s).collect();
        assert_eq!(solved, ["F", "k", "x"]);
    }

    #[test]
    fn invalid_formulas_report_why() {
        let defs: Definitions = toml::from_str(
            r#"
            [[formula]]
            id = "Bad Id"
            equation = "y = x"
            vars = [{ symbol = "y" }, { symbol = "x" }]

            [[formula]]
            id = "testmissing"
            equation = "y = x + z"
            vars = [{ symbol = "y" }, { symbol = "x" }]

            [[formula]]
            id = "testunit"
            equation = "y = x"
            vars = [{ symbol = "y", unit = "furlongz" }, { symbol = "x" }]

            [[formula]]
            id = "testquad"
            equation = "y = x^2"
            vars = [{ symbol = "y" }, { symbol = "x" }]
            "#,
        )
        .unwrap();
        let problems = defs.install();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[0].contains("must be lowercase"));
        assert!(problems[1].contains("not listed in vars"));
        assert!(problems[2].contains("cannot read the unit"));
        // y = x^2 is solvable for y only; x needs a rearrangement of its own.
        let quad = formulas::find("testquad").unwrap();
        assert_eq!(quad.solutions.len(), 1);
    }

    #[test]
    fn definitions_round_trip_through_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("definitions.toml");
        assert_eq!(Definitions::load(&path).unwrap(), Definitions::default());
        let defs = Definitions {
            unit: vec![UnitEntry {
                names: names(&["testroundtrip"]),
                value: "2 m".into(),
            }],
            formula: Vec::new(),
        };
        defs.save(&path).unwrap();
        assert_eq!(Definitions::load(&path).unwrap(), defs);
        std::fs::write(&path, "unit = 5").unwrap();
        assert!(Definitions::load(&path).unwrap_err().contains("invalid"));
    }
}
