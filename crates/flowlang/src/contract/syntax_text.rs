//! The only boundary between JSON contract text and the Flow syntax lane.

use crate::ast::{Expr, Span, Type};
use crate::diag::Finding;

use super::json::Json;
use super::{error, model::Text};

fn located_text(value: Json, path: &str) -> Result<(String, Span), Finding> {
    match value {
        Json::Text(span, text) => Ok((text, span)),
        other => Err(error(other.span(), path, "type", "a Flow source string")),
    }
}

fn convert(findings: Vec<Finding>, span: Span, path: &str, kind: &str) -> Finding {
    let _ = findings; // Syntax details remain available at the syntax lane; contract location is authoritative here.
    error(span, path, "syntax", kind)
}

pub(crate) fn type_text(value: Json, path: &str) -> Result<Text<Type>, Finding> {
    let (text, span) = located_text(value, path)?;
    let node = crate::syntax::parse_type(&text)
        .map_err(|findings| convert(findings, span, path, "a valid Flow type"))?;
    Ok(Text::new(text, span, node))
}

pub(crate) fn expr_from_text(text: &str, span: Span, path: &str) -> Result<Expr, Finding> {
    crate::syntax::parse_expr(text)
        .map_err(|findings| convert(findings, span, path, "a valid Flow expression"))
}
