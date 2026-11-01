//! The `Auto` setting.
//!
//! Auto is a small, closed set of deterministic conveniences. It never changes
//! how an expression is calculated, only how ambiguous input is read:
//!
//! 1. shorthand syntax: `20% of 50` and implicit multiplication `2(3 + 4)`
//!    (enabled in the parser via `ParseOptions::shorthand`);
//! 2. relative percentages: `200 + 10%` means `200 + (10% of 200)`;
//! 3. mode suggestions when input needs a higher mode;
//! 4. a calculation with no real value (`sqrt(-4)`) is retried with complex numbers, and the
//!    result says so.
//!
//! With Auto OFF, `%` always means "divide by 100", shorthand syntax is a
//! syntax error, and no suggestions are made. Every rewrite Auto performs is
//! shown as its own step in the working.

use crate::error::{CalcError, EvalError};
use crate::mode::Mode;
use crate::parser::{ParseOptions, parse};

/// Mode to suggest after a failure, if switching modes would help.
pub fn suggest_mode(error: &CalcError) -> Option<Mode> {
    match error {
        CalcError::Eval(EvalError::ModeRestricted { required, .. }) => Some(*required),
        _ => None,
    }
}

/// With Auto off, shorthand such as `2x` or `20% of 50` is a syntax error. If Auto would
/// have understood the input, say so instead of leaving the user guessing.
pub fn explain_when_off(input: &str, error: &CalcError) -> Option<String> {
    if matches!(error, CalcError::Eval(EvalError::Domain(_)))
        && ["sqrt", "ln", "log", "root", "^"]
            .iter()
            .any(|f| input.contains(f))
    {
        return Some("This has no real value. With Auto on it is retried with complex numbers (or write it with the imaginary unit i, such as 2i).".to_string());
    }
    if !matches!(error, CalcError::Parse(_)) {
        return None;
    }
    let shorthand = ParseOptions {
        shorthand: true,
        units: true,
    };
    parse(input, shorthand).ok()?;
    Some("Auto is OFF, so shorthand is not interpreted: write products with * and use explicit forms such as convert(...), or turn Auto on with /auto on.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explains_shorthand_only_when_auto_would_understand_it() {
        let error = |input: &str| parse(input, ParseOptions::default()).unwrap_err();
        let shorthand = CalcError::Parse(error("2x + 1"));
        assert!(explain_when_off("2x + 1", &shorthand).is_some());
        let nonsense = CalcError::Parse(error("2 + * 3"));
        assert!(explain_when_off("2 + * 3", &nonsense).is_none());
        assert!(explain_when_off("2x", &CalcError::Eval(EvalError::DivisionByZero)).is_none());
    }

    #[test]
    fn suggests_required_mode_only_for_mode_errors() {
        let restricted = CalcError::Eval(EvalError::ModeRestricted {
            name: "sin".into(),
            required: Mode::Scientific,
            current: Mode::Simple,
        });
        assert_eq!(suggest_mode(&restricted), Some(Mode::Scientific));
        assert_eq!(
            suggest_mode(&CalcError::Eval(EvalError::DivisionByZero)),
            None
        );
    }
}
