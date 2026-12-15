#![forbid(unsafe_code)]

use std::num::NonZeroUsize;
use std::sync::Arc;

use vb_core::action::{
    ActionContract, ActionFailure, ActionFailureCode, ActionName, ActionOutputReady, ActionTicket,
    Idempotency, RetryPolicy, RetrySafety, SideEffect,
};
use vb_core::capability::CapabilitySet;
use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_core::value::{SlotValue, Taint};
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
};
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::run_checkpoint::RunCheckpointV1;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

fn shard_count() -> Result<NonZeroUsize, String> {
    NonZeroUsize::new(1).ok_or_else(|| "shard count must be non-zero".to_string())
}

fn canonical_workflow_digest(parts: &WorkflowParts) -> Result<WorkflowDigest, String> {
    let mut canonical = parts.clone();
    canonical.digest = WorkflowDigest::from_bytes([0u8; 32]);
    let bytes =
        postcard::to_allocvec(&canonical).map_err(|e| format!("workflow encode failed: {e}"))?;
    Ok(WorkflowDigest::from_bytes(*blake3::hash(&bytes).as_bytes()))
}

fn retry_action_workflow() -> Result<CompiledWorkflow, String> {
    let do_node = node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(1)),
    );
    let finish = node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(1),
        },
        None,
        None,
    );
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("retry-action"),
        digest: WorkflowDigest::from_bytes([0u8; 32]),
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
    parts.digest = canonical_workflow_digest(&parts)?;
    CompiledWorkflow::try_from_parts(parts)
        .map_err(|e| format!("retry-action workflow invalid: {e:?}"))
}

fn action_contract() -> Result<ActionContract, String> {
    Ok(ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("test-action").map_err(|e| e.to_string())?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([]),
    })
}

fn contracts() -> Result<Box<[ActionContract]>, String> {
    Ok(Box::from([action_contract()?]))
}

fn non_retryable_failure() -> ActionFailure {
    ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy: RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    }
}

fn action_output(value: SlotValue) -> Result<ActionOutputReady, String> {
    let encoded =
        postcard::to_allocvec(&value).map_err(|e| format!("slot encoding failed: {e}"))?;
    let encoded_len =
        u32::try_from(encoded.len()).map_err(|e| format!("slot length overflowed u32: {e}"))?;
    Ok(ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value,
        taint: Taint::Clean,
        encoded_len,
    })
}

fn pending_ticket(runtime: &Runtime, run: RunId) -> Result<ActionTicket, String> {
    runtime
        .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
        .ok_or_else(|| format!("run {run:?} has no pending action ticket"))
}

fn latest_retry_checkpoint(events: &[JournalEvent]) -> Result<RunCheckpointV1, String> {
    let JournalEvent::RetryCheckpoint { payload, .. } = events
        .iter()
        .rev()
        .find(|e| matches!(e, JournalEvent::RetryCheckpoint { .. }))
        .ok_or_else(|| "no durable retry checkpoint in journal".to_string())?
    else {
        return Err("no durable retry checkpoint in journal".to_string());
    };
    postcard::from_bytes::<RunCheckpointV1>(payload)
        .map_err(|e| format!("checkpoint decode failed: {e}"))
}

fn next_seq_after(events: &[JournalEvent]) -> Result<EventSeq, String> {
    let last = events
        .last()
        .map(JournalEvent::seq)
        .unwrap_or(EventSeq::ZERO)
        .get();
    last.checked_add(1)
        .map(EventSeq::new)
        .ok_or_else(|| "journal sequence overflow".to_string())
}

