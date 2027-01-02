//! Phase 0 and 1: framing, limits, comments, lexer and loose parser.

mod expr;
mod frame;
mod lexer;
mod program;
mod ty;

use crate::{
    ast::{Comment, Errors, Expr, Program, Type},
    diag::Phase,
};

/// Source text with comments removed and their original locations retained.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub text: String,
    pub comments: Vec<Comment>,
}

/// Validate source bytes and collect comments.
#[must_use]
pub fn frame(bytes: &[u8]) -> Phase<Source> {
    frame::frame_impl(bytes)
}

/// Parse loose Flow source into its syntax tree.
#[must_use]
pub fn parse(source: &Source) -> Phase<Program> {
    program::parse(source)
}

/// Parse one written type.
#[must_use]
pub fn parse_type(text: &str) -> Phase<Type> {
    ty::parse(text)
}

/// Parse one Flow expression.
#[must_use]
pub fn parse_expr(text: &str) -> Phase<Expr> {
    expr::parse(text)
}

/// Parse an error list.
#[must_use]
pub fn parse_error_codes(text: &str) -> Phase<Errors> {
    expr::parse_errors(text)
}

/// Remove whole-line comments, retaining all other source bytes.
#[must_use]
pub fn strip_comments(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        if !line.starts_with("//") {
            output.push_str(line);
        }
    }
    output
}
