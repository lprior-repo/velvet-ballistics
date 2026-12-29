#[path = "../../crates/vb_runtime/src/recovery/full/pending/pending_authority.rs"]
mod pending_authority;
#[path = "../../crates/vb_core/src/action/retry.rs"]
mod retry;

use vstd::prelude::*;

verus! {
fn restore(expected: u64, row: u64, ticket: u64, run_attempt: u16,
           attempt: u16, capacity: u16) -> (out: bool)
    ensures
        out == (expected == row && expected == ticket && run_attempt > 0
            && capacity > 0 && 0 < attempt <= capacity),
{
    pending_authority::permits(expected, row, ticket, run_attempt, retry::valid_ticket(attempt, capacity))
}

}
