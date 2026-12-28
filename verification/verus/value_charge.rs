#[path = "../../crates/vb_core/src/value_store/charge.rs"]
mod charge;

use vstd::prelude::*;

verus! {

pub open spec fn cost(entry: nat, count: nat, unit: nat) -> nat {
    entry + count * unit
}

// The bytes really held by the first `n` accepted entries of a store.
pub open spec fn held(counts: Seq<u64>, entry: nat, unit: nat, n: int) -> nat
    decreases n,
{
    if n <= 0 { 0 } else { held(counts, entry, unit, n - 1) + cost(entry, counts[n - 1] as nat, unit) }
}

// A store that asks before every insert and stops at the first refusal never
// holds more than its limit, whatever sizes the run asks for. The recorded
// total is the exact sum, so a checkpoint of the store measures the same.
pub fn fill(counts: &Vec<u64>, entry: u64, unit: u64, limit: u64) -> (out: (u64, usize))
    requires limit < u64::MAX,
    ensures
        out.0 <= limit,
        out.1 <= counts.len(),
        out.0 == held(counts@, entry as nat, unit as nat, out.1 as int),
        out.1 < counts.len() ==> out.0 + cost(entry as nat, counts@[out.1 as int] as nat, unit as nat) > limit,
{
    let mut used = 0u64;
    let mut index = 0usize;
    while index < counts.len()
        invariant
            index <= counts.len(),
            limit < u64::MAX,
            used <= limit,
            used == held(counts@, entry as nat, unit as nat, index as int),
        decreases counts.len() - index,
    {
        let bytes = charge::entry_bytes(entry, counts[index], unit);
        match charge::within(used, bytes, limit) {
            Some(total) => { used = total; index += 1; },
            None => { return (used, index); },
        }
    }
    (used, index)
}

// A chain of containers, each holding the last one, stops at the limit.
pub fn nest(wanted: u32, limit: u32) -> (out: u32)
    ensures out == if wanted <= limit { wanted } else { limit },
{
    let mut height = 0u32;
    while height < wanted
        invariant height <= wanted, height <= limit,
        decreases wanted - height,
    {
        match charge::height_over(height, limit) {
            Some(next) => { height = next; },
            None => { return height; },
        }
    }
    height
}

}
