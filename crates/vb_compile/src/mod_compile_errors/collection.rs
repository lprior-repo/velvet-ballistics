#![allow(unused_imports)]
use super::*;
use saphyr_parser::Span;
use std::str;
use thiserror::Error;
use vb_core::{ActionId, HasSymbolicCode, SideEffect, SymbolicCode, WorkflowError};

#[derive(Debug, PartialEq, Eq)]
pub struct CompileErrors(pub Vec<CompileError>);

impl From<CompileError> for CompileErrors {
    fn from(error: CompileError) -> Self {
        Self(vec![error])
    }
}

impl CompileErrors {
    #[must_use]
    pub fn first(&self) -> Option<&CompileError> {
        self.0.first()
    }

    #[must_use]
    pub fn as_slice(&self) -> &[CompileError] {
        &self.0
    }

    #[allow(clippy::iter_without_into_iter)]
    pub fn iter(&self) -> std::slice::Iter<'_, CompileError> {
        self.0.iter()
    }

    pub fn diagnostic_codes(&self) -> impl Iterator<Item = SymbolicCode> + '_ {
        self.0.iter().map(CompileError::code)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl std::fmt::Display for CompileErrors {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, error) in self.0.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            write!(f, "[{i}] {error}")?;
        }
        Ok(())
    }
}

impl std::error::Error for CompileErrors {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self.first() {
            Some(error) => Some(error),
            None => None,
        }
    }
}

pub(crate) fn collect(errors: &mut Vec<CompileError>, result: Result<(), CompileError>) {
    if let Err(error) = result {
        errors.push(error);
    }
}
