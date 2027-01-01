//! Bounded Velvet expression analysis. It performs no workflow actions.
#![forbid(unsafe_code, unused_must_use)]
#![deny(clippy::pedantic)]

mod infer;
mod parse;
pub use infer::Ty;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Expr {
    Int(i64),
    Bool(bool),
    Text(String),
    Path(String),
    List(Vec<Expr>),
    Call(String, Vec<Expr>),
}

/// Parse one pure expression and infer a conservative type under trusted input bounds.
///
/// # Errors
/// Returns a refusal for unsupported syntax, unresolved bindings or unproved bounds.
pub fn check(source: &str, env: &BTreeMap<String, Ty>) -> Result<Ty, &'static str> {
    if source.is_empty() || source.len() > 16_384 || env.len() > 64 {
        return Err("E_SIZE");
    }
    let expr = parse::parse(source)?;
    infer::infer(&expr, env)
}

pub mod affine_wire;
mod contract;
pub mod proof;
pub use contract::check_output;
pub mod dense;
#[cfg(test)]
mod integration;
pub mod review;
pub mod scoring;
