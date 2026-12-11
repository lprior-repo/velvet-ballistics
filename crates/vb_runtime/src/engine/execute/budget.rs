#![forbid(unsafe_code)]

//! Retry-budget handlers. Owns the attempt-counter read and the
//! in-handler write-back that advances the retry budget on each
//! `RetryCheck` visit.

use vb_core::errors::{CoreError, EngineError};
use vb_core::frame::RunFrame;
use vb_core::ids::{SlotIdx, StepIdx};
use vb_core::value::{SlotValue, Taint};

use crate::engine::action::execute_retry_check;
use crate::engine::execute::handlers::read_attempt_from_slot;
use crate::engine::types::{RetryPolicy, RuntimeEngineError, RuntimeEngineResult, RuntimeSignal};

/// Handles a `RetryCheck` node. RE-003: an uninitialized policy slot is
/// the first-visit case (attempt = 0) — the counter is advanced via
/// in-handler write-back so subsequent visits can terminate even when
/// the body does not write back. `checked_add` returns a typed overflow
/// error rather than silently saturating.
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
    fn handle_retry_check_preserves_policy_slot_taint() -> RuntimeEngineResult<()> {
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
        assert_eq!(signal, RuntimeSignal::Continue);
        assert_eq!(*run.read_slot(slot)?, SlotValue::I64(2));
        assert_eq!(run.read_taint(slot)?, Taint::Secret);
        assert_eq!(run.pc(), StepIdx::new(1));
        Ok(())
    }
}
