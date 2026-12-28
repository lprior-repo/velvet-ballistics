#[path = "../../crates/vb_runtime/src/shard/generation_range.rs"]
mod generation_range;

use vstd::arithmetic::div_mod::*;
use vstd::arithmetic::mul::*;
use vstd::prelude::*;

verus! {

/// Every shard gets a range that is not empty, and no two shards of the same
/// runtime can issue the same generation.
fn two_shards(low: u64, high: u64, count: u64) -> (out: ((u64, u64), (u64, u64)))
    requires low < high < count,
    ensures
        out.0.0 < out.0.1 <= out.1.0 < out.1.1,
{
    proof {
        let width = u64::MAX as int / count as int;
        lemma_div_non_zero(u64::MAX as int, count as int);
        lemma_fundamental_div_mod(u64::MAX as int, count as int);
        lemma_mul_inequality(high + 1, count as int, width);
        lemma_mul_inequality(low + 1, high as int, width);
        lemma_mul_is_distributive_add_other_way(width, low as int, 1);
        lemma_mul_is_distributive_add_other_way(width, high as int, 1);
        lemma_mul_is_commutative(count as int, width);
    }
    match (generation_range::of_shard(low, count), generation_range::of_shard(high, count)) {
        (Some(a), Some(b)) => (a, b),
        _ => {
            assert(false);
            ((0, 0), (0, 0))
        },
    }
}

}
