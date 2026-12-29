#[path = "../../crates/vb_runtime/src/runtime/recovery_product/immediate_retry/input_scope.rs"]
mod input_scope;
#[path = "../../crates/vb_core/src/action/retry.rs"]
mod retry;

use input_scope::Remaining;
use vstd::prelude::*;

verus! {

/// Compose the existing one-based retry rule with the recovery policy.
/// The pinned adapter supplies the node, policy and scheduled ticket.
fn remaining_for_ticket(
    delay: u64, action: Option<u16>, failed: u16, capacity: u16, limit: u16, attempt: u16,
) -> (out: Remaining)
    ensures
        (out is Retry) <==> delay == 0 && action == Some(failed)
            && capacity == limit && 1 <= attempt && attempt + 1 <= capacity,
        (out is CapacityMismatch) <==> delay == 0 && action == Some(failed) && capacity != limit,
        (out is None) <==> delay > 0 || action != Some(failed)
            || (capacity == limit && (attempt == 0 || attempt >= limit)),
{
    input_scope::immediate_left(delay, action, failed, capacity, limit,
        retry::can_advance(attempt, limit))
}

}
