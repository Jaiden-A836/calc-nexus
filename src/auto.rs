//! The `Auto` setting.
//!
//! Auto is a small, closed set of deterministic conveniences. It never changes
//! how an expression is calculated, only how ambiguous input is read:
//!
//! 1. shorthand syntax: `20% of 50` and implicit multiplication `2(3 + 4)`
//!    (enabled in the parser via `ParseOptions::shorthand`);
//! 2. relative percentages: `200 + 10%` means `200 + (10% of 200)`;
//! 3. mode suggestions when input needs a higher mode.
//!
//! With Auto OFF, `%` always means "divide by 100", shorthand syntax is a
//! syntax error, and no suggestions are made. Every rewrite Auto performs is
//! shown as its own step in the working.

use crate::error::{CalcError, EvalError};
use crate::mode::Mode;

/// Mode to suggest after a failure, if switching modes would help.
pub fn suggest_mode(error: &CalcError) -> Option<Mode> {
    match error {
        CalcError::Eval(EvalError::ModeRestricted { required, .. }) => Some(*required),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
