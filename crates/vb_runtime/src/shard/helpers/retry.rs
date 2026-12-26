#![forbid(unsafe_code)]

use vb_core::action::ActionTicket;
use vb_core::ids::StepIdx;
use vb_core::value::SlotValue;
use vb_core::workflow::CompiledNodeKind;

use crate::engine::RetryPolicy;
use crate::{RuntimeError, RuntimeResult};

fn validate_retry_attempt(ticket: ActionTicket, policy: RetryPolicy) -> RuntimeResult<()> {
    if !vb_core::action::retry::valid_ticket(ticket.attempt, policy.max_attempts) {
        return Err(RuntimeError::AttemptBeyondMax {
            attempt: ticket.attempt,
            max: policy.max_attempts,
        });
    }
    Ok(())
}

pub fn retry_metadata_exists(state: &crate::shard::types::RunState, step: StepIdx) -> bool {
    let Some(node) = state.workflow.node(step) else {
        return false;
    };
    if node.retry.is_some() {
        return true;
    }
    let Some(next) = node.routing.next.step() else {
        return false;
    };
    matches!(
        state.workflow.node(next).map(|next_node| &next_node.kind),
        Some(CompiledNodeKind::RetryCheck { .. })
    )
}

pub fn retry_policy_after_action(
    state: &crate::shard::types::RunState,
    step: StepIdx,
) -> RuntimeResult<RetryPolicy> {
    let Some(node) = state.workflow.node(step) else {
        return Err(RuntimeError::InvalidActionCompletion);
    };
    if let Some(policy) = node.retry {
        return Ok(RetryPolicy {
            max_attempts: policy.max_attempts,
            base_delay_ms: policy.delay_ms,
            exponential_backoff: false,
        });
    }
    let Some(next) = node.routing.next.step() else {
        return Err(RuntimeError::UnsupportedOperation {
            operation: "retry_metadata_missing",
        });
    };
    Ok(RetryPolicy {
        max_attempts: retry_check_max_attempts(state, next)?,
        base_delay_ms: 0,
        exponential_backoff: false,
    })
}

/// The ticket an action is scheduled with: its attempt and the limit its step allows.
/// An error is a property of the run, such as a retry limit that is no attempt count.
pub(crate) fn scheduled_ticket(
    state: &crate::shard::types::RunState,
    ticket: ActionTicket,
) -> RuntimeResult<ActionTicket> {
    let capacity = match retry_policy_after_action(state, ticket.step) {
        Ok(policy) => policy.max_attempts,
        Err(RuntimeError::UnsupportedOperation {
            operation: "retry_metadata_missing",
        }) => ticket.capacity,
        Err(error) => return Err(error),
    };
    super::normalize_scheduled_ticket(state, ActionTicket { capacity, ..ticket })
}

fn retry_check_max_attempts(
    state: &crate::shard::types::RunState,
    step: StepIdx,
) -> RuntimeResult<u16> {
    let policy_slot = retry_policy_slot(state, step)?;
    let value =
        state
            .frame
            .read_slot(policy_slot)
            .map_err(|_| RuntimeError::UnsupportedOperation {
                operation: "retry_policy_slot_unreadable",
            })?;
    let attempts = retry_policy_attempts(value)?;
    if attempts == 0 {
        return Err(RuntimeError::UnsupportedOperation {
            operation: "retry_policy_attempts_zero",
        });
    }
    Ok(attempts)
}

fn retry_policy_slot(
    state: &crate::shard::types::RunState,
    step: StepIdx,
) -> RuntimeResult<vb_core::ids::SlotIdx> {
    let Some(node) = state.workflow.node(step) else {
        return Err(RuntimeError::InvalidActionCompletion);
    };
    match node.kind {
        CompiledNodeKind::RetryCheck { policy_slot, .. } => Ok(policy_slot),
        _ => Err(RuntimeError::UnsupportedOperation {
            operation: "retry_metadata_missing",
        }),
    }
}

fn retry_policy_attempts(value: &SlotValue) -> RuntimeResult<u16> {
    match value {
        SlotValue::I64(attempts) => {
            u16::try_from(*attempts).map_err(|_| RuntimeError::UnsupportedOperation {
                operation: "retry_policy_attempts_out_of_range",
            })
        }
        _ => Err(RuntimeError::UnsupportedOperation {
            operation: "retry_policy_slot_not_i64",
        }),
    }
}

pub fn record_retry_attempt(
    state: &mut crate::shard::types::RunState,
    ticket: ActionTicket,
    policy: RetryPolicy,
) -> RuntimeResult<bool> {
    validate_retry_attempt(ticket, policy)?;
    let attempt = state
        .action_attempts
        .get_mut(ticket.step.as_usize())
        .ok_or(RuntimeError::InvalidActionCompletion)?;
    let Some(next) =
        vb_core::action::retry::next_attempt(*attempt, ticket.attempt, policy.max_attempts)
    else {
        *attempt = (*attempt).max(ticket.attempt);
        return Ok(false);
    };
    *attempt = next;
    Ok(true)
}
