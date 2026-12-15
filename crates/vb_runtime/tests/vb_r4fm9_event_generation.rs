#![forbid(unsafe_code)]

use std::sync::Arc;

use vb_core::action::{
    ActionContract, ActionFailure, ActionFailureCode, ActionName, ActionOutputReady, ActionTicket,
    Idempotency, RetryPolicy, RetrySafety, SideEffect,
};
use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::policy::RuntimePolicy;
use vb_core::value::{SlotValue, Taint};
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
};
use vb_runtime::run_checkpoint::RunCheckpointV1;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::ShardConfig;
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

fn shard_count() -> Result<std::num::NonZeroUsize, String> {
    std::num::NonZeroUsize::new(1).ok_or_else(|| "shard count must be non-zero".to_string())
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
        name: Box::from("vb-r4fm9-retry"),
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
    CompiledWorkflow::try_from_parts(parts).map_err(|e| format!("retry workflow invalid: {e:?}"))
}

fn action_contract() -> Result<ActionContract, String> {
    Ok(ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("vb-r4fm9-action").map_err(|e| e.to_string())?,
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
    let encoded = postcard::to_allocvec(&value).map_err(|e| e.to_string())?;
    let encoded_len = u32::try_from(encoded.len())
        .map_err(|_| format!("slot length {} does not fit u32", encoded.len()))?;
    Ok(ActionOutputReady {
        output_slot: SlotIdx::new(1),
        value,
        taint: Taint::Clean,
        encoded_len,
    })
}

fn latest_retry_checkpoint(events: &[JournalEvent]) -> Result<RunCheckpointV1, String> {
    let checkpoint_event = events
        .iter()
        .rev()
        .find(|e| matches!(e, JournalEvent::RetryCheckpoint { .. }))
        .ok_or("no durable retry checkpoint in journal")?;
    let payload = match checkpoint_event {
        JournalEvent::RetryCheckpoint { payload, .. } => payload,
        _ => unreachable!("filter guarantees RetryCheckpoint variant"),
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
        .ok_or_else(|| "event sequence exhausted".to_string())
}

fn produce_failed_attempt(
    path: &std::path::Path,
    run: RunId,
) -> Result<(RunCheckpointV1, EventSeq, ActionTicket), String> {
    let journal = Arc::new(FjallJournal::open(path, None).map_err(|e| e.to_string())?);
    let workflow = retry_action_workflow()?;
    let contracts = Box::from([action_contract()?]);
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &workflow,
        RuntimePolicy::Strict,
        &contracts,
    )
    .map_err(|e| format!("artifact submit failed: {e}"))?;

    let shared = vb_runtime::journal::StorageRuntimeJournal::shared_journaled(journal.clone());
    let mut runtime = Runtime::new(shard_count()?, ShardConfig::default(), shared)
        .map_err(|e| format!("valid test configuration: {e}"))?;
    runtime
        .submit_direct_with_inputs_grants_and_contracts(
            run,
            workflow,
            Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
            vb_core::capability::CapabilitySet::empty(),
            contracts,
        )
        .map_err(|e| format!("submit failed: {e}"))?;
    runtime
        .tick_all()
        .map_err(|e| format!("tick failed: {e}"))?;

    let old_ticket = runtime
        .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
        .ok_or("run has no pending action ticket")?;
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
    let shared = vb_runtime::journal::StorageRuntimeJournal::shared_journaled(journal.clone());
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
fn ticket_events_report_run_attempt_on_retry() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(42);

    let (checkpoint, next_seq, old_ticket) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        old_ticket.run_attempt,
        1,
        "old ticket must be run_attempt=1"
    );

    recover_and_schedule(&path, run, checkpoint, next_seq)
        .map_err(proptest::test_runner::TestCaseError::fail)?;

    let journal = FjallJournal::open(&path, None)?;
    let events = journal.events_for_run(run)?;

    let ticket_events: Vec<&JournalEvent> = events
        .iter()
        .filter(|e| {
            matches!(
                e,
                JournalEvent::ActionScheduledTicket { .. }
                    | JournalEvent::ActionCompletedEnvelope { .. }
                    | JournalEvent::ActionAbandoned { .. }
            )
        })
        .collect();

    proptest::prop_assert!(
        !ticket_events.is_empty(),
        "expected ticket-bearing events from run attempt 2"
    );

    let attempt2_ticket_event = match ticket_events.iter().find(|e| match e {
        JournalEvent::ActionScheduledTicket { ticket, .. }
        | JournalEvent::ActionCompletedEnvelope { ticket, .. }
        | JournalEvent::ActionAbandoned { ticket, .. } => ticket.run_attempt == 2,
        _ => false,
    }) {
        Some(e) => e,
        None => {
            return Err(proptest::test_runner::TestCaseError::fail(
                "expected ActionScheduledTicket with run_attempt=2",
            ));
        }
    };

    proptest::prop_assert_eq!(
        attempt2_ticket_event.attempt(),
        Some(2),
        "ticket-bearing event from run attempt 2 must report attempt=2 via accessor"
    );

    Ok(())
}

