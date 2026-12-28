#[path = "../../crates/vb_storage/src/keys/key_guard.rs"]
mod key_guard;

use vstd::prelude::*;

verus! {

/// Any mixture of key families may be validated before staging. Zero is
/// excluded from the whole batch, independently of record order.
fn valid_batch(runs: &[u64]) -> (ok: bool)
    ensures ok == !runs@.contains(0u64),
{
    let mut i = 0usize;
    while i < runs.len()
        invariant
            i <= runs@.len(),
            forall|k: int| 0 <= k < i ==> runs@[k] != 0,
        decreases runs@.len() - i,
    {
        if !key_guard::usable_run(runs[i]) {
            assert(runs@[i as int] == 0);
            return false;
        }
        i += 1;
    }
    true
}

}
