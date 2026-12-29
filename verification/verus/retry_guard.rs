#[path = "../../crates/vb_runtime/src/run_checkpoint/retry_guard.rs"]
mod retry_guard;

use retry_guard::Position;
use vstd::prelude::*;

verus! {

/// With the caller's slice lookup fact, passing the guard means the retry
/// attempt can be indexed at the program counter without truncation.
fn attempt_at_pc(pending: bool, pc: u16, retry: u16, attempts: usize, states: usize)
    -> (out: Position)
    requires pending ==> retry < states,
    ensures out is CheckAdmission ==> pc < attempts,
{
    retry_guard::position(pending, pc, retry, attempts, states)
}

}
