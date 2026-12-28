#[path = "../../crates/vb_storage/src/admission_layout.rs"]
mod admission_layout;
use vstd::prelude::*;
verus! {
/// Arbitrarily many re-encodings neither invent missing admission evidence
/// nor downgrade a record that was both input-bound and policy-pinned.
fn reencode(input: bool, policy: bool, rounds: usize) -> (last: (bool, bool))
    ensures last == (input, policy),
{
    let mut current = (input, policy);
    let mut n = rounds;
    while n > 0
        invariant current == (input, policy),
        decreases n,
    {
        let kind = admission_layout::layout(current.0,current.1);
        current = admission_layout::fields(kind);
        n -= 1;
    }
    current
}
}
