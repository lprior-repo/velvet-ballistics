use crate::errors::EngineError;

#[must_use]
pub const fn is_ordinary_expression_failure(error: &EngineError) -> bool {
    matches!(
        error,
        EngineError::DivisionByZero
            | EngineError::IntegerOverflow
            | EngineError::NonFiniteNumber
            | EngineError::TypeMismatch { .. }
            | EngineError::ObjectFieldNotFound { .. }
            | EngineError::ListIndexOutOfBounds { .. }
            | EngineError::UnsupportedAccessorTraversal { .. }
    )
}
