#![forbid(unsafe_code)]

use vb_core::errors::{CoreError, EngineError};
use vb_core::frame::RunFrame;
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::value::{SlotValue, Taint};

use crate::engine::action::execute_retry_check;
use crate::engine::execute::handlers::read_attempt_from_slot;
use crate::engine::types::{RetryPolicy, RuntimeEngineError, RuntimeEngineResult, RuntimeSignal};

pub(super) fn handle_retry_check(
    run: &mut RunFrame,
    policy_slot: SlotIdx,
    body: StepIdx,
    exhausted: StepIdx,
    retry_policy: RetryPolicy,
) -> RuntimeEngineResult<RuntimeSignal> {
    let slot_taint = read_policy_taint(run, policy_slot)?;
    let current_attempt = read_attempt_from_slot(run, policy_slot)?.unwrap_or(0);
    let target = execute_retry_check(current_attempt, retry_policy, body, exhausted);
    let next_attempt = advance_attempt(current_attempt)?;
    run.write_slot_with_taint(
        policy_slot,
        SlotValue::I64(i64::from(next_attempt)),
        slot_taint,
    )
    .map_err(RuntimeEngineError::Core)?;
    run.set_pc(target).map_err(RuntimeEngineError::Core)?;
    run.increment_executed().map_err(RuntimeEngineError::Core)?;
    Ok(RuntimeSignal::Continue)
}

fn read_policy_taint(run: &RunFrame, policy_slot: SlotIdx) -> RuntimeEngineResult<Taint> {
    match run.read_taint(policy_slot) {
        Ok(taint) => Ok(taint),
        Err(CoreError::SlotUninitialized { .. }) => Ok(Taint::Clean),
        Err(error) => Err(RuntimeEngineError::Core(error)),
    }
}

fn advance_attempt(current_attempt: u16) -> RuntimeEngineResult<u16> {
    current_attempt
        .checked_add(1)
        .ok_or(RuntimeEngineError::Core(
            EngineError::InternalInvariantViolation {
                reason: "retry_attempt_overflow".into(),
            },
        ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use vb_core::ids::RunId;

    #[test]
    fn handle_retry_check_preserves_policy_slot_taint() -> proptest::test_runner::TestCaseResult {
        let mut run = RunFrame::new(RunId::new(1), StepIdx::new(0), 3, 2)?;
        let slot = SlotIdx::new(0);
        run.write_slot_with_taint(slot, SlotValue::I64(1), Taint::Secret)?;

        let signal = handle_retry_check(
            &mut run,
            slot,
            StepIdx::new(1),
            StepIdx::new(2),
            RetryPolicy::DEFAULT,
        )?;
        proptest::prop_assert_eq!(signal, RuntimeSignal::Continue);
        proptest::prop_assert_eq!(*run.read_slot(slot)?, SlotValue::I64(2));
        proptest::prop_assert_eq!(run.read_taint(slot)?, Taint::Secret);
        proptest::prop_assert_eq!(run.pc(), StepIdx::new(1));
        Ok(())
    }
}
