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

} // verus!
