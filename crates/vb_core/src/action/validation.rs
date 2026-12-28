use super::contract::{ActionContract, Idempotency, IdempotencyViolation};
use super::error::ActionError;
use super::payload::{ActionOutcome, ActionOutputReady};
use crate::frame::RunFrame;
use crate::ids::SlotIdx;
use crate::value::Taint;

#[must_use]
pub const fn propagate_action_taint(idempotency: Idempotency, input_taint: Taint) -> Taint {
    let at_least_once = match idempotency {
        Idempotency::DeterministicPure | Idempotency::IdempotentExternal => false,
        Idempotency::AtLeastOnceExternal => true,
    };
    let secret = matches!(input_taint, Taint::Secret);
    let derived = matches!(input_taint, Taint::DerivedFromSecret);
    if super::action_secrecy::derive(at_least_once, secret, derived) {
        Taint::DerivedFromSecret
    } else {
        input_taint
    }
}

pub fn validate_idempotency_key_ingredients(
    key_slots: &[SlotIdx],
    frame: &RunFrame,
) -> Result<(), IdempotencyViolation> {
    let mut i = 0;
    while i < key_slots.len() {
        let Some(&slot) = key_slots.get(i) else {
            break;
        };
        let slot_taint =
            frame
                .initialized_taint(slot)
                .ok_or(IdempotencyViolation::UnavailableKeySlot(u32::from(
                    slot.get(),
                )))?;
        match slot_taint {
            Taint::Clean => {}
            Taint::Secret | Taint::DerivedFromSecret => {
                return Err(IdempotencyViolation::SecretInKey(u32::from(slot.get())));
            }
            Taint::Random => {
                return Err(IdempotencyViolation::RandomInKey(u32::from(slot.get())));
            }
            Taint::TimeDependent => {
                return Err(IdempotencyViolation::TimeInKey(u32::from(slot.get())));
            }
        }
        i = match i.checked_add(1) {
            Some(next) => next,
            None => break,
        };
    }
    Ok(())
}

pub fn validate_action_outcome(
    contract: &ActionContract,
    outcome: &ActionOutcome,
) -> Result<(), ActionError> {
    match outcome {
        ActionOutcome::Ready(output_ready) => validate_ready_outcome(contract, output_ready),
        ActionOutcome::Suspended(_) => validate_suspended_outcome(),
        ActionOutcome::Failed(failure) => validate_failed_outcome(contract, failure.encoded_len),
    }
}

fn validate_ready_outcome(
    contract: &ActionContract,
    output_ready: &ActionOutputReady,
) -> Result<(), ActionError> {
    check_output_slot_declared(output_ready.output_slot, contract.output_slot_count)?;
    check_output_size_in_bounds(output_ready.encoded_len, contract.max_output_bytes)?;
    Ok(())
}

fn check_output_size_in_bounds(actual_bytes: u32, max_bytes: u32) -> Result<(), ActionError> {
    if !super::action_bounds::payload(actual_bytes, max_bytes) {
        return Err(ActionError::PayloadTooLarge {
            max_bytes,
            actual_bytes,
        });
    }
    Ok(())
}

fn check_output_slot_declared(slot: SlotIdx, max_slots: u16) -> Result<(), ActionError> {
    let slot_raw = slot.get();
    if !super::action_bounds::declared(max_slots) {
        return Err(ActionError::OutputSlotOutOfBounds {
            slot: slot_raw,
            max_slots,
        });
    }
    Ok(())
}

fn validate_suspended_outcome() -> Result<(), ActionError> {
    Err(ActionError::DispatchFailed)
}

fn validate_failed_outcome(contract: &ActionContract, encoded_len: u32) -> Result<(), ActionError> {
    check_output_size_in_bounds(encoded_len, contract.max_output_bytes)?;
    Ok(())
}
