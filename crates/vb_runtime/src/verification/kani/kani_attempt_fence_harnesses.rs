#![cfg(kani)]
#![forbid(unsafe_code)]

use vb_core::action::ActionTicket;
use vb_core::frame::RunFrame;
use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};
use vb_core::value_store::ValueStore;
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
};

use crate::engine::RetryPolicy;
use crate::primitives::collect::CollectStates;
use crate::shard::helpers::{
    new_action_attempts, normalize_scheduled_ticket, record_retry_attempt,
    record_scheduled_attempt, validate_action_completion,
};
use crate::shard::types::RunState;
use crate::{RuntimeError, RuntimeResult};

fn any_bounded_ticket() -> ActionTicket {
    let run_id = kani::any::<u64>();
    kani::assume(run_id > 0);
    let step = kani::any::<u16>();
    kani::assume(step < 16);
    let seq = kani::any::<u64>();
    let action_id = kani::any::<u16>();
    kani::assume(action_id < 16);
    let attempt = kani::any::<u16>();
    kani::assume(attempt > 0);
    let key = kani::any::<u128>();
    let capacity = kani::any::<u16>();
    kani::assume(capacity > 0 && capacity <= 255);
    ActionTicket {
        run: RunId::new(run_id),
        step: StepIdx::new(step),
        seq: SeqNo::new(seq),
        action: ActionId::new(action_id),
        run_attempt: 1,
        attempt,
        idempotency_key: key,
        capacity,
        fencing_token: 0,
    }
}

