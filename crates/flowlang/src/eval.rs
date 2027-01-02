//! Pure, total evaluation of Flow expressions.
mod calls;
mod env;

pub use calls::{Calls, NoCalls, SharedCalls};
pub use env::Env;

use crate::ast::Expr;
use crate::value::Value;
use crate::value::scalar::EvalError;

/// A value and the abstract work charged to produce it.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub value: Value,
    pub cost: u64,
}

/// Evaluate with the guide's fixed signature, using an unbounded budget.
pub fn eval(expr: &Expr, env: &Env) -> Result<Value, EvalError> {
    evaluate(expr, env).map(|outcome| outcome.value)
}

/// Evaluate and return both the value and its exact cost.
pub fn evaluate(_expr: &Expr, _env: &Env) -> Result<Outcome, EvalError> {
    Err(EvalError::unknown())
}
