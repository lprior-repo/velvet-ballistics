//! Stub. Owned by the `syntax` lane, whose version replaces this file at merge. Every parse is
//! refused here, so nothing can pass by accident.
use crate::{
    ast::{Errors, Expr, Span, Type},
    diag::{Code, Finding, Phase},
};

fn refuse<T>() -> Phase<T> {
    Err(vec![Finding::new(Code::Syntax, Span::default())])
}

/// Parse one written type.
pub fn parse_type(_text: &str) -> Phase<Type> {
    refuse()
}

/// Parse one Flow expression.
pub fn parse_expr(_text: &str) -> Phase<Expr> {
    refuse()
}

/// Parse an error list.
pub fn parse_error_codes(_text: &str) -> Phase<Errors> {
    refuse()
}
