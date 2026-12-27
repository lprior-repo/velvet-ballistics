#![cfg(kani)]
#![forbid(unsafe_code)]

use std::mem::ManuallyDrop;

use vb_core::action::ActionTicket;
use vb_core::frame::RunFrame;
use vb_core::ids::{ActionId, RunId, SeqNo, StepIdx};
use vb_core::value_store::ValueStore;
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
};

use crate::RuntimeError;
use crate::engine::RetryPolicy;
use crate::primitives::collect::CollectStates;
use crate::shard::helpers::{
    new_action_attempts, normalize_scheduled_ticket, record_retry_attempt,
    record_scheduled_attempt, validate_action_completion,
};
use crate::shard::types::RunState;

fn ticket() -> ActionTicket {
    ActionTicket {
        run: RunId::new(1),
        step: StepIdx::ZERO,
        seq: SeqNo::new(kani::any()),
        action: ActionId::new(0),
        run_attempt: 1,
        attempt: kani::any(),
        idempotency_key: kani::any(),
        capacity: kani::any(),
        fencing_token: kani::any(),
    }
}

// The attempt fence reads only the current Do node and the corresponding
// frame and attempt slots. It does not validate the workflow or drive it.
// The two-iteration bound covers the single node, step, slot or attempt
// and an exit guard. The other collections are empty. No RuntimeError
// variant returned by the fence contains a recursive journal error.
// Retain the state and results until proof exit. The claims concern the fence
// and returned fields, excluding unrelated workflow and recursive error drops.
fn running(current_attempt: u16) -> ManuallyDrop<RunState> {
    let step_count = 1;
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
    let workflow = CompiledWorkflow::kani_from_parts_unchecked(parts);
    let Ok(mut frame) = RunFrame::new(RunId::new(1), StepIdx::ZERO, step_count, 1) else {
        panic!("single-step frame");
    };
    assert!(frame.mark_running(StepIdx::ZERO).is_ok());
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

    let Some(slot) = state.action_attempts.first_mut() else {
        panic!("missing attempt")
    };
    *slot = current_attempt;
    ManuallyDrop::new(state)
}

fn check_schedule(current: u16, input: ActionTicket) {
    let state = running(current);
    let result = ManuallyDrop::new(normalize_scheduled_ticket(&state, input));
    let floor = current.max(input.attempt).max(1);
    if floor > input.capacity {
        assert!(
            matches!(&*result, Err(RuntimeError::AttemptBeyondMax { attempt, max }) if *attempt == floor && *max == input.capacity)
        );
    } else {
        assert!(
            matches!(&*result, Ok(normalized) if *normalized == ActionTicket { attempt: floor, ..input })
        );
    }
}

fn check_retry(current: u16, input: ActionTicket, limit: u16) {
    let mut state = running(current);
    let policy = RetryPolicy {
        max_attempts: limit,
        base_delay_ms: kani::any(),
        exponential_backoff: kani::any(),
    };
    let result = ManuallyDrop::new(record_retry_attempt(&mut state, input, policy));
    let Some(&after) = state.action_attempts.first() else {
        panic!("missing attempt")
    };
    if input.attempt == 0 || input.attempt > limit {
        assert!(
            matches!(&*result, Err(RuntimeError::AttemptBeyondMax { attempt, max }) if *attempt == input.attempt && *max == limit)
        );
        assert_eq!(after, current);
    } else {
        let baseline = current.max(input.attempt);
        assert!(matches!(&*result, Ok(retry) if *retry == (baseline < limit)));
        assert_eq!(
            u32::from(after),
            u32::from(baseline) + u32::from(baseline < limit)
        );
    }
}

#[kani::proof]
#[kani::unwind(2)]
fn proof_stale_attempt_rejected() {
    let current: u16 = kani::any();
    let input = ticket();
    if input.attempt != 0 && input.attempt <= input.capacity && input.attempt < current {
        assert!(
            matches!(&*ManuallyDrop::new(validate_action_completion(&running(current),input)), Err(RuntimeError::StaleAttempt{incoming, current: recorded}) if *incoming == input.attempt && *recorded == current)
        );
    }
}

