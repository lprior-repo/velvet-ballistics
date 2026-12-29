use proptest::prelude::*;
use proptest::strategy::Strategy;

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

fn arb_ticket() -> impl Strategy<Value = ActionTicket> {
    (
        1u64..u64::MAX,
        0u16..64,
        0u64..u64::MAX,
        0u16..16,
        1u16..255,
        1u16..255,
        proptest::prelude::any::<u128>(),
        1u16..255,
    )
        .prop_map(
            |(run, step, seq, action, run_attempt, attempt, key, capacity)| ActionTicket {
                run: RunId::new(run),
                step: StepIdx::new(step),
                seq: SeqNo::new(seq),
                action: ActionId::new(action),
                run_attempt,
                attempt,
                idempotency_key: key,
                capacity,
                fencing_token: 0,
            },
        )
}

fn arb_hostile_ticket() -> impl Strategy<Value = ActionTicket> {
    (
        proptest::prelude::any::<u64>(),
        proptest::prelude::any::<u16>(),
        proptest::prelude::any::<u64>(),
        proptest::prelude::any::<u16>(),
        proptest::prelude::any::<u16>(),
        proptest::prelude::any::<u16>(),
        proptest::prelude::any::<u128>(),
        proptest::prelude::any::<u16>(),
    )
        .prop_map(
            |(run, step, seq, action, run_attempt, attempt, key, capacity)| ActionTicket {
                run: RunId::new(run),
                step: StepIdx::new(step),
                seq: SeqNo::new(seq),
                action: ActionId::new(action),
                run_attempt,
                attempt,
                idempotency_key: key,
                capacity,
                fencing_token: 0,
            },
        )
}

