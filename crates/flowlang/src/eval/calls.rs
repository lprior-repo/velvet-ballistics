//! The one-file adapter between expression evaluation and the builtin library.
use crate::ty::Ty;
use crate::value::Value;
use crate::value::scalar::EvalError;
use std::sync::Arc;

/// Builtin dispatch is separate so evaluation tests can supply a deterministic double.
pub trait Calls: Send + Sync {
    fn call(&self, name: &str, args: &[Value], types: &[Ty]) -> Result<Value, EvalError>;
}

/// A cheap-to-clone builtin dispatcher.
#[derive(Clone)]
pub struct SharedCalls(pub Arc<dyn Calls>);

impl Calls for SharedCalls {
    fn call(&self, name: &str, args: &[Value], types: &[Ty]) -> Result<Value, EvalError> {
        self.0.call(name, args, types)
    }
}

/// Refuses every call until the builtin lane supplies its dispatcher.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoCalls;

impl Calls for NoCalls {
    fn call(&self, _name: &str, _args: &[Value], _types: &[Ty]) -> Result<Value, EvalError> {
        Err(EvalError::unknown())
    }
}
