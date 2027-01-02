//! Strict, located JSON for host contracts.
//!
//! The specification leaves the file format to the implementation. This reader owns that
//! format: closed objects, no defaults, exact `u64` integers, and `E_CONTRACT` at the JSON
//! location of every unknown, missing, repeated or malformed part. Flow types and conditions
//! are retained as located text and parsed only by the syntax lane's adapter.

use std::fmt::Write as _;

use sha2::{Digest as _, Sha256};

use crate::ast::Span;
use crate::diag::{Code, Finding, Phase};

mod json;
mod model;
mod syntax_text;

pub use model::*;

const MAX_BYTES: usize = 1_048_576;

/// Parse exact contract bytes. Every structural and syntax refusal is `E_CONTRACT`.
pub fn parse(bytes: &[u8]) -> Phase<Contract> {
    let digest = digest(bytes);
    if bytes.len() > MAX_BYTES {
        return Err(vec![error(
            Span { line: 1, column: 1 },
            "contract",
            "size",
            "at most 1048576 bytes",
        )]);
    }
    let source = std::str::from_utf8(bytes).map_err(|_| {
        vec![error(
            Span { line: 1, column: 1 },
            "contract",
            "utf8",
            "valid UTF-8",
        )]
    })?;
    if source.starts_with('\u{feff}') {
        return Err(vec![error(
            Span { line: 1, column: 1 },
            "contract",
            "bom",
            "no byte order mark",
        )]);
    }
    let value = json::parse(source).map_err(|finding| vec![finding])?;
    model::decode(value, digest, source).map_err(|finding| vec![finding])
}

/// SHA-256 of the exact contract bytes, including whitespace and any final newline.
#[must_use]
pub fn digest(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    let mut text = String::with_capacity(64);
    for byte in hash {
        // Writing into a String cannot fail; a failed write is not silently ignored.
        if write!(text, "{byte:02x}").is_err() {
            return String::new();
        }
    }
    text
}

pub(crate) fn error(span: Span, field: &str, rule: &str, need: &str) -> Finding {
    let mut finding = Finding::new(Code::Contract, span);
    finding.field = field.to_owned();
    finding.rule = rule.to_owned();
    finding.need = need.to_owned();
    finding
}

pub(crate) fn at(source: &str, offset: usize) -> Span {
    let mut line = 1_u32;
    let mut column = 1_u32;
    for (index, byte) in source.bytes().enumerate() {
        if index >= offset {
            break;
        }
        if byte == b'\n' {
            line = line.saturating_add(1);
            column = 1;
        } else {
            column = column.saturating_add(1);
        }
    }
    Span { line, column }
}