#[test]
fn cold_replay_preserves_run_attempt_2_ticket_events() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(43);

    let (checkpoint, next_seq, old_ticket) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(old_ticket.run_attempt, 1);

    {
        let mut runtime = recover_and_schedule(&path, run, checkpoint, next_seq)
            .map_err(proptest::test_runner::TestCaseError::fail)?;

        let new_ticket = runtime
            .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
            .ok_or_else(|| {
                proptest::test_runner::TestCaseError::fail("run attempt 2 has no pending ticket")
            })?;
        proptest::prop_assert_eq!(
            new_ticket.run_attempt,
            2,
            "new ticket must be run_attempt=2"
        );
        proptest::prop_assert_eq!(new_ticket.attempt, 1, "per-action attempt must be 1");

        runtime
            .complete_action_with_output(
                new_ticket,
                action_output(SlotValue::I64(42))
                    .map_err(proptest::test_runner::TestCaseError::fail)?,
            )
            .map_err(|e| {
                proptest::test_runner::TestCaseError::fail(format!("complete_action failed: {e}"))
            })?;
        runtime
            .tick_all()
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick failed: {e}")))?;
    }

    let journal = FjallJournal::open(&path, None)?;
    let events = journal.events_for_run(run)?;

    let attempt2_events: Vec<&JournalEvent> =
        events.iter().filter(|e| e.attempt() == Some(2)).collect();

    proptest::prop_assert!(
        !attempt2_events.is_empty(),
        "run attempt 2 must have events with attempt=2"
    );

    let has_scheduled_ticket = events.iter().any(|e| {
        matches!(
            e,
            JournalEvent::ActionScheduledTicket { ticket, .. } if ticket.run_attempt == 2
        )
    });
    proptest::prop_assert!(
        has_scheduled_ticket,
        "ActionScheduledTicket for run attempt 2 must be present"
    );

    let has_completed = events.iter().any(|e| {
        matches!(
            e,
            JournalEvent::ActionCompletedEnvelope { ticket, .. } if ticket.run_attempt == 2
        )
    });
    proptest::prop_assert!(
        has_completed,
        "ActionCompletedEnvelope for run attempt 2 must be present"
    );

    Ok(())
}

#[test]
fn completed_retry_replays_as_completed() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(44);

    let (checkpoint, next_seq, old_ticket) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(old_ticket.run_attempt, 1);

    {
        let mut runtime = recover_and_schedule(&path, run, checkpoint, next_seq)
            .map_err(proptest::test_runner::TestCaseError::fail)?;

        let new_ticket = runtime
            .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
            .ok_or_else(|| {
                proptest::test_runner::TestCaseError::fail("run attempt 2 has no pending ticket")
            })?;
        runtime
            .complete_action_with_output(
                new_ticket,
                action_output(SlotValue::I64(99))
                    .map_err(proptest::test_runner::TestCaseError::fail)?,
            )
            .map_err(|e| {
                proptest::test_runner::TestCaseError::fail(format!("complete_action failed: {e}"))
            })?;
        runtime
            .tick_all()
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick failed: {e}")))?;
    }

    let journal = FjallJournal::open(&path, None)?;
    let events = journal.events_for_run(run)?;

    let has_finished = events
        .iter()
        .any(|e| matches!(e, JournalEvent::RunFinished { .. }));
    proptest::prop_assert!(has_finished, "replayed run must be finished");

    let has_completed_envelope = events
        .iter()
        .any(|e| matches!(e, JournalEvent::ActionCompletedEnvelope { .. }));
    proptest::prop_assert!(
        has_completed_envelope,
        "ActionCompletedEnvelope must survive replay"
    );

    Ok(())
}
