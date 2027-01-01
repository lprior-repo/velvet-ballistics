//! Bounded, pure plan operators. Each accepted rule emits its type, local
//! reservation, dependency references and proof obligations in source order.

use crate::{Check, Cost, Env, Proof, Ty, expr, need};
use std::collections::BTreeMap;

mod laws;
mod levels;
mod progress;
#[cfg(test)]
mod reference;
mod stream;
#[cfg(test)]
mod tests;
mod walk;

const U32: i64 = 4_294_967_295;

#[derive(Default, Clone, Debug)]
pub struct Meta {
    pub compacted: bool,
    stream: Option<Window>,
}

#[derive(Clone, Copy, Debug)]
struct Window {
    slots: i64,
    shards: i64,
}

type Stage = (Ty, Cost, Meta);
type Output = (Ty, Cost, Meta, Vec<String>);

struct Context<'a> {
    types: &'a Env,
    tags: &'a BTreeMap<String, Meta>,
    proof: &'a mut Proof,
    cap: i64,
    deps: Vec<String>,
}

impl<'a> Context<'a> {
    fn input(&mut self, id: &str) -> Check<&'a Ty> {
        let ty = self.types.get(id).ok_or("E_REFERENCE")?;
        need(self.deps.len() < 2, "E_ARITY")?;
        ty.fits(self.cap)?;
        self.deps.push(id.to_owned());
        Ok(ty)
    }

    fn expression(&mut self, raw: &str, name: &str, item: &Ty) -> Check<Ty> {
        let env = Env::from([(name.to_owned(), item.clone())]);
        expr::infer(raw, &env, self.cap, self.proof)
    }
}

/// Generate and check local obligations. The caller validates the enclosing
/// graph, accumulates the output storage and discards evidence on failure.
///
/// # Errors
/// Rejects unsupported syntax, missing inputs, invalid bounds or failed proofs.
pub fn apply(
    op: &str,
    args: &[&str],
    values: &Env,
    meta: &BTreeMap<String, Meta>,
    cap: i64,
    p: &mut Proof,
) -> Check<Output> {
    let mut ctx = Context {
        types: values,
        tags: meta,
        proof: p,
        cap,
        deps: Vec::new(),
    };
    let (ty, cost, tag) = match op {
        "traverse" | "fixpoint" => walk::apply(&mut ctx, op, args)?,
        "levels" | "supervise" => levels::apply(&mut ctx, op, args)?,
        _ => stream::apply(&mut ctx, op, args)?,
    };
    ty.fits(cap)?;
    need(
        cost.work > 0 && cost.lanes > 0 && cost.space >= 0 && cost.sends == 0,
        "E_COST",
    )?;
    need(!ctx.deps.is_empty(), "E_DEPENDENCY")?;
    Ok((ty, cost, tag, ctx.deps))
}

fn sum(values: &[i64]) -> Check<i64> {
    values
        .iter()
        .try_fold(0_i64, |total, &v| total.checked_add(v).ok_or("E_OVERFLOW"))
}

fn mul(a: i64, b: i64) -> Check<i64> {
    a.checked_mul(b).ok_or("E_OVERFLOW")
}

fn neg(n: i64) -> Check<i64> {
    n.checked_neg().ok_or("E_OVERFLOW")
}

fn ceil(n: i64, d: i64) -> Check<i64> {
    need(n >= 0 && d >= 1, "E_QUOTIENT")?;
    sum(&[n, d, -1])?.checked_div(d).ok_or("E_OVERFLOW")
}

fn list(lo: i64, hi: i64, item: Ty) -> Check<Ty> {
    need(0 <= lo && lo <= hi && hi <= U32, "E_LENGTH")?;
    Ok(Ty::List(lo, hi, Box::new(item)))
}

fn charge(work: i64, lanes: i64, space: i64) -> Cost {
    Cost {
        work,
        lanes,
        space,
        sends: 0,
    }
}

#[cfg(test)]
fn same<T: PartialEq<U>, U>(actual: T, expected: U) -> Check<()> {
    need(actual == expected, "E_MISMATCH")
}
