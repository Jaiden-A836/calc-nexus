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
pub enum Command {
    Help,
    Quit,
    Clear,
    Settings,
    Vars,
    Units,
    Formulas,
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

pub const COMMAND_NAMES: [&str; 16] = [
    "help",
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

/// Parses a line beginning with `/`. Errors are user-facing messages.
pub fn parse_command(line: &str) -> Result<Command, String> {
    let body = line.trim().trim_start_matches('/');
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
        ("help" | "h" | "?", None) => Ok(Command::Help),
        ("quit" | "exit" | "q", None) => Ok(Command::Quit),
        ("clear" | "cls", None) => Ok(Command::Clear),
        ("settings", None) => Ok(Command::Settings),
        ("vars", None) => Ok(Command::Vars),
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
        (other, _) => Err(format!("unknown command /{other}; try /help")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_commands() {
        assert_eq!(parse_command("/help"), Ok(Command::Help));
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
    fn rejects_invalid_commands() {
        for bad in [
            "/precision 999",
            "/precision x",
            "/auto maybe",
            "/mode a b",
            "/frobnicate",
            "/",
            "/help me",
            "/angle grads",
            "/history 0",
            "/steps maybe",
            "/format fancy",
        ] {
            assert!(parse_command(bad).is_err(), "{bad} should be rejected");
        }
    }
}
