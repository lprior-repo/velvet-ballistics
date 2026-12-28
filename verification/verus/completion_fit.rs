#[path = "../../crates/vb_runtime/src/shard/helpers/completion_fit.rs"]
mod completion_fit;

use completion_fit::{Fit, Limits};
use vstd::prelude::*;

verus! {

spec fn least(limits: Limits) -> int {
    let small = if limits.absolute <= limits.contract { limits.absolute } else { limits.contract };
    if small <= limits.blob { small as int } else { limits.blob as int }
}

/// Every output of a run, whatever the workers report about them. The stored
/// bytes are the real lengths, and no more than the tightest limit for each.
fn store(outputs: &[(u32, u32)], limits: Limits) -> (out: (u64, u32))
    requires outputs@.len() <= u32::MAX,
    ensures out.1 <= outputs@.len(), out.0 <= out.1 * least(limits),
{
    let mut bytes: u64 = 0;
    let mut stored: u32 = 0;
    let mut i: usize = 0;
    while i < outputs.len()
        invariant
            i <= outputs@.len() <= u32::MAX, stored <= i,
            bytes <= stored * least(limits), 0 <= least(limits) <= u32::MAX,
        decreases outputs@.len() - i,
    {
        let (declared, actual) = outputs[i];
        if let Fit::Fits = completion_fit::judge(declared, actual, limits) {
            assert(actual <= least(limits));
            assert(bytes + actual <= (stored + 1) * least(limits)) by (nonlinear_arith)
                requires bytes <= stored * least(limits), actual <= least(limits);
            assert((stored + 1) * least(limits) <= u64::MAX) by (nonlinear_arith)
                requires stored < u32::MAX, 0 <= least(limits) <= u32::MAX;
            bytes = bytes + actual as u64;
            stored += 1;
        }
        i += 1;
    }
    (bytes, stored)
}

/// A worker cannot pass a long output off as a short one, or the reverse.
fn a_false_length_is_refused(actual: u32, named: u32, limits: Limits) -> (out: bool)
    requires named != actual,
    ensures !out,
{
    matches!(completion_fit::judge(named, actual, limits), Fit::Fits)
}

}
