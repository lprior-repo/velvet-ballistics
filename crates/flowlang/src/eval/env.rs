//! Evaluation environments and lexical scope.
use crate::eval::calls::{Calls, NoCalls};
use crate::ty::Ty;
use crate::value::Value;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Values visible to an expression, including every reserved context name.
#[derive(Clone)]
pub struct Env {
    pub values: BTreeMap<String, Value>,
    pub types: BTreeMap<String, Ty>,
    pub calls: Arc<dyn Calls>,
    pub limit: u64,
}

impl Default for Env {
    fn default() -> Self {
        Self {
            values: BTreeMap::new(),
            types: BTreeMap::new(),
            calls: Arc::new(NoCalls),
            limit: u64::MAX,
        }
    }
}

impl Env {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Construct an environment with explicit dispatcher integration.
    #[must_use]
    pub fn with_calls(mut self, calls: Arc<dyn Calls>) -> Self {
        self.calls = calls;
        self
    }

    /// Set the maximum abstract work. Exceeding it returns `E_WORK`.
    #[must_use]
    pub fn with_limit(mut self, limit: u64) -> Self {
        self.limit = limit;
        self
    }

    /// Bind a reserved name or lexical binding.
    #[must_use]
    pub fn with(mut self, name: impl Into<String>, value: Value) -> Self {
        self.values.insert(name.into(), value);
        self
    }

    pub fn insert(&mut self, name: impl Into<String>, value: Value) {
        self.values.insert(name.into(), value);
    }

    /// Bind a named type argument (`#name` in source).
    #[must_use]
    pub fn with_type(mut self, name: impl Into<String>, ty: Ty) -> Self {
        self.types.insert(name.into(), ty);
        self
    }

    /// Derive a child scope without modifying the parent.
    #[must_use]
    pub fn child(&self, name: &str, value: Value) -> Self {
        let mut child = self.clone();
        child.insert(name, value);
        child
    }
}
