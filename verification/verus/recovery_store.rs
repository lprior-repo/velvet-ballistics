#[path = "../../crates/vb_runtime/src/shard/lifecycle/recovery_store_kernel.rs"]
mod recovery_store_kernel;

use recovery_store_kernel::RestoreDecision;
use vstd::prelude::*;

verus! {

/// A checkpoint-less restore stays absent even during a retry.
pub fn no_checkpoint_stays_absent(is_retry: bool) -> (out: RestoreDecision)
    ensures out == RestoreDecision::NoCheckpoint,
{
    recovery_store_kernel::decide(false, is_retry)
}

/// A retry rejects every supplied checkpoint before validation.
pub fn retry_rejects_checkpoint() -> (out: RestoreDecision)
    ensures out == RestoreDecision::RejectRetry,
{
    recovery_store_kernel::decide(true, true)
}

/// Only a checkpoint for a non-retry may proceed to validation.
pub fn non_retry_checkpoint_restores() -> (out: RestoreDecision)
    ensures out == RestoreDecision::Restore,
{
    recovery_store_kernel::decide(true, false)
}

}
