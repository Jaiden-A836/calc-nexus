//! Slash-command parsing.

use crate::config::{Angle, Detect, MAX_PRECISION, Notation};
use crate::mode::Mode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryArg {
    List,
    Run(usize),
    Clear,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitArg {
    /// `/unit furlong, furlongs = 201.168 m`
    Define { names: Vec<String>, value: String },
    /// `/unit remove furlong`
    Remove(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Unit(UnitArg),
    /// `/help [topic]`
    Help(Option<String>),
    Quit,
    Clear,
    Settings,
    Vars,
    /// `/vars clear` forgets every stored name.
    VarsClear,
    /// `/examples [topic]`
    Examples(Option<String>),
    Units,
    Formulas,
    /// `/ref [name]`: what a symbol, constant, function, formula or unit means.
    Ref(Option<String>),
    /// `None` lists the modes.
    Mode(Option<Mode>),
    Auto(Option<bool>),
    Precision(Option<u32>),
    Angle(Option<Angle>),
    Format(Option<Notation>),
    Steps(Option<bool>),
    Color(Option<Detect>),
    History(HistoryArg),
}

pub const COMMAND_NAMES: [&str; 19] = [
    "help",
    "ref",
    "examples",
    "mode",
    "auto",
    "precision",
    "angle",
    "format",
    "steps",
    "color",
    "settings",
    "history",
    "vars",
    "units",
    "unit",
    "formulas",
    "clear",
    "exit",
    "quit",
];

fn on_off(command: &str, arg: &str) -> Result<bool, String> {
    match arg.to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" => Ok(true),
        "off" | "false" | "no" => Ok(false),
        _ => Err(format!("/{command} expects `on` or `off`")),
    }
}

/// The command name nearest to a mistyped one, if any is close enough to suggest.
fn closest_command(typed: &str) -> Option<&'static str> {
    fn distance(a: &str, b: &str) -> usize {
        let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
        let mut prev: Vec<usize> = (0..=b.len()).collect();
        for (i, ca) in a.iter().enumerate() {
            let mut row = vec![i + 1];
            for (j, cb) in b.iter().enumerate() {
                row.push(
                    (prev[j] + usize::from(ca != cb))
                        .min(prev[j + 1] + 1)
                        .min(row[j] + 1),
                );
            }
            prev = row;
        }
        prev[b.len()]
    }
    COMMAND_NAMES
        .iter()
        .copied()
        .find(|c| c.starts_with(typed) && typed.len() >= 2)
        .or_else(|| {
            COMMAND_NAMES
                .iter()
                .copied()
                .filter(|c| distance(c, typed) <= 2)
                .min_by_key(|c| distance(c, typed))
        })
}

fn parse_unit(rest: &str) -> Result<Command, String> {
    if let Some(name) = rest.strip_prefix("remove ").map(str::trim) {
        return if name.is_empty() || name.contains(char::is_whitespace) {
            Err("/unit remove expects one unit name".into())
        } else {
            Ok(Command::Unit(UnitArg::Remove(name.to_string())))
        };
    }
    let Some((left, value)) = rest.split_once('=') else {
        return Err("/unit expects names and a value: /unit furlong = 201.168 m".into());
    };
    let names: Vec<String> = left
        .split(',')
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .collect();
    let value = value.trim();
    if names.is_empty() || value.is_empty() {
        return Err("/unit expects names and a value: /unit furlong = 201.168 m".into());
    }
    Ok(Command::Unit(UnitArg::Define {
        names,
        value: value.to_string(),
    }))
}

