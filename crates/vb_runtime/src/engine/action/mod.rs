#![forbid(unsafe_code)]

use crate::action::dispatch_guard;
use vb_core::action::{
    ActionContract, ActionError, ActionTicket, Idempotency, propagate_action_taint,
};
use vb_core::capability::CapabilitySet;
use vb_core::engine::EngineError;
use vb_core::errors::CoreError;
use vb_core::frame::RunFrame;
use vb_core::ids::{ActionId, RunId, SeqNo, SlotIdx, StepIdx};
use vb_core::value::Taint;

use crate::admission::check_capability;
use crate::engine::types::{RetryPolicy, RuntimeEngineError, RuntimeEngineResult, RuntimeSignal};

#[allow(clippy::too_many_arguments)]
pub fn execute_do(
    run: &RunFrame,
    step: StepIdx,
    action: ActionId,
    input: SlotIdx,
    seq: SeqNo,
    _contract: &ActionContract,
    registry_contracts: &[ActionContract],
    granted: &CapabilitySet,
    retry_policy: RetryPolicy,
    state_run_attempt: u16,
) -> RuntimeEngineResult<RuntimeSignal> {
    validate_action_dispatch(run, step, action, input, registry_contracts, granted)?;
    Ok(RuntimeSignal::AwaitingAction(action_ticket(
        run,
        step,
        action,
        seq,
        retry_policy,
        state_run_attempt,
    )))
}

fn validate_action_dispatch(
    run: &RunFrame,
    step: StepIdx,
    action: ActionId,
    input: SlotIdx,
    registry_contracts: &[ActionContract],
    granted: &CapabilitySet,
) -> RuntimeEngineResult<()> {
    let resolved = resolve_registry_contract(action, registry_contracts)?;
    let input_taint = run.read_taint(input).map_err(RuntimeEngineError::Core)?;
    validate_action_input(step, resolved, input_taint)?;
    validate_action_capabilities(action, resolved, granted)?;
    let output_taint = propagate_action_taint(resolved.idempotency, input_taint);
    validate_output_taint(step, input_taint, output_taint)
}
fn resolve_registry_contract(
    action: ActionId,
    registry_contracts: &[ActionContract],
) -> RuntimeEngineResult<&ActionContract> {
    registry_contracts
        .get(usize::from(action.get()))
        .filter(|contract| dispatch_guard::identity(contract.id.get(), action.get()))
        .ok_or_else(|| ActionError::UnknownAction { action }.into())
}

fn validate_action_input(
    step: StepIdx,
    contract: &ActionContract,
    input_taint: Taint,
) -> RuntimeEngineResult<()> {
    if !dispatch_guard::permits(
        contract.idempotency == Idempotency::DeterministicPure,
        input_taint == Taint::Clean,
    ) {
        return Err(RuntimeEngineError::TaintViolation { step });
    }
    Ok(())
}

fn validate_action_capabilities(
    action: ActionId,
    contract: &ActionContract,
    granted: &CapabilitySet,
) -> RuntimeEngineResult<()> {
    for required in contract.required_capabilities.iter() {
        match check_capability(action, required, granted) {
            Ok(()) => {}
            Err(crate::admission::AdmissionError::CapabilityDenied {
                required: req,
                granted: grant,
                ..
            }) => {
                return Err(RuntimeEngineError::Core(EngineError::CapabilityDenied {
                    action,
                    required: req,
                    granted: grant,
                }));
            }
            Err(_) => {
                return Err(RuntimeEngineError::Core(EngineError::CapabilityDenied {
                    action,
                    required: required.clone(),
                    granted: granted.clone(),
                }));
            }
        }
    }
    Ok(())
}

fn validate_output_taint(
    step: StepIdx,
    input_taint: Taint,
    output_taint: Taint,
) -> RuntimeEngineResult<()> {
    if !dispatch_guard::permits(output_taint == Taint::Clean, input_taint == Taint::Clean) {
        return Err(RuntimeEngineError::TaintViolation { step });
    }
    Ok(())
}

fn action_ticket(
    run: &RunFrame,
    step: StepIdx,
    action: ActionId,
    seq: SeqNo,
    retry_policy: RetryPolicy,
    state_run_attempt: u16,
) -> ActionTicket {
    ActionTicket {
        run: run.run_id(),
        step,
        seq,
        action,
        run_attempt: state_run_attempt,
        attempt: 1,
        idempotency_key: vb_core::action::compute_step_action_key(
            run.run_id(),
            state_run_attempt,
            step,
            seq,
            action,
        ),
        capacity: retry_policy.max_attempts,
        fencing_token: 0,
    }
}

pub fn execute_do_without_contract(
    run: &RunFrame,
    step: StepIdx,
    action: ActionId,
    input: SlotIdx,
    seq: SeqNo,
    granted: &CapabilitySet,
    retry_policy: RetryPolicy,
) -> RuntimeEngineResult<RuntimeSignal> {
    let input_taint = match run.read_taint(input) {
        Ok(t) => t,
        Err(CoreError::SlotUninitialized { .. }) => Taint::Clean,
        Err(e) => return Err(RuntimeEngineError::Core(e)),
    };
    if !dispatch_guard::permits(true, input_taint == Taint::Clean) {
        return Err(RuntimeEngineError::TaintViolation { step });
    }

    let required = vb_core::capability::Capability::new("__contract_required__".into(), action);
    let _ = retry_policy;
    let _ = seq;
    Err(RuntimeEngineError::Core(EngineError::CapabilityDenied {
        action,
        required,
        granted: granted.clone(),
    }))
}

pub fn execute_retry_check(
    current_attempt: u16,
    policy: RetryPolicy,
    body: StepIdx,
    exhausted: StepIdx,
) -> StepIdx {
    if dispatch_guard::another(current_attempt, policy.max_attempts) {
        body
    } else {
        exhausted
    }
}

pub fn compute_idempotency_key(run: RunId, run_attempt: u16, seq: SeqNo, action: ActionId) -> u128 {
    vb_core::action::compute_action_idempotency_key(run, run_attempt, seq, action)
}

pub fn resolve_contract(
    action: ActionId,
    contracts: &[ActionContract],
) -> RuntimeEngineResult<&ActionContract> {
    let index = usize::from(action.get());
    contracts
        .get(index)
        .filter(|c| dispatch_guard::identity(c.id.get(), action.get()))
        .ok_or(ActionError::UnknownAction { action })
        .map_err(RuntimeEngineError::Action)
}

#[cfg(test)]
mod tests;
