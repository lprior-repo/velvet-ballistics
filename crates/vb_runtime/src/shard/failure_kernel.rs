#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

/// What a run failure writes to the journal.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, PartialEq, Eq))]
#[derive(Clone, Copy)]
pub(crate) enum FailureBatch {
    /// The enforced journal byte budget has no room; nothing is written.
    OverBudget,
    /// RunFailed and its retry checkpoint, in one batch.
    WithCheckpoint,
    /// RunFailed alone; the withheld checkpoint has a recorded reason.
    WithoutCheckpoint,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == FailureBatch::OverBudget) == (enforced && over_budget),
    (out == FailureBatch::WithCheckpoint) == (!(enforced && over_budget) && checkpoint_ready),
    (out == FailureBatch::WithoutCheckpoint) == (!(enforced && over_budget) && !checkpoint_ready),
))]
pub(crate) const fn failure_batch(
    enforced: bool,
    over_budget: bool,
    checkpoint_ready: bool,
) -> FailureBatch {
    if enforced && over_budget {
        FailureBatch::OverBudget
    } else if checkpoint_ready {
        FailureBatch::WithCheckpoint
    } else {
        FailureBatch::WithoutCheckpoint
    }
}

/// Whether a failed run can be offered to a retry at all.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(Debug, PartialEq, Eq))]
#[derive(Clone, Copy)]
pub(crate) enum RetryOffer {
    Offered,
    NoAdmission,
    AttemptsExhausted,
    StepNotRetryable,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    (out == RetryOffer::NoAdmission) == !admitted,
    (out == RetryOffer::AttemptsExhausted) == (admitted && run_attempt == 0xFFFFu16),
    (out == RetryOffer::StepNotRetryable)
        == (admitted && run_attempt != 0xFFFFu16 && !step_failed),
    (out == RetryOffer::Offered) == (admitted && run_attempt != 0xFFFFu16 && step_failed),
))]
pub(crate) const fn retry_offer(
    admitted: bool,
    run_attempt: u16,
    step_failed: bool,
) -> RetryOffer {
    if !admitted {
        RetryOffer::NoAdmission
    } else if run_attempt == u16::MAX {
        RetryOffer::AttemptsExhausted
    } else if !step_failed {
        RetryOffer::StepNotRetryable
    } else {
        RetryOffer::Offered
    }
}

/// Steps a retry starts from. An ask is charged when it suspends, so the
/// unanswered ask that a retry repeats is taken back.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == (if asked && executed > 0 { (executed - 1) as u64 } else { executed }),
))]
pub(crate) const fn retry_executed(executed: u64, asked: bool) -> u64 {
    if asked && executed > 0 {
        executed.saturating_sub(1)
    } else {
        executed
    }
}

#[cfg(test)]
mod tests {
    use super::{FailureBatch, RetryOffer, failure_batch, retry_executed, retry_offer};

    #[test]
    fn retry_executed_takes_back_only_an_unanswered_ask() {
        assert_eq!(retry_executed(3, true), 2);
        assert_eq!(retry_executed(3, false), 3);
        assert_eq!(retry_executed(0, true), 0);
    }


    #[test]
    fn failure_batch_covers_every_input() {
        use FailureBatch::{OverBudget, WithCheckpoint, WithoutCheckpoint};
        for (enforced, over_budget, ready, expected) in [
            (false, false, false, WithoutCheckpoint),
            (false, false, true, WithCheckpoint),
            (false, true, false, WithoutCheckpoint),
            (false, true, true, WithCheckpoint),
            (true, false, false, WithoutCheckpoint),
            (true, false, true, WithCheckpoint),
            (true, true, false, OverBudget),
            (true, true, true, OverBudget),
        ] {
            assert_eq!(failure_batch(enforced, over_budget, ready), expected);
        }
    }

    #[test]
    fn retry_offer_names_the_first_obstacle() {
        assert_eq!(retry_offer(false, u16::MAX, false), RetryOffer::NoAdmission);
        assert_eq!(
            retry_offer(true, u16::MAX, false),
            RetryOffer::AttemptsExhausted
        );
        assert_eq!(retry_offer(true, 1, false), RetryOffer::StepNotRetryable);
        assert_eq!(retry_offer(true, u16::MAX - 1, true), RetryOffer::Offered);
    }
}