fn make_do_run_state() -> Result<RunState, proptest::test_runner::TestCaseError> {
    let do_node = node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: vb_core::ids::SlotIdx::new(0),
        },
        Some(vb_core::SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let finish = node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: vb_core::SlotIdx::new(1),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("proptest_do_wf"),
        digest: vb_core::ids::WorkflowDigest::from_bytes([0xBB; 32]),
        nodes: Box::from([do_node, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::from([vb_core::CompiledInputSlot {
            slot: vb_core::SlotIdx::new(0),
            kind: vb_core::InputSlotKind::Any,
            constraint: vb_core::CompiledInputConstraint::required(),
        }]),
    };
    let workflow = CompiledWorkflow::try_from_parts(parts)?;
    let step_count = workflow.node_count();
    let frame = RunFrame::new(
        RunId::new(1),
        StepIdx::ZERO,
        step_count,
        workflow.slot_count(),
    )?;

    Ok(RunState {
        run_attempt: core::num::NonZeroU16::MIN,
        registered_execution: crate::shard::types::RegisteredExecutionMode::Live,
        frame,
        workflow,
        store: ValueStore::new(),
        action_attempts: new_action_attempts(step_count),
        admission: None,
        run_started_millis: None,
        collect_states: CollectStates::new(),
        journal_bytes_written: 0,
        action_contracts: Box::new([]),
    })
}

proptest! {
    #[test]
    fn prop_stale_attempt_normalize(
        current in 2u16..100,
    ) {
        let capacity = current;
        let mut state = make_do_run_state()?;
        if let Some(slot) = state.action_attempts.get_mut(0) {
            *slot = current;
        }

        let ticket = ActionTicket {
            run: RunId::new(1),
            step: StepIdx::new(0),
            seq: SeqNo::new(0),
            action: ActionId::new(0),
            run_attempt: 1,
            attempt: current.saturating_sub(1),
            idempotency_key: 0,
            capacity,
         fencing_token: 0, };

        let result = normalize_scheduled_ticket(&state, ticket);
        prop_assert!(result.is_ok(), "normalize_scheduled_ticket must succeed for stale (it promotes)");
        let norm = result?;
        prop_assert!(norm.attempt >= current, "normalized attempt must be >= current (stale promoted)");
    }
}

proptest! {
    #[test]
    fn prop_stale_attempt_record_monotonic(
        current in 2u16..100,
    ) {
        let capacity = current;
        let mut state = make_do_run_state()?;
        if let Some(slot) = state.action_attempts.get_mut(0) {
            *slot = current;
        }

        let ticket = ActionTicket {
            run: RunId::new(1),
            step: StepIdx::new(0),
            seq: SeqNo::new(0),
            action: ActionId::new(0),
            run_attempt: 1,
            attempt: current.saturating_sub(1),
            idempotency_key: 0,
            capacity,
         fencing_token: 0, };

        record_scheduled_attempt(&mut state, ticket);
        let after = state.action_attempts.get(0).copied().unwrap_or(0);
        prop_assert!(after >= current,
            "scheduled attempt recording must be monotonic, got {after} vs current {current}");
    }
}

proptest! {
    #[test]
    fn prop_future_attempt_within_capacity_accepted(
        current in 1u16..50,
        (future_offset, capacity) in (1u16..50).prop_flat_map(|off| (Just(off), (off..100u16).prop_map(move |c| c)))
    ) {
        let incoming = current.saturating_add(future_offset);
        prop_assume!(incoming > current);
        prop_assume!(incoming <= capacity);
        prop_assume!(capacity > 0);

        let mut state = make_do_run_state()?;
        *state.action_attempts.first_mut().ok_or_else(|| TestCaseError::fail("missing step zero"))? = current;
        let ticket = ActionTicket {
            run: RunId::new(1),
            step: StepIdx::new(0),
            seq: SeqNo::new(0),
            action: ActionId::new(0),
            run_attempt: 1,
            attempt: incoming,
            idempotency_key: 0,
            capacity,
         fencing_token: 0, };

        let result = normalize_scheduled_ticket(&state, ticket);
        prop_assert!(result.is_ok(),
            "future attempt within capacity must normalize OK (current behavior)");
        let norm = result?;
        prop_assert!(norm.attempt >= incoming,
            "normalized attempt {} must be >= incoming {}", norm.attempt, incoming);
    }

    #[test]
    fn prop_future_attempt_beyond_capacity_rejected(
        capacity in 1u16..30,
    ) {
        let incoming = capacity.saturating_add(1);
        prop_assume!(incoming > capacity);

        let state = make_do_run_state()?;
        let ticket = ActionTicket {
            run: RunId::new(1),
            step: StepIdx::new(0),
            seq: SeqNo::new(0),
            action: ActionId::new(0),
            run_attempt: 1,
            attempt: incoming,
            idempotency_key: 0,
            capacity,
         fencing_token: 0, };

        let result = normalize_scheduled_ticket(&state, ticket);
        prop_assert!(result.is_err(),
            "attempt {} beyond capacity {} must be rejected", incoming, capacity);
    }
}

proptest! {
    #[test]
    fn prop_retry_never_exceeds_max(
        max_attempts in 1u16..16,
    ) {
        let initial = max_attempts.saturating_sub(1);
        let ticket_attempt = 1u16;
        let ticket = ActionTicket {
            run: RunId::new(1),
            step: StepIdx::new(0),
            seq: SeqNo::new(0),
            action: ActionId::new(0),
            run_attempt: 1,
            attempt: ticket_attempt,
            idempotency_key: 0,
            capacity: max_attempts,
         fencing_token: 0, };

        let mut state = make_do_run_state()?;
        if let Some(slot) = state.action_attempts.get_mut(0) {
            *slot = initial;
        }

        let policy = RetryPolicy {
            max_attempts,
            base_delay_ms: 0,
            exponential_backoff: false,
        };

        let result = record_retry_attempt(&mut state, ticket, policy);
        match result {
            Ok(can_retry) => {
                let after = state.action_attempts.get(0).copied().unwrap_or(0);
                prop_assert!(after <= max_attempts.saturating_add(1),
                    "retry counter {} must not exceed max_attempts+1={}",
                    after, max_attempts.saturating_add(1));
                if can_retry {
                    prop_assert!(after <= max_attempts,
                        "if more retries allowed, counter {} must be <= max {}", after, max_attempts);
                }
            }
            Err(_) => {
                prop_assert!(ticket_attempt > max_attempts || max_attempts == 0,
                    "record_retry_attempt error only for bounds violation");
            }
        }
    }

    #[test]
    fn prop_scheduled_attempt_monotonic(
        attempts in proptest::collection::vec(1u16..50, 1..20),
    ) {
        let mut state = make_do_run_state()?;
        let mut max_so_far: u16 = 0;

        for attempt in &attempts {
            let ticket = ActionTicket {
                run: RunId::new(1),
                step: StepIdx::new(0),
                seq: SeqNo::new(0),
                action: ActionId::new(0),
            run_attempt: 1,
            attempt: *attempt,
                idempotency_key: 0,
                capacity: 255,
             fencing_token: 0, };
            record_scheduled_attempt(&mut state, ticket);
            let current = state.action_attempts.get(0).copied().unwrap_or(0);
            max_so_far = max_so_far.max(*attempt);
            prop_assert!(current >= max_so_far,
                "counter {} must be >= max_so_far {}", current, max_so_far);
        }
    }
}

proptest! {
    #[test]
    fn prop_stale_completion_no_mutation(
        (current, incoming, capacity) in (2u16..=u16::MAX)
            .prop_flat_map(|current| (Just(current), 1u16..current, current..=u16::MAX)),
    ) {
        let mut state = make_do_run_state()?;
        state.frame.mark_running(StepIdx::ZERO)?;
        let slot = state.action_attempts.first_mut()
            .ok_or_else(|| TestCaseError::fail("missing attempt counter for step zero"))?;
        *slot = current;

        let ticket = ActionTicket {
            run: RunId::new(1),
            step: StepIdx::ZERO,
            seq: SeqNo::new(0),
            action: ActionId::new(0),
            run_attempt: 1,
            attempt: incoming,
            idempotency_key: 0,
            capacity,
            fencing_token: 0,
        };
        let frame_before = state.frame.clone();
        prop_assert_eq!(
            validate_action_completion(&state, ticket),
            Err(RuntimeError::StaleAttempt { incoming, current })
        );
        prop_assert_eq!(state.action_attempts.as_ref(), &[current, 0]);
        prop_assert_eq!(&state.frame, &frame_before);
        prop_assert_eq!(
            validate_action_completion(&state, ActionTicket { attempt: current, ..ticket }),
            Ok(())
        );
    }
}

proptest! {
    #[test]
    fn prop_terminal_completion_no_panic(
        ticket_attempt in 1u16..50,
        capacity in 1u16..255,
    ) {
        prop_assume!(ticket_attempt <= capacity);

        let ticket = ActionTicket {
            run: RunId::new(1),
            step: StepIdx::new(0),
            seq: SeqNo::new(0),
            action: ActionId::new(0),
            run_attempt: 1,
            attempt: ticket_attempt,
            idempotency_key: 0,
            capacity,
         fencing_token: 0, };

        let mut state = make_do_run_state()?;
        state.frame.mark_running(StepIdx::ZERO)?;
        record_scheduled_attempt(&mut state, ticket);
        prop_assert_eq!(validate_action_completion(&state, ticket), Ok(()));
        state.frame.mark_succeeded(StepIdx::ZERO)?;
        let result = validate_action_completion(&state, ticket);
        prop_assert_eq!(&result, &Err(RuntimeError::InvalidActionCompletion));
        prop_assert_eq!(result, validate_action_completion(&state, ticket));
    }
}

proptest! {
    #[test]
    fn prop_error_variants_are_distinguishable(
        (attempt, max) in (1u16..255, 1u16..255),
        (incoming, current) in (1u16..255, 1u16..255),
    ) {
        let e1 = RuntimeError::AttemptBeyondMax { attempt, max };
        let e2 = RuntimeError::StaleAttempt { incoming, current };
        let e3 = RuntimeError::InvalidActionCompletion;
        let e4 = RuntimeError::RunNotFound;

        prop_assert_ne!(e1.clone(), e2.clone(), "AttemptBeyondMax and StaleAttempt must differ");
        prop_assert_ne!(e1.clone(), e3.clone(), "AttemptBeyondMax and InvalidActionCompletion must differ");
        prop_assert_ne!(e1, e4.clone(), "AttemptBeyondMax and RunNotFound must differ");
        prop_assert_ne!(e2.clone(), e3.clone(), "StaleAttempt and InvalidActionCompletion must differ");
        prop_assert_ne!(e2, e4.clone(), "StaleAttempt and RunNotFound must differ");
        prop_assert_ne!(e3, e4, "InvalidActionCompletion and RunNotFound must differ");
    }
}

proptest! {
    #[test]
    fn prop_normalize_scheduled_ticket_panic_free(
        current in proptest::prelude::any::<u16>(),
        attempt in proptest::prelude::any::<u16>(),
        capacity in proptest::prelude::any::<u16>(),
    ) {
        let mut state = make_do_run_state()?;
        if let Some(slot) = state.action_attempts.get_mut(0) {
            *slot = current;
        }

        let ticket = ActionTicket {
            run: RunId::new(1),
            step: StepIdx::new(0),
            seq: SeqNo::new(0),
            action: ActionId::new(0),
            run_attempt: 1,
            attempt,
            idempotency_key: 0,
            capacity,
         fencing_token: 0, };

        let _result = normalize_scheduled_ticket(&state, ticket);
    }
}

proptest! {
    #[test]
    fn prop_zero_policy_rejects_all(
        (current, ticket_attempt) in (0u16..255, 0u16..255),
    ) {
        let mut state = make_do_run_state()?;
        if let Some(slot) = state.action_attempts.get_mut(0) {
            *slot = current;
        }

        let ticket = ActionTicket {
            run: RunId::new(1),
            step: StepIdx::new(0),
            seq: SeqNo::new(0),
            action: ActionId::new(0),
            run_attempt: 1,
            attempt: ticket_attempt,
            idempotency_key: 0,
            capacity: u16::MAX,
         fencing_token: 0, };

        let policy = RetryPolicy {
            max_attempts: 0,
            base_delay_ms: 0,
            exponential_backoff: false,
        };

        let result = record_retry_attempt(&mut state, ticket, policy);
        prop_assert!(result.is_err(),
            "zero max_attempts policy must reject all retries, got {:?}", result);
    }
}

proptest! {
    #[test]
    fn prop_ticket_fields_in_u16_range(
        ticket in arb_ticket(),
    ) {
        prop_assert!(ticket.attempt < 255, "attempt must respect the generator upper bound");
        prop_assert!(ticket.capacity < 255, "capacity must respect the generator upper bound");
        prop_assert!(ticket.attempt > 0, "attempt must be positive after valid construction");
        prop_assert!(ticket.capacity > 0, "capacity must be positive after valid construction");
    }
}

mod hostile_new_action;
