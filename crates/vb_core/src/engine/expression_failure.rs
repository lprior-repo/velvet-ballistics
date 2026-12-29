use crate::errors::EngineError;

mod failure_kind;
use failure_kind::FailureKind;

#[must_use]
pub const fn is_ordinary_expression_failure(error: &EngineError) -> bool {
    let kind = match error {
        EngineError::IntegerOverflow => FailureKind::IntegerOverflow,
        EngineError::DivisionByZero => FailureKind::DivisionByZero,
        EngineError::NonFiniteNumber
        | EngineError::TypeMismatch { .. }
        | EngineError::ObjectFieldNotFound { .. }
        | EngineError::ListIndexOutOfBounds { .. }
        | EngineError::UnsupportedAccessorTraversal { .. } => FailureKind::Operand,
        _ => FailureKind::Fatal,
    };
    failure_kind::ordinary_expression(kind)
}