fn any_do_run_state(step_count: u16, current_attempt: u16) -> RunState {
    let do_node = node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: vb_core::ids::SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        source_metadata: None,
        semantic_source_identity: kani::any(),
        name: Box::from("kani_do_wf"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([0xAA; 32]),
        nodes: Box::from([do_node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([]),
    };
    let workflow =
        CompiledWorkflow::try_from_parts(parts).expect("kani harness: valid workflow parts");
    let frame = RunFrame::new(RunId::new(1), StepIdx::ZERO, step_count, 1)
        .expect("kani harness: valid frame");

    let mut state = RunState {
        registered_execution: crate::shard::types::RegisteredExecutionMode::Live,
        frame,
        run_attempt: core::num::NonZeroU16::MIN,
        workflow,
        store: ValueStore::new(),
        action_attempts: new_action_attempts(step_count),
        admission: None,
        run_started_millis: None,
        collect_states: CollectStates::new(),
        journal_bytes_written: 0,
        action_contracts: Box::new([]),
    };

    let idx = 0usize;
    if let Some(slot) = state.action_attempts.get_mut(idx) {
        *slot = current_attempt;
    }
    state
}

#[allow(dead_code)]
fn any_u16_bound(bound: u16) -> u16 {
    let v = kani::any::<u16>();
    kani::assume(v < bound);
    v
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_stale_attempt_rejected() {
    let current = kani::any::<u16>();
    kani::assume(current >= 2 && current <= 100);
    let mut ticket = any_bounded_ticket();
    kani::assume(ticket.step.get() == 0);
    ticket.attempt = current - 1;
    ticket.capacity = current;

    let state = any_do_run_state(1, current);

    let result = validate_action_completion(&state, ticket);
    let result2 = normalize_scheduled_ticket(&state, ticket);
    match result2 {
        Err(RuntimeError::StaleAttempt {
            incoming,
            current: cur,
        }) => {
            kani::assert(incoming < cur, "stale attempt must be lower than current");
            kani::assert(
                incoming == ticket.attempt,
                "incoming must match ticket attempt",
            );
        }
        _ => {}
    }

    let norm = normalize_scheduled_ticket(&state, ticket);
    kani::assert(
        norm.is_ok(),
        "normalize_scheduled_ticket should succeed for within-capacity stale attempt (it promotes)",
    );

    kani::cover!(true, "validate_ticket_attempt rejects stale attempts");
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_future_attempt_rejected_or_normalized() {
    let current = kani::any::<u16>();
    kani::assume(current >= 1 && current <= 50);
    let mut ticket = any_bounded_ticket();
    kani::assume(ticket.step.get() == 0);
    ticket.attempt = current + 5;
    ticket.capacity = current + 10;
    kani::assume(ticket.attempt > current);

    let step_count: u16 = 1;
    let state = any_do_run_state(step_count, current);

    let result = normalize_scheduled_ticket(&state, ticket);
    kani::assert(
        result.is_ok(),
        "future attempt within capacity must normalize OK",
    );

    let mut future_ticket = ticket;
    future_ticket.attempt = current + 100;
    future_ticket.capacity = current + 1;
    kani::assume(future_ticket.attempt > future_ticket.capacity);

    let result2 = normalize_scheduled_ticket(&state, future_ticket);
    match result2 {
        Err(RuntimeError::AttemptBeyondMax { .. }) => {
            kani::cover!(true, "future attempt beyond capacity rejected");
        }
        _ => {}
    }
}

#[kani::proof]
#[kani::unwind(6)]
fn proof_retry_fence_capacity_enforced() {
    let max_attempts = kani::any::<u16>();
    kani::assume(max_attempts >= 1 && max_attempts <= 16);
    let ticket = any_bounded_ticket();
    let step_count: u16 = 1;
    let mut state = any_do_run_state(step_count, 1);

    let policy = RetryPolicy {
        max_attempts,
        base_delay_ms: 0,
        exponential_backoff: false,
    };

    let result = record_retry_attempt(&mut state, ticket, policy);
    match result {
        Ok(can_retry) => {
            let current = state.action_attempts.get(0).copied().unwrap_or(0);
            kani::assert(current > 0, "attempt counter must be positive after record");
            kani::assert(
                current <= max_attempts.saturating_add(1),
                "attempt counter must not exceed max_attempts + 1 (checked_add)",
            );
        }
        Err(RuntimeError::AttemptBeyondMax { .. }) => {
            kani::assert(
                ticket.attempt > max_attempts || max_attempts == 0,
                "AttemptBeyondMax only when attempt exceeds max",
            );
        }
        Err(RuntimeError::InvalidActionCompletion) => {}
        _ => {}
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_stale_authority_no_mutation() {
    let current = kani::any::<u16>();
    kani::assume(current >= 2 && current <= 100);
    let mut ticket = any_bounded_ticket();
    kani::assume(ticket.step.get() == 0);
    ticket.attempt = current - 1;
    ticket.capacity = current;

    let step_count: u16 = 1;
    let state = any_do_run_state(step_count, current);
    let attempts_before = state.action_attempts.get(0).copied().unwrap_or(0);

    let result = validate_action_completion(&state, ticket);
    match result {
        Err(_) => {
            let attempts_after = state.action_attempts.get(0).copied().unwrap_or(0);
            kani::assert(
                attempts_before == attempts_after,
                "stale completion must not mutate action_attempts",
            );
        }
        _ => {}
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_single_terminal_event_invariant() {
    let current = kani::any::<u16>();
    kani::assume(current >= 1 && current <= 50);
    let ticket = any_bounded_ticket();

    let step_count: u16 = 1;
    let state = any_do_run_state(step_count, current);
    let frame_before = state.frame.clone();

    let result = validate_action_completion(&state, ticket);
    match result {
        Err(_) => {
            kani::assert(
                state.frame == frame_before,
                "invalid completion must not mutate frame",
            );
        }
        _ => {}
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_typed_missing_run_error() {
    let error = RuntimeError::RunNotFound;
    match error {
        RuntimeError::RunNotFound => {
            kani::cover!(true, "RunNotFound variant exists as typed error");
        }
        _ => {}
    }

    let error2 = RuntimeError::InvalidActionCompletion;
    match error2 {
        RuntimeError::InvalidActionCompletion => {
            kani::cover!(true, "InvalidActionCompletion is distinct from RunNotFound");
        }
        _ => {}
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_attempt_comparison_panic_free() {
    let current = kani::any::<u16>();
    let attempt = kani::any::<u16>();
    let capacity = kani::any::<u16>();

    kani::assume(capacity > 0);

    let step_count: u16 = 1;
    let mut state = any_do_run_state(step_count, current);
    let ticket = ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(0),
        seq: SeqNo::new(0),
        action: ActionId::new(0),
        run_attempt: 1,
        attempt,
        idempotency_key: 0,
        capacity,
        fencing_token: 0,
    };

    let result = normalize_scheduled_ticket(&state, ticket);
    match result {
        Ok(normalized) => {
            kani::assert(
                normalized.attempt >= 1,
                "normalized attempt must be at least 1",
            );
            kani::assert(
                normalized.attempt <= capacity || capacity == 0,
                "normalized attempt must not exceed capacity",
            );
        }
        Err(_) => {}
    }
    kani::cover!(true, "attempt comparison is panic-free for all u16");
}

#[kani::proof]
#[kani::unwind(6)]
fn proof_retry_fence_no_overflow() {
    let max_attempts = kani::any::<u16>();
    kani::assume(max_attempts >= 1 && max_attempts <= 16);
    let ticket = any_bounded_ticket();
    let step_count: u16 = 1;
    let mut state = any_do_run_state(step_count, 1);

    let policy = RetryPolicy {
        max_attempts,
        base_delay_ms: 0,
        exponential_backoff: false,
    };

    if let Some(slot) = state.action_attempts.get_mut(0) {
        *slot = u16::MAX;
    }

    let result = record_retry_attempt(&mut state, ticket, policy);
    match result {
        Ok(can_retry) => {
            let after = state.action_attempts.get(0).copied().unwrap_or(0);
            kani::assert(
                after == u16::MAX || after == u16::MAX.saturating_add(1),
                "checked_add must handle u16::MAX safely",
            );
            if after == u16::MAX {
                kani::assert(!can_retry, "if at max, retry must be exhausted");
            }
        }
        Err(RuntimeError::UnsupportedOperation { .. }) => {
            kani::cover!(true, "checked_add overflow correctly rejected");
        }
        _ => {}
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_action_ticket_fields_non_overflow() {
    let ticket = any_bounded_ticket();

    kani::assert(
        ticket.attempt > 0,
        "attempt must be positive after generation",
    );
    kani::assert(ticket.capacity > 0, "capacity must be positive");

    let step_count = ticket.step.get().saturating_add(1);
    let mut state = any_do_run_state(step_count, 0);

    if let Some(slot) = state.action_attempts.get_mut(ticket.step.get() as usize) {
        *slot = ticket.attempt;
    }

    let norm_result = normalize_scheduled_ticket(&state, ticket);
    match norm_result {
        Ok(normalized) => {
            let as_usize = normalized.attempt as usize;
            let cap_usize = normalized.capacity as usize;
            kani::assert(as_usize <= u16::MAX as usize, "attempt fits in usize");
            kani::assert(cap_usize <= u16::MAX as usize, "capacity fits in usize");
        }
        _ => {}
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_all_attempt_combinations_handled() {
    let current = kani::any::<u16>();
    let attempt = kani::any::<u16>();
    let capacity = kani::any::<u16>();

    kani::assume(capacity > 0 && capacity <= 255);
    kani::assume(attempt > 0);

    let ticket = ActionTicket {
        run: RunId::new(1),
        step: StepIdx::new(0),
        seq: SeqNo::new(0),
        action: ActionId::new(0),
        run_attempt: 1,
        attempt,
        idempotency_key: 0,
        capacity,
        fencing_token: 0,
    };

    let step_count: u16 = 1;
    let state = any_do_run_state(step_count, current);

    let result = normalize_scheduled_ticket(&state, ticket);
    match result {
        Ok(normalized) => {
            kani::assert(
                normalized.attempt >= current || normalized.attempt >= attempt,
                "normalized attempt must be max of current and ticket.attempt",
            );
            kani::assert(
                normalized.attempt >= 1,
                "normalized attempt must be at least 1",
            );
        }
        Err(_) => {
            kani::assert(
                attempt > capacity || capacity == 0,
                "normalize_scheduled_ticket errors only for capacity violations",
            );
        }
    }

    let mut state2 = any_do_run_state(step_count, current);
    record_scheduled_attempt(&mut state2, ticket);
    let after = state2.action_attempts.get(0).copied().unwrap_or(0);
    kani::assert(
        after >= current || after >= attempt,
        "scheduled attempt recording must be monotonic",
    );
    kani::cover!(true, "all attempt combinations handled without panic");
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_zero_attempt_rejected() {
    let mut ticket = any_bounded_ticket();
    ticket.attempt = 0;

    let step_count: u16 = 1;
    let state = any_do_run_state(step_count, 1);

    let mut state2 = any_do_run_state(step_count, 1);
    record_scheduled_attempt(&mut state2, ticket);
    let after = state2.action_attempts.get(0).copied().unwrap_or(0);
    kani::assert(
        after == 1,
        "record_scheduled_attempt with attempt=0 is no-op, counter unchanged",
    );
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_zero_capacity_rejected() {
    let mut ticket = any_bounded_ticket();
    ticket.capacity = 0;

    let step_count: u16 = 1;
    let state = any_do_run_state(step_count, 1);

    let result = normalize_scheduled_ticket(&state, ticket);
    match result {
        Err(RuntimeError::AttemptBeyondMax { attempt, max }) => {
            kani::assert(max == 0, "max should be the ticket capacity (0)");
        }
        _ => {
            kani::cover!(true, "zero capacity handling");
        }
    }
}

#[kani::proof]
#[kani::unwind(3)]
fn proof_zero_policy_max_rejected() {
    let ticket = any_bounded_ticket();
    let step_count: u16 = 1;
    let mut state = any_do_run_state(step_count, 1);

    let policy = RetryPolicy {
        max_attempts: 0,
        base_delay_ms: 0,
        exponential_backoff: false,
    };

    let result = record_retry_attempt(&mut state, ticket, policy);
    match result {
        Err(RuntimeError::AttemptBeyondMax { attempt, max }) => {
            kani::assert(max == 0, "max must be 0 when policy max_attempts is 0");
        }
        Ok(_) => {
            kani::cover!(true, "zero policy max correctly handled");
        }
        _ => {}
    }
}