fn produce_failed_attempt(
    path: &std::path::Path,
    run: RunId,
) -> Result<(RunCheckpointV1, EventSeq, ActionTicket), String> {
    let journal = Arc::new(FjallJournal::open(path, None).map_err(|e| e.to_string())?);
    let workflow = retry_action_workflow()?;
    let contracts = contracts()?;
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &workflow,
        RuntimePolicy::Strict,
        &contracts,
    )
    .map_err(|e| format!("artifact submit failed: {e}"))?;

    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let mut runtime = Runtime::new(shard_count()?, ShardConfig::default(), shared)
        .map_err(|e| format!("valid test configuration: {e}"))?;
    runtime
        .submit_direct_with_inputs_grants_and_contracts(
            run,
            workflow,
            Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
            CapabilitySet::empty(),
            contracts,
        )
        .map_err(|e| format!("submit failed: {e}"))?;
    runtime
        .tick_all()
        .map_err(|e| format!("tick failed: {e}"))?;

    let old_ticket = pending_ticket(&runtime, run)?;
    runtime
        .fail_action(old_ticket, non_retryable_failure())
        .map_err(|e| format!("fail_action failed: {e}"))?;
    runtime
        .tick_all()
        .map_err(|e| format!("tick failed: {e}"))?;

    let events = journal.events_for_run(run).map_err(|e| e.to_string())?;
    let checkpoint = latest_retry_checkpoint(&events)?;
    let next_seq = next_seq_after(&events)?;
    Ok((checkpoint, next_seq, old_ticket))
}

fn recover_and_schedule(
    path: &std::path::Path,
    run: RunId,
    checkpoint: RunCheckpointV1,
    next_seq: EventSeq,
) -> Result<Runtime, String> {
    let journal = Arc::new(FjallJournal::open(path, None).map_err(|e| e.to_string())?);
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let mut runtime = Runtime::new(shard_count()?, ShardConfig::default(), shared)
        .map_err(|e| format!("valid test configuration: {e}"))?;
    runtime
        .recover_retry(run, checkpoint, next_seq)
        .map_err(|e| format!("recover_retry failed: {e}"))?;
    runtime
        .tick_all()
        .map_err(|e| format!("tick failed: {e}"))?;
    Ok(runtime)
}

#[test]
fn stale_old_ticket_rejected_after_durable_retry() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(100_001);

    let (checkpoint, next_seq, old_ticket) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    proptest::prop_assert_eq!(
        old_ticket.run_attempt,
        1,
        "old ticket run_attempt must be 1"
    );

    let mut runtime = recover_and_schedule(&path, run, checkpoint, next_seq)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let new_ticket =
        pending_ticket(&runtime, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    proptest::prop_assert_eq!(
        new_ticket.run_attempt,
        2,
        "new ticket run_attempt must be 2 after retry"
    );

    proptest::prop_assert_eq!(old_ticket.run, new_ticket.run);
    proptest::prop_assert_eq!(old_ticket.step, new_ticket.step);
    proptest::prop_assert_eq!(old_ticket.action, new_ticket.action);
    proptest::prop_assert_eq!(old_ticket.seq, new_ticket.seq);
    proptest::prop_assert_eq!(old_ticket.attempt, 1);
    proptest::prop_assert_eq!(new_ticket.attempt, 1);
    proptest::prop_assert_eq!(old_ticket.capacity, new_ticket.capacity);
    proptest::prop_assert!(old_ticket.capacity >= old_ticket.attempt);
    proptest::prop_assert!(vb_core::action::action_ticket_has_valid_key(old_ticket));
    proptest::prop_assert!(vb_core::action::action_ticket_has_valid_key(new_ticket));

    proptest::prop_assert_ne!(
        old_ticket.idempotency_key,
        new_ticket.idempotency_key,
        "idempotency keys must differ across run attempts"
    );

    runtime
        .tick_all()
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick failed: {e}")))?;
    let counters_before = runtime.counters_snapshot();

    let result = runtime.complete_action_with_output(
        old_ticket,
        action_output(SlotValue::I64(42)).map_err(proptest::test_runner::TestCaseError::fail)?,
    );

    proptest::prop_assert_eq!(
        result,
        Err(vb_runtime::RuntimeError::StaleAttempt {
            incoming: 1,
            current: 2
        }),
        "stale completion must retain exact run-attempt diagnostic",
    );

    let counters_after = runtime.counters_snapshot();
    proptest::prop_assert_eq!(
        counters_before.runs_completed,
        counters_after.runs_completed,
        "runs_completed must not change on stale rejection"
    );
    proptest::prop_assert_eq!(
        counters_before.runs_failed,
        counters_after.runs_failed,
        "runs_failed must not change on stale rejection"
    );

    let result = runtime.fail_action(old_ticket, non_retryable_failure());
    proptest::prop_assert!(
        result.is_ok(),
        "old failure ticket enqueue must succeed (validation is async in shard)"
    );
    proptest::prop_assert_eq!(
        runtime.tick_all(),
        Err(vb_runtime::RuntimeError::StaleAttempt {
            incoming: 1,
            current: 2
        }),
        "stale failure must retain exact run-attempt diagnostic",
    );

    let counters_final = runtime.counters_snapshot();
    proptest::prop_assert_eq!(
        counters_before.runs_completed,
        counters_final.runs_completed,
        "run must not complete on stale failure ticket"
    );

    let result = runtime.complete_action_with_output(
        new_ticket,
        action_output(SlotValue::I64(42)).map_err(proptest::test_runner::TestCaseError::fail)?,
    );
    proptest::prop_assert_eq!(result, Ok(()), "new ticket completion must succeed");
    runtime
        .tick_all()
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick failed: {e}")))?;
    let counters_new = runtime.counters_snapshot();
    proptest::prop_assert_eq!(
        counters_new.runs_completed,
        1,
        "run must complete when new ticket is accepted"
    );

    Ok(())
}

