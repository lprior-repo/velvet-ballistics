use crate::errors::CoreError;
use crate::frame::RunFrame;
use crate::ids::{SlotIdx, StepIdx};
use crate::value::SlotValue;
use crate::workflow::{CompiledNode, CompiledWorkflow};

use super::super::{ReplayError, engine_to_replay_err};
use super::iter::{preflight_writes, replay_next};
use super::nodes::replay_jump;
use super::types::ReplayAction;

pub(super) fn replay_retry_check(
    run: &mut RunFrame,
    plan: &CompiledWorkflow,
    policy_slot: SlotIdx,
    body: StepIdx,
    exhausted: StepIdx,
) -> Result<ReplayAction, ReplayError> {
    let current_attempt = match run.read_slot(policy_slot) {
        Ok(value) => match *value {
            SlotValue::I64(raw) => u16::try_from(raw).map_err(|_| ReplayError::Internal {
                reason: "retry attempt out of range during replay",
            })?,
            _ => {
                return Err(ReplayError::Internal {
                    reason: "retry policy slot was not number during replay",
                });
            }
        },
        Err(CoreError::SlotUninitialized { .. }) => 0,
        Err(other) => return Err(engine_to_replay_err(other)),
    };
    let max_attempts = plan.resource_contract().max_retry_attempts;
    let target = if current_attempt < max_attempts {
        body
    } else {
        exhausted
    };
    let next_attempt = current_attempt
        .checked_add(1)
        .ok_or(ReplayError::Internal {
            reason: "retry_attempt_overflow during replay",
        })?;
    preflight_writes(run, &[policy_slot], target)?;
    run.write_slot(policy_slot, SlotValue::I64(i64::from(next_attempt)))
        .map_err(engine_to_replay_err)?;
    replay_jump(run, target)
}

pub(super) fn replay_error_handler(
    run: &mut RunFrame,
    body: StepIdx,
) -> Result<ReplayAction, ReplayError> {
    replay_jump(run, body)
}

pub(super) fn replay_ask_resume(
    run: &mut RunFrame,
    node: &CompiledNode,
    answer: SlotIdx,
) -> Result<ReplayAction, ReplayError> {
    let answer_value = *run.read_slot(answer).map_err(engine_to_replay_err)?;
    let answer_taint = run.read_taint(answer).map_err(engine_to_replay_err)?;
    if let Some(output) = node.output.slot() {
        run.write_slot_with_taint(output, answer_value, answer_taint)
            .map_err(engine_to_replay_err)?;
    }
    let target = replay_next(node, "AskResume node missing next step")?;
    replay_jump(run, target)
}
