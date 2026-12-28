#[path = "../../crates/vb_core/src/root_bundle/bundle_limits.rs"]
mod bundle_limits;

use vstd::prelude::*;

verus! {

pub fn restore(saved: u64, declared: u64, total: u64) -> (ok: bool)
    ensures ok ==> total <= saved && saved > 0,
{
    bundle_limits::bound_to(saved, declared) && bundle_limits::admits(total, declared)
}

// Revalidating with a second workflow can tighten, never loosen, a blob bound.
pub fn revalidate(first: u64, second: u64, hard: u64, length: u64) -> (ok: bool)
    ensures ok == (length <= first && length <= second && length <= hard),
{
    let initial = bundle_limits::blob_cap(first, hard);
    bundle_limits::admits(length, bundle_limits::blob_cap(second, initial))
}

// With ordered offsets each live index selects exactly one nonempty range.
pub fn partition(i: usize, lists: usize, objects: usize, blobs: usize, total: usize) -> (tag: u8)
    requires lists <= objects <= blobs <= total,
    ensures (tag == 0) == (i < lists), (tag == 1) == (lists <= i < objects),
        (tag == 2) == (objects <= i < blobs), (tag == 3) == (blobs <= i < total),
        (tag == 4) == (total <= i),
{
    let a = bundle_limits::before(i, lists);
    let b = bundle_limits::before(i, objects);
    let c = bundle_limits::before(i, blobs);
    let d = bundle_limits::before(i, total);
    (if a { 0u8 } else { 1u8 }) + (if b { 0u8 } else { 1u8 })
        + (if c { 0u8 } else { 1u8 }) + (if d { 0u8 } else { 1u8 })
}

} // verus!
