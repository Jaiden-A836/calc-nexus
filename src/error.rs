//! Error types shared across parsing and evaluation.

use thiserror::Error;

use crate::mode::Mode;

/// A syntax error with the byte offset where it was detected.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{message}")]
pub struct ParseError {
    pub message: String,
    /// Byte offset into the input. `input.len()` means end of input.
    pub offset: usize,
}

impl ParseError {
    pub fn new(message: impl Into<String>, offset: usize) -> Self {
        Self {
            message: message.into(),
            offset,
        }
    }
}

/// A mathematical or capability error raised while evaluating.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EvalError {
    #[error("division by zero")]
    DivisionByZero,
    #[error("0^0 is undefined")]
    ZeroToZero,
    #[error("negative powers of zero are undefined (division by zero)")]
    ZeroToNegative,
    #[error("fractional exponents are not supported yet")]
    FractionalExponent,
    #[error("the value {0} is too large to evaluate exactly")]
    ExponentTooLarge(String),
    #[error("{name} requires {required} mode (current mode: {current})")]
    ModeRestricted {
        name: String,
        required: Mode,
        current: Mode,
    },
    #[error("`{0}` is not implemented yet")]
    NotImplemented(String),
    #[error("unknown name `{0}`")]
    UnknownName(String),
    #[error("{0}")]
    Domain(String),
    #[error("{0}")]
    IncompatibleUnits(String),
    #[error("{0}")]
    Unsupported(String),
    #[error("{0}")]
    Invalid(String),
}

/// Any failure produced while turning user input into a solution.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CalcError {
    #[error(transparent)]
    Parse(#[from] ParseError),
    #[error(transparent)]
    Eval(#[from] EvalError),
}
