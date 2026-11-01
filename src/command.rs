//! Slash-command parsing.

use crate::config::MAX_PRECISION;
use crate::mode::Mode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Help,
    Quit,
    Settings,
    /// `None` lists the modes.
    Mode(Option<Mode>),
    Auto(Option<bool>),
    Precision(Option<u32>),
}

pub const COMMAND_NAMES: [&str; 6] = ["help", "mode", "auto", "precision", "settings", "quit"];

/// Parses a line beginning with `/`. Errors are user-facing messages.
pub fn parse_command(line: &str) -> Result<Command, String> {
    let body = line.trim().trim_start_matches('/');
    let mut parts = body.split_whitespace();
    let name = parts.next().unwrap_or("").to_ascii_lowercase();
    let arg = parts.next();
    if parts.next().is_some() {
        return Err(format!("/{name} takes at most one argument"));
    }
    match (name.as_str(), arg) {
        ("help" | "h" | "?", None) => Ok(Command::Help),
        ("quit" | "exit" | "q", None) => Ok(Command::Quit),
        ("settings", None) => Ok(Command::Settings),
        ("mode", None) => Ok(Command::Mode(None)),
        ("mode", Some(m)) => m.parse().map(|m| Command::Mode(Some(m))),
        ("auto", None) => Ok(Command::Auto(None)),
        ("auto", Some(v)) => match v.to_ascii_lowercase().as_str() {
            "on" | "true" | "yes" => Ok(Command::Auto(Some(true))),
            "off" | "false" | "no" => Ok(Command::Auto(Some(false))),
            _ => Err("/auto expects `on` or `off`".into()),
        },
        ("precision", None) => Ok(Command::Precision(None)),
        ("precision", Some(n)) => match n.parse::<u32>() {
            Ok(n) if n <= MAX_PRECISION => Ok(Command::Precision(Some(n))),
            _ => Err(format!(
                "/precision expects a whole number from 0 to {MAX_PRECISION}"
            )),
        },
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
        assert_eq!(parse_command("/exit"), Ok(Command::Quit));
    }

    #[test]
    fn rejects_invalid_commands() {
        assert!(parse_command("/precision 999").is_err());
        assert!(parse_command("/precision x").is_err());
        assert!(parse_command("/auto maybe").is_err());
        assert!(parse_command("/mode a b").is_err());
        assert!(parse_command("/frobnicate").is_err());
        assert!(parse_command("/").is_err());
        assert!(parse_command("/help me").is_err());
    }
}
