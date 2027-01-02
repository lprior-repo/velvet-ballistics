use crate::{ast::Program, diag::Phase};

use super::{
    Source,
    lexer::{add, syntax},
};

/// Temporary parser boundary retained while the complete program parser is implemented.
pub(crate) fn parse(source: &Source) -> Phase<Program> {
    let span = source
        .comments
        .first()
        .map_or(crate::ast::Span { line: 1, column: 1 }, |comment| {
            crate::ast::Span {
                line: comment.line,
                column: 1,
            }
        });
    let mut findings = Vec::new();
    add(
        &mut findings,
        syntax(span, "program parser is not implemented"),
    );
    Err(findings)
}
