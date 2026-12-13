use super::contract::{ActionContract, Idempotency, IdempotencyViolation, RetrySafety, SideEffect};
use super::error::ActionError;
use super::payload::{ActionOutcome, ActionOutputReady};
use crate::frame::RunFrame;
use crate::ids::SlotIdx;
use crate::value::Taint;

#[must_use]
pub const fn propagate_action_taint(idempotency: Idempotency, input_taint: Taint) -> Taint {
    match idempotency {
        Idempotency::DeterministicPure | Idempotency::IdempotentExternal => join_taint(input_taint),
        Idempotency::AtLeastOnceExternal => match input_taint {
            Taint::Clean => Taint::Clean,
            Taint::Secret | Taint::DerivedFromSecret | Taint::Random | Taint::TimeDependent => {
                Taint::DerivedFromSecret
            }
        },
    }
}

const fn join_taint(input: Taint) -> Taint {
    input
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

pub fn verify_idempotency(
    action: &ActionContract,
    key_slots: &[SlotIdx],
    frame: &RunFrame,
) -> Result<(), IdempotencyViolation> {
    if action.side_effect == SideEffect::None {
        return Ok(());
    }
    match action.retry_safety {
        RetrySafety::Safe => Ok(()),
        RetrySafety::KeyRequired => {
            if key_slots.is_empty() {
                return Err(IdempotencyViolation::MissingKey(action.side_effect));
            }
            validate_idempotency_key_ingredients(key_slots, frame)
        }
        RetrySafety::Unsafe => Err(IdempotencyViolation::MissingKey(action.side_effect)),
    }
}

pub fn validate_action_dispatch(
    _contract: &ActionContract,
    frame: &RunFrame,
    input_slot: SlotIdx,
    output_slot: SlotIdx,
) -> Result<(), ActionError> {
    if frame.read_slot(input_slot).is_err() {
        return Err(ActionError::DispatchFailed);
    }
    if output_slot.as_usize() >= usize::from(frame.slot_count()) {
        return Err(ActionError::DispatchFailed);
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
    if actual_bytes > max_bytes {
        return Err(ActionError::PayloadTooLarge {
            max_bytes,
            actual_bytes,
        });
    }
    Ok(())
}

fn check_output_slot_declared(slot: SlotIdx, max_slots: u16) -> Result<(), ActionError> {
    let slot_raw = slot.get();
    if max_slots == 0 {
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