/// Parses a line beginning with `/`. Errors are user-facing messages.
pub fn parse_command(line: &str) -> Result<Command, String> {
    let body = line.trim().trim_start_matches('/');
    if let Some(rest) = body.strip_prefix("unit ").map(str::trim) {
        return parse_unit(rest);
    }
    if body.trim() == "unit" {
        return Err(
            "/unit defines a unit: /unit furlong = 201.168 m, or /unit remove furlong".into(),
        );
    }
    let mut parts = body.split_whitespace();
    let name = parts.next().unwrap_or("").to_ascii_lowercase();
    let arg = parts.next();
    if parts.next().is_some() {
        return Err(format!("/{name} takes at most one argument"));
    }
    let optional = |parse: &dyn Fn(&str) -> Result<Command, String>, empty: Command| match arg {
        None => Ok(empty),
        Some(a) => parse(a),
    };
    match (name.as_str(), arg) {
        ("help" | "h" | "?", topic) => Ok(Command::Help(topic.map(str::to_ascii_lowercase))),
        ("quit" | "exit" | "q", None) => Ok(Command::Quit),
        ("clear" | "cls", None) => Ok(Command::Clear),
        ("settings", None) => Ok(Command::Settings),
        ("vars", None) => Ok(Command::Vars),
        ("vars", Some("clear")) => Ok(Command::VarsClear),
        ("examples" | "example" | "try" | "start", topic) => {
            Ok(Command::Examples(topic.map(str::to_ascii_lowercase)))
        }
        ("ref" | "reference", topic) => Ok(Command::Ref(topic.map(str::to_string))),
        ("units", None) => Ok(Command::Units),
        ("formulas", None) => Ok(Command::Formulas),
        ("mode", _) => optional(
            &|a| a.parse().map(|m| Command::Mode(Some(m))),
            Command::Mode(None),
        ),
        ("auto", _) => optional(
            &|a| on_off("auto", a).map(|b| Command::Auto(Some(b))),
            Command::Auto(None),
        ),
        ("steps", _) => optional(
            &|a| on_off("steps", a).map(|b| Command::Steps(Some(b))),
            Command::Steps(None),
        ),
        ("angle", _) => optional(
            &|a| a.parse().map(|v| Command::Angle(Some(v))),
            Command::Angle(None),
        ),
        ("format", _) => optional(
            &|a| a.parse().map(|v| Command::Format(Some(v))),
            Command::Format(None),
        ),
        ("color" | "colour", _) => optional(
            &|a| match a.to_ascii_lowercase().as_str() {
                "auto" => Ok(Command::Color(Some(Detect::Auto))),
                "on" | "always" => Ok(Command::Color(Some(Detect::Always))),
                "off" | "never" => Ok(Command::Color(Some(Detect::Never))),
                _ => Err("/color expects auto, on or off".into()),
            },
            Command::Color(None),
        ),
        ("precision", _) => optional(
            &|a| match a.parse::<u32>() {
                Ok(n) if n <= MAX_PRECISION => Ok(Command::Precision(Some(n))),
                _ => Err(format!(
                    "/precision expects a whole number from 0 to {MAX_PRECISION}"
                )),
            },
            Command::Precision(None),
        ),
        ("history", _) => optional(
            &|a| match a.parse::<usize>() {
                Ok(n) if n >= 1 => Ok(Command::History(HistoryArg::Run(n))),
                _ if a.eq_ignore_ascii_case("clear") => Ok(Command::History(HistoryArg::Clear)),
                _ => Err("/history expects an entry number or `clear`".into()),
            },
            Command::History(HistoryArg::List),
        ),
        ("", _) => Err("empty command; try /help".into()),
        (other, _) if COMMAND_NAMES.contains(&other) => {
            Err(format!("invalid arguments for /{other}"))
        }
        (other, _) => Err(match closest_command(other) {
            Some(near) => {
                format!("unknown command /{other}; did you mean /{near}? (/help lists commands)")
            }
            None => format!("unknown command /{other}; /help lists commands"),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_commands() {
        assert_eq!(parse_command("/help"), Ok(Command::Help(None)));
        assert_eq!(
            parse_command("/help Solver"),
            Ok(Command::Help(Some("solver".into())))
        );
        assert_eq!(
            parse_command("/mode sci"),
            Ok(Command::Mode(Some(Mode::Scientific)))
        );
        assert_eq!(parse_command("/auto OFF"), Ok(Command::Auto(Some(false))));
        assert_eq!(
            parse_command("/precision 4"),
            Ok(Command::Precision(Some(4)))
        );
        assert_eq!(
            parse_command("/angle radians"),
            Ok(Command::Angle(Some(Angle::Radians)))
        );
        assert_eq!(parse_command("/angle"), Ok(Command::Angle(None)));
        assert_eq!(
            parse_command("/format sci"),
            Ok(Command::Format(Some(Notation::Scientific)))
        );
        assert_eq!(parse_command("/steps off"), Ok(Command::Steps(Some(false))));
        assert_eq!(
            parse_command("/color never"),
            Ok(Command::Color(Some(Detect::Never)))
        );
        assert_eq!(
            parse_command("/history"),
            Ok(Command::History(HistoryArg::List))
        );
        assert_eq!(
            parse_command("/history 3"),
            Ok(Command::History(HistoryArg::Run(3)))
        );
        assert_eq!(
            parse_command("/history clear"),
            Ok(Command::History(HistoryArg::Clear))
        );
        assert_eq!(parse_command("/exit"), Ok(Command::Quit));
        assert_eq!(parse_command("/clear"), Ok(Command::Clear));
    }

    #[test]
    fn suggests_the_nearest_command() {
        let message = |c: &str| parse_command(c).unwrap_err();
        assert!(message("/mod").contains("did you mean /mode"));
        assert!(message("/presicion 3").contains("did you mean /precision"));
        assert!(message("/qwertyuiop").contains("/help lists commands"));
    }

    #[test]
    fn rejects_invalid_commands() {
        for bad in [
            "/precision 999",
            "/precision x",
            "/auto maybe",
            "/mode a b",
            "/frobnicate",
            "/",
            "/angle grads",
            "/history 0",
            "/steps maybe",
            "/format fancy",
        ] {
            assert!(parse_command(bad).is_err(), "{bad} should be rejected");
        }
    }
}
