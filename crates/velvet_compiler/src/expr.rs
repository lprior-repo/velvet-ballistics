//! Bounded symbolic inference for pure Velvet expressions.
use crate::{Check, Env, Proof, Ty, need};
use std::collections::BTreeSet;

mod bounds;
mod checker;
mod construct;
mod fold;
mod guards;
mod http;
mod lex;
pub(crate) use http::http_path;
mod ops;
mod parse;
mod render;
#[cfg(test)]
mod tests;
mod tree;

/// A parsed expression. An operator, an intrinsic and a record constructor are all
/// calls: `+`, `len` and `{first,second}`, with the fields of a record in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Int(i64),
    Bool(bool),
    Float(String),
    Unit,
    Null,
    Text(String),
    Path(String),
    List(Vec<Expr>),
    Call(String, Vec<Expr>),
}

impl Expr {
    /// Parse one expression. Parsing proves nothing about its type or its faults.
    ///
    /// # Errors
    /// Refuse malformed or oversized syntax.
    pub fn parse(raw: &str) -> Check<Self> {
        parse::parse(raw)
    }

    /// The field names of a record constructor, in argument order.
    #[must_use]
    pub fn record_fields(call: &str) -> Option<Vec<&str>> {
        let names = call.strip_prefix('{')?.strip_suffix('}')?;
        Some(names.split(',').filter(|name| !name.is_empty()).collect())
    }
}

/// Infer the result and check each intermediate, including lazy operands.
///
/// # Errors
/// Refuse unsupported, ill-typed, unbounded or potentially faulting expressions.
pub fn infer(raw: &str, env: &Env, cap: i64, p: &mut Proof) -> Check<Ty> {
    need(env.len() <= 64 && cap > 0, "E_LIMIT")?;
    for t in env.values() {
        t.fits(i64::MAX)?;
    }
    let tree = parse::parse(raw)?;
    let ty = checker::analyze(&tree, env, cap, p)?;
    p.note("expr", raw)?;
    Ok(ty)
}

/// Return all referenced input paths, including those in conditional arms.
///
/// # Errors
/// Reject malformed syntax.
pub fn reads(raw: &str) -> Check<BTreeSet<String>> {
    let tree = parse::parse(raw)?;
    let mut pending = vec![&tree];
    let mut found = BTreeSet::new();
    while let Some(node) = pending.pop() {
        match node {
            Expr::Path(s)
                if matches!(s.as_str(), "in" | "v")
                    || s.starts_with("in.")
                    || s.starts_with("v.") =>
            {
                found.insert(s.to_owned());
            }
            Expr::List(children) | Expr::Call(_, children) => pending.extend(children),
            _ => {}
        }
    }
    Ok(found)
}

/// Refine direct comparisons at an already type-checked branch.
///
/// # Errors
/// Invalid syntax or missing paths.
pub fn refine(raw: &str, env: &Env, truth: bool) -> Check<Env> {
    let tree = parse::parse(raw)?;
    let mut result = env.clone();
    guards::narrow(&tree, &mut result, truth)?;
    Ok(result)
}

/// Lower pipe syntax to explicit calls.
///
/// # Errors
/// Reject malformed or oversized inputs and outputs.
pub fn expand(raw: &str) -> Check<String> {
    let tree = parse::parse(raw)?;
    if !raw.contains("|>") {
        return Ok(raw.to_owned());
    }
    render::write(&tree)
}

fn path<'a>(name: &str, env: &'a Env) -> Check<&'a Ty> {
    need(!matches!(name, "v" | "c" | "ctx"), "E_BINDING")?;
    if name.starts_with("ctx.") {
        need(
            matches!(
                name,
                "ctx.run.id" | "ctx.step.name" | "ctx.step.retry_count"
            ),
            "E_BINDING",
        )?;
    }
    let mut parts = name.split('.');
    let mut ty = env
        .get(parts.next().ok_or("E_BINDING")?)
        .ok_or("E_BINDING")?;
    for field in parts {
        let Ty::Record(fields) = ty else {
            return Err("E_TYPE");
        };
        ty = fields.get(field).ok_or("E_FIELD")?;
    }
    Ok(ty)
}
