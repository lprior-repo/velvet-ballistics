#![allow(unused_imports)]
use super::*;
use saphyr_parser::Span;
use std::str;
use thiserror::Error;
use vb_core::{ActionId, SideEffect, WorkflowError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceMark {
    pub index: usize,
    pub end_index: usize,
    pub line: usize,
    pub column: usize,
    pub available: bool,
}

impl SourceMark {
    #[must_use]
    pub(crate) fn from_parser_span(span: Span) -> Self {
        Self {
            index: span.start.index(),
            end_index: span.end.index(),
            line: span.start.line(),
            column: span.start.col(),
            available: true,
        }
    }

    #[must_use]
    pub(crate) const fn unavailable() -> Self {
        Self {
            index: 0,
            end_index: 0,
            line: 0,
            column: 0,
            available: false,
        }
    }
}
pub(crate) fn non_string_key_error() -> CompileError {
    CompileError::NonStringKey {
        mark: SourceMark::unavailable(),
    }
}
