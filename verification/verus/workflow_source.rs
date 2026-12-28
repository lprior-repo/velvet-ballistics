#[path = "../../crates/vb_core/src/workflow/source_policy.rs"]
mod source_policy;
use vstd::prelude::*;

verus! {
pub fn ordered_names(first: u32, rest: &[u32]) -> (ok: bool)
    ensures ok ==> forall|k: int| 0 <= k < rest.len() ==> first + k < rest@[k],
{
    let mut i = 0usize;
    let mut prior = first;
    while i < rest.len()
        invariant i <= rest.len(), first + i <= prior,
            forall|k: int| 0 <= k < i ==> first + k < rest@[k],
        decreases rest.len() - i,
    {
        if !source_policy::ordered(prior, rest[i]) { return false; }
        prior = rest[i];
        i += 1;
    }
    true
}

pub fn table_capacity(names: usize, symbols: usize, hard: usize) -> (ok: bool)
    ensures ok ==> names <= hard,
{
    source_policy::accommodates(names, symbols) && source_policy::accommodates(symbols, hard)
}

pub fn one_declaration(a: u32, b: u32, table: u32) -> (ok: bool)
    ensures ok ==> a == b,
{
    source_policy::consistent(a, table) && source_policy::consistent(b, table)
}
} // verus!
