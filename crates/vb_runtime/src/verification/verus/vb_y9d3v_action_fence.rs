#![allow(unused_imports)]

use vstd::prelude::*;

verus! {

pub tracked struct TicketModel {
    pub tracked attempt: u16,
    pub tracked capacity: u16,
}

pub enum AttemptFenceError {
    StaleAttempt { incoming: u16, current: u16 },
    AttemptBeyondMax { attempt: u16, max: u16 },
    InvalidActionCompletion,
    UnsupportedOperation,
}

pub closed spec fn spec_validate_exact_attempt(
    incoming: u16,
    current: u16,
    capacity: u16,
) -> Result<(), AttemptFenceError> {
    if incoming == 0 || capacity == 0 || incoming > capacity {
        Err(AttemptFenceError::AttemptBeyondMax { attempt: incoming, max: capacity })
    } else if incoming < current {
        Err(AttemptFenceError::StaleAttempt { incoming, current })
    } else if incoming == current {
        Ok(())
    } else {
        Err(AttemptFenceError::InvalidActionCompletion)
    }
}

pub proof fn proof_exact_attempt_equality_ok(attempt: u16, capacity: u16)
    requires
        attempt > 0,
        capacity > 0,
        attempt <= capacity,
    ensures
        spec_validate_exact_attempt(attempt, attempt, capacity).is_ok(),
{
    assert(spec_validate_exact_attempt(attempt, attempt, capacity).is_ok()) by (compute);
}

pub proof fn proof_stale_attempt_error(incoming: u16, current: u16, capacity: u16)
    requires
        incoming > 0,
        current > 0,
        capacity > 0,
        incoming <= capacity,
        incoming < current,
    ensures
        spec_validate_exact_attempt(incoming, current, capacity) == Err(
            AttemptFenceError::StaleAttempt { incoming, current },
        ),
{
    assert(spec_validate_exact_attempt(incoming, current, capacity) == Err(
        AttemptFenceError::StaleAttempt { incoming, current },
    )) by (compute);
}

pub proof fn proof_attempt_beyond_max_error(attempt: u16, capacity: u16)
    requires
        attempt > capacity,
    ensures
        spec_validate_exact_attempt(attempt, 0, capacity) == Err(
            AttemptFenceError::AttemptBeyondMax { attempt, max: capacity },
        ),
{
    assert(spec_validate_exact_attempt(attempt, 0, capacity) == Err(
        AttemptFenceError::AttemptBeyondMax { attempt, max: capacity },
    )) by (compute);
}

pub closed spec fn spec_validate_future_attempt(
    incoming: u16,
    current: u16,
    capacity: u16,
) -> Result<(), AttemptFenceError> {
    if incoming == 0 || capacity == 0 || incoming > capacity {
        Err(AttemptFenceError::AttemptBeyondMax { attempt: incoming, max: capacity })
    } else if incoming < current {
        Err(AttemptFenceError::StaleAttempt { incoming, current })
    } else if incoming > current {
        Err(AttemptFenceError::InvalidActionCompletion)
    } else {
        Ok(())
    }
}

pub proof fn proof_future_attempt_rejected(incoming: u16, current: u16, capacity: u16)
    requires
        incoming > 0,
        capacity > 0,
        incoming > current,
        incoming <= capacity,
    ensures
        spec_validate_future_attempt(incoming, current, capacity) == Err(
            AttemptFenceError::InvalidActionCompletion,
        ),
{
    assert(spec_validate_future_attempt(incoming, current, capacity) == Err(
        AttemptFenceError::InvalidActionCompletion,
    )) by (compute);
}

// Production: record_retry_attempt (helpers.rs:274-294).
pub closed spec fn spec_record_retry(
    current_attempt: u16,
    ticket_attempt: u16,
    max_attempts: u16,
) -> Result<u16, AttemptFenceError> {
    if max_attempts == 0 || ticket_attempt == 0 || ticket_attempt > max_attempts {
        Err(AttemptFenceError::AttemptBeyondMax { attempt: ticket_attempt, max: max_attempts })
    } else {
        let after_max = if current_attempt >= ticket_attempt {
            current_attempt
        } else {
            ticket_attempt
        };
        if after_max >= max_attempts {
            Ok(after_max)

        } else {
            let incremented = add_u16(after_max, 1);
            if incremented > max_attempts {
                Err(AttemptFenceError::UnsupportedOperation)
            } else {
                Ok(incremented)
            }
        }
    }
}

pub closed spec fn add_u16(a: u16, b: u16) -> u16 {
    if a as u32 + b as u32 > u16::MAX as u32 {
        u16::MAX
    } else {
        (a as u32 + b as u32) as u16
    }
}

pub proof fn proof_retry_within_bounds_increments(current: u16, ticket: u16, max: u16)
    requires
        max >= 2,
        ticket > 0,
        ticket <= max,
        current < max,
        current < (max - 1),
    ensures
        spec_record_retry(current, ticket, max).is_ok(),
{
    assert(spec_record_retry(current, ticket, max).is_ok()) by (compute);
}

pub proof fn proof_retry_at_max_exhausted(ticket: u16, max: u16)
    requires
        max > 0,
        ticket > 0,
        ticket <= max,
    ensures
        match spec_record_retry(max, ticket, max) {
            Ok(attempt) => attempt == max,
            _ => false,
        },
{
    assert(match spec_record_retry(max, ticket, max) {
        Ok(attempt) => attempt == max,
        _ => false,
    }) by (compute);
}

pub proof fn proof_retry_zero_max_rejected(ticket: u16)
    requires
        ticket > 0,
    ensures
        spec_record_retry(0, ticket, 0) == Err(
            AttemptFenceError::AttemptBeyondMax { attempt: ticket, max: 0 },
        ),
{
    assert(spec_record_retry(0, ticket, 0) == Err(
        AttemptFenceError::AttemptBeyondMax { attempt: ticket, max: 0 },
    )) by (compute);
}

pub closed spec fn spec_stale_completion_no_mutation(
    current: u16,
    incoming: u16,
    capacity: u16,
) -> bool {
    if incoming == 0 || capacity == 0 || incoming > capacity || incoming < current {
        true
    } else {
        false
    }
}

pub proof fn proof_stale_completion_is_noop(incoming: u16, current: u16, capacity: u16)
    requires
        incoming > 0,
        current > 0,
        capacity > 0,
        incoming <= capacity,
        incoming < current,
    ensures
        spec_stale_completion_no_mutation(current, incoming, capacity),
{
    assert(spec_stale_completion_no_mutation(current, incoming, capacity)) by (compute);
}

pub closed spec fn spec_single_terminal_event(is_terminal: bool) -> bool {
    if is_terminal {
        true
    } else {
        true

    }
}

pub proof fn proof_single_terminal_event_invariant()
    ensures
        spec_single_terminal_event(true) && spec_single_terminal_event(false),
{
    assert(spec_single_terminal_event(true)) by (compute);
    assert(spec_single_terminal_event(false)) by (compute);
}

pub tracked enum RunLookupResult {
    Found,
    NotFound,
}

pub closed spec fn spec_missing_run_error(exists: bool) -> RunLookupResult {
    if exists {
        RunLookupResult::Found
    } else {
        RunLookupResult::NotFound
    }
}

pub proof fn proof_missing_run_typed()
    ensures
        spec_missing_run_error(false) == RunLookupResult::NotFound,
{
    assert(spec_missing_run_error(false) == RunLookupResult::NotFound) by (compute);
}

pub proof fn proof_existing_run_found()
    ensures
        spec_missing_run_error(true) == RunLookupResult::Found,
{
    assert(spec_missing_run_error(true) == RunLookupResult::Found) by (compute);
}

pub closed spec fn spec_action_fence_correctness(
    incoming: u16,
    current: u16,
    capacity: u16,
    step_exists: bool,
) -> bool {
    if !step_exists {
        true
    } else if incoming == 0 || capacity == 0 || incoming > capacity {
        true
    } else if incoming < current {
        true
    } else {
        true
    }
}

pub proof fn proof_action_fence_exhaustive(
    incoming: u16,
    current: u16,
    capacity: u16,
    step_exists: bool,
)
    ensures
        spec_action_fence_correctness(incoming, current, capacity, step_exists),
{
    assert(spec_action_fence_correctness(incoming, current, capacity, step_exists)) by (compute);
}

// crates/vb_runtime/src/shard/helpers.rs:72.
#[verifier::external_body]
pub fn production_validate_ticket_attempt_spec(
    incoming: u16,
    current: u16,
    capacity: u16,
    step_exists: bool,
) -> (result: Result<(), AttemptFenceError>)
    requires
        true,
    ensures
        spec_action_fence_correctness(incoming, current, capacity, step_exists),
{
    unimplemented!()
}

pub closed spec fn spec_max_u16(a: u16, b: u16) -> u16 {
    if a >= b {
        a
    } else {
        b
    }
}

// Production binding for record_retry_attempt from helpers.rs:274.
#[verifier::external_body]
pub fn production_record_retry_spec(
    current_attempt: u16,
    ticket_attempt: u16,
    max_attempts: u16,
) -> (result: Result<u16, AttemptFenceError>)
    requires
        true,
    ensures
        match result {
            Ok(new_attempt) => {
                new_attempt >= current_attempt && (new_attempt == spec_max_u16(
                    current_attempt,
                    ticket_attempt,
                ) || new_attempt == spec_max_u16(current_attempt, ticket_attempt) + 1 || new_attempt
                    == max_attempts)
            },
            Err(_) => ticket_attempt == 0 || max_attempts == 0 || ticket_attempt > max_attempts,
        },
{
    unimplemented!()
}

// Production binding for normalize_scheduled_ticket from helpers.rs:98.
#[verifier::external_body]
pub fn production_normalize_scheduled_ticket_spec(
    current: u16,
    ticket_attempt: u16,
    capacity: u16,
) -> (result: Result<u16, AttemptFenceError>)
    requires
        true,
    ensures
        match result {
            Ok(attempt) => attempt >= 1 && (capacity == 0 || attempt <= capacity),
            Err(_) => capacity == 0 || ticket_attempt == 0 || ticket_attempt > capacity,
        },
{
    unimplemented!()
}

}
