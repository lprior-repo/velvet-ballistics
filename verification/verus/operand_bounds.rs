#[path = "../../crates/vb_core/src/engine/expr_eval/operand_bounds.rs"]
mod operand_bounds;
use vstd::prelude::*;
verus! {

// Interleave arbitrary attempted pushes and pops. At each prefix the next
// result index, when present, addresses an initialized storage cell.
fn stack(ops: &Vec<bool>, cap: u8, maximum: usize) -> (out: Option<u8>)
    ensures match out {
        None => cap > maximum,
        Some(n) => n <= cap && cap <= maximum,
    },
{
    if !operand_bounds::fits(cap as usize, maximum) { return None; }
    let mut i = 0usize;
    let mut n = 0u8;
    while i < ops.len()
        invariant i <= ops@.len(), n <= cap <= maximum,
        decreases ops.len() - i,
    {
        if ops[i] {
            if operand_bounds::room(n, cap) { n += 1; }
        } else if let Some(k) = operand_bounds::top(n) { n = k; }
        if let Some(k) = operand_bounds::top(n) {
            assert(k < maximum && k + 1 == n);
        } else { assert(n == 0); }
        i += 1;
    }
    Some(n)
}
fn first(keys: &Vec<u32>, key: u32) -> (i: usize)
    ensures i <= keys@.len(),
        forall|k: int| 0 <= k < i ==> #[trigger] keys@[k] != key,
        i < keys@.len() ==> keys@[i as int] == key,
{
    if operand_bounds::empty(keys.len()) { return 0; }
    let mut i = 0usize;
    while i < keys.len()
        invariant i <= keys@.len(), forall|k: int| 0 <= k < i ==> #[trigger] keys@[k] != key,
        decreases keys.len() - i,
    {
        if operand_bounds::same_key(keys[i], key) { return i; }
        i += 1;
    }
    i
}

}