#[test]
fn run_attempt_advances_but_per_action_attempt_does_not() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(100_002);

    let (checkpoint, next_seq, old_ticket) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    proptest::prop_assert_eq!(old_ticket.run_attempt, 1);
    proptest::prop_assert_eq!(old_ticket.attempt, 1);

    let runtime = recover_and_schedule(&path, run, checkpoint, next_seq)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let new_ticket =
        pending_ticket(&runtime, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    proptest::prop_assert_eq!(new_ticket.run_attempt, 2);
    proptest::prop_assert_eq!(
        new_ticket.attempt,
        1,
        "per-action attempt must reset on run retry"
    );

    Ok(())
}

#[test]
fn future_run_attempt_ticket_rejected() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(100_003);

    let (checkpoint, next_seq, _old_ticket) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    let mut runtime = recover_and_schedule(&path, run, checkpoint, next_seq)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let current_ticket =
        pending_ticket(&runtime, run).map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(current_ticket.run_attempt, 2);

    let future_ticket = ActionTicket {
        run: current_ticket.run,
        step: current_ticket.step,
        seq: current_ticket.seq,
        action: current_ticket.action,
        run_attempt: 3,
        attempt: current_ticket.attempt,
        idempotency_key: current_ticket.idempotency_key,
        capacity: current_ticket.capacity,
        fencing_token: 0,
    };

    let result = runtime.complete_action_with_output(
        future_ticket,
        action_output(SlotValue::I64(42)).map_err(proptest::test_runner::TestCaseError::fail)?,
    );
    match result {
        Ok(()) => Err(proptest::test_runner::TestCaseError::fail(
            "DEFECT: future run_attempt ticket was accepted",
        )),
        Err(e) => {
            proptest::prop_assert!(
                format!("{e:?}").contains("InvalidActionCompletion")
                    || format!("{e:?}").contains("incoming"),
                "future ticket must be rejected: {e:?}"
            );
            Ok(())
        }
    }
}

#[test]
fn zero_run_attempt_ticket_rejected() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(100_004);

    let (checkpoint, next_seq, _old_ticket) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    let mut runtime = recover_and_schedule(&path, run, checkpoint, next_seq)
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let current_ticket =
        pending_ticket(&runtime, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    let zero_ticket = ActionTicket {
        run: current_ticket.run,
        step: current_ticket.step,
        seq: current_ticket.seq,
        action: current_ticket.action,
        run_attempt: 0,
        attempt: current_ticket.attempt,
        idempotency_key: current_ticket.idempotency_key,
        capacity: current_ticket.capacity,
        fencing_token: 0,
    };

    let result = runtime.complete_action_with_output(
        zero_ticket,
        action_output(SlotValue::I64(42)).map_err(proptest::test_runner::TestCaseError::fail)?,
    );
    match result {
        Ok(()) => Err(proptest::test_runner::TestCaseError::fail(
            "DEFECT: zero run_attempt ticket was accepted",
        )),
        Err(e) => {
            proptest::prop_assert!(
                format!("{e:?}").contains("incoming")
                    || format!("{e:?}").contains("InvalidActionCompletion"),
                "zero run_attempt must be rejected: {e:?}"
            );
            Ok(())
        }
    }
}