#[kani::proof]
#[kani::unwind(2)]
fn proof_future_attempt_rejected_or_normalized() {
    let current = kani::any();
    let input = ticket();
    if input.attempt > current {
        check_schedule(current, input);
        assert!(ManuallyDrop::new(validate_action_completion(&running(current), input)).is_err());
    }
}

#[kani::proof]
#[kani::unwind(2)]
fn proof_retry_fence_capacity_enforced() {
    check_retry(kani::any(), ticket(), kani::any());
}

#[kani::proof]
#[kani::unwind(2)]
fn proof_stale_authority_no_mutation() {
    let current: u16 = kani::any();
    let state = running(current);
    let input = ActionTicket {
        run_attempt: kani::any(),
        ..ticket()
    };
    if input.run_attempt != 1 {
        assert!(
            matches!(&*ManuallyDrop::new(validate_action_completion(&state, input)), Err(RuntimeError::StaleAttempt{incoming, current: 1}) if *incoming == input.run_attempt)
        );
        assert_eq!(state.action_attempts.first(), Some(&current));
    }
}

#[kani::proof]
#[kani::unwind(2)]
fn proof_single_terminal_event_invariant() {
    let current = kani::any();
    let state = running(current);
    let before = state.frame.clone();
    let input = ActionTicket {
        action: ActionId::new(kani::any()),
        step: StepIdx::new(kani::any()),
        ..ticket()
    };
    assert_eq!(
        ManuallyDrop::new(validate_action_completion(&state, input)).is_ok(),
        input.step == StepIdx::ZERO
            && input.action == ActionId::new(0)
            && current != 0
            && input.attempt == current
            && current <= input.capacity
    );
    assert!(state.frame == before);
}

#[kani::proof]
fn proof_typed_missing_run_error() {
    let missing = crate::shard::ResumeError::RunIdNotFound {
        run_id: RunId::new(kani::any()),
    };
    assert!(matches!(
        RuntimeError::from(missing),
        RuntimeError::RunNotFound
    ));
}

#[kani::proof]
#[kani::unwind(2)]
fn proof_attempt_comparison_panic_free() {
    check_schedule(kani::any(), ticket());
}

#[kani::proof]
#[kani::unwind(2)]
fn proof_retry_fence_no_overflow() {
    check_retry(kani::any(), ticket(), u16::MAX);
}

#[kani::proof]
#[kani::unwind(2)]
fn proof_action_ticket_fields_non_overflow() {
    let input = ActionTicket {
        step: StepIdx::new(kani::any()),
        ..ticket()
    };
    let state = running(kani::any());
    if input.step != StepIdx::ZERO {
        assert!(matches!(
            &*ManuallyDrop::new(normalize_scheduled_ticket(&state, input)),
            Err(RuntimeError::InvalidActionCompletion)
        ));
    } else {
        check_schedule(0, input);
    }
}

#[kani::proof]
#[kani::unwind(2)]
fn proof_all_attempt_combinations_handled() {
    let current = kani::any();
    let input = ticket();
    let mut state = running(current);
    record_scheduled_attempt(&mut state, input);
    assert_eq!(
        state.action_attempts.first(),
        Some(&current.max(input.attempt))
    );
    check_schedule(current, input);
}

#[kani::proof]
#[kani::unwind(2)]
fn proof_zero_attempt_rejected() {
    let current = kani::any();
    let mut state = running(current);
    let input = ActionTicket {
        attempt: 0,
        ..ticket()
    };
    record_scheduled_attempt(&mut state, input);
    assert_eq!(state.action_attempts.first(), Some(&current));
    assert!(matches!(
        &*ManuallyDrop::new(validate_action_completion(&state, input)),
        Err(RuntimeError::AttemptBeyondMax { attempt: 0, .. })
    ));
}

#[kani::proof]
#[kani::unwind(2)]
fn proof_zero_capacity_rejected() {
    check_schedule(
        kani::any(),
        ActionTicket {
            capacity: 0,
            ..ticket()
        },
    );
}

#[kani::proof]
#[kani::unwind(2)]
fn proof_zero_policy_max_rejected() {
    check_retry(kani::any(), ticket(), 0);
}
