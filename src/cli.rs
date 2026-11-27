//! Command-line arguments.

use std::path::PathBuf;

use clap::Parser;

use crate::config::MAX_PRECISION;
use crate::mode::Mode;

/// A terminal calculator that shows its working.
///
/// With an expression, prints the working and exits. Without one, starts an
/// interactive session.
#[derive(Debug, Parser)]
#[command(
    name = "calc-nexus",
    version,
    after_help = "EXAMPLES:
  calc-nexus                          start the interactive calculator
  calc-nexus \"3x + 5 = 20\"           solve one problem and exit
  calc-nexus \"-5^2\"                  expressions may start with a minus
  calc-nexus \"ideal_gas(n = 1 mol, T = 273.15 K, P = 1 atm) to L\"

Inside the calculator, type /examples to see problems for maths, physics and chemistry,
and /help for everything else."
)]
pub struct Cli {
    /// Expression to evaluate once (omit for an interactive session).
    #[arg(allow_hyphen_values = true)]
    pub expression: Vec<String>,

    /// Calculation mode for this run.
    #[arg(short, long)]
    pub mode: Option<Mode>,

    /// Turn Auto interpretation on or off for this run.
    #[arg(long, value_name = "on|off", value_parser = parse_on_off)]
    pub auto: Option<bool>,

    /// Decimal places for approximations.
    #[arg(short, long, value_parser = clap::value_parser!(u32).range(0..=i64::from(MAX_PRECISION)))]
    pub precision: Option<u32>,

    /// Disable colored output.
    #[arg(long)]
    pub no_color: bool,

    /// Use ASCII symbols only.
    #[arg(long)]
    pub ascii: bool,

    /// Path to the config file.
    #[arg(long, value_name = "PATH")]
    pub config: Option<PathBuf>,
}

fn parse_on_off(value: &str) -> Result<bool, String> {
    match value.to_ascii_lowercase().as_str() {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err("expected `on` or `off`".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_flags_and_expression() {
        let cli =
            Cli::try_parse_from(["calc-nexus", "-m", "sci", "--auto", "off", "-p", "3", "1+1"])
                .unwrap();
        assert_eq!(cli.mode, Some(Mode::Scientific));
        assert_eq!(cli.auto, Some(false));
        assert_eq!(cli.precision, Some(3));
        assert_eq!(cli.expression, ["1+1"]);
    }

    #[test]
    fn rejects_bad_values() {
        assert!(Cli::try_parse_from(["calc-nexus", "--auto", "maybe"]).is_err());
        assert!(Cli::try_parse_from(["calc-nexus", "-p", "99"]).is_err());
    }
}
