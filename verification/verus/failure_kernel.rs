#[path = "../../crates/vb_runtime/src/shard/failure_kernel.rs"]
mod failure_kernel;

use failure_kernel::{FailureBatch, RetryOffer};
use vstd::prelude::*;

verus! {

/// The three batches partition the inputs.
pub fn failure_batch_is_exact(enforced: bool, over_budget: bool, ready: bool) -> (out: (bool, bool))
    ensures
        out.0 <==> !(enforced && over_budget),
        out.1 <==> (!(enforced && over_budget) && ready),
{
    match failure_kernel::failure_batch(enforced, over_budget, ready) {
        FailureBatch::OverBudget => (false, false),
        FailureBatch::WithCheckpoint => (true, true),
        FailureBatch::WithoutCheckpoint => (true, false),
    }
}

/// A waived budget always ends the run, so the fallback has no third outcome.
pub fn waived_budget_always_commits(over_budget: bool, ready: bool) -> (out: bool)
    ensures
        out,
{
    match failure_kernel::failure_batch(false, over_budget, ready) {
        FailureBatch::OverBudget => false,
        FailureBatch::WithCheckpoint | FailureBatch::WithoutCheckpoint => true,
    }
}

/// A checkpoint is offered exactly when a retry could accept it.
pub fn retry_offer_is_exact(admitted: bool, run_attempt: u16, step_failed: bool) -> (out: bool)
    ensures
        out <==> (admitted && run_attempt < u16::MAX && step_failed),
{
    match failure_kernel::retry_offer(admitted, run_attempt, step_failed) {
        RetryOffer::Offered => true,
        RetryOffer::NoAdmission
        | RetryOffer::AttemptsExhausted
        | RetryOffer::StepNotRetryable => false,
    }
}

/// Only an unanswered ask gives its step back, and only one.
pub fn retry_executed_is_exact(executed: u64, asked: bool) -> (out: u64)
    ensures
        out == executed <==> (!asked || executed == 0),
        out != executed <==> out + 1 == executed,
{
    failure_kernel::retry_executed(executed, asked)
}

}
