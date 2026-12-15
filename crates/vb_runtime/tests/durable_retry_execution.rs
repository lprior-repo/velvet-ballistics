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

#[test]
fn durable_retry_reopens_and_completes_failed_step() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();

    let workflow = retry_action_workflow().map_err(proptest::test_runner::TestCaseError::fail)?;
    let contracts = contracts().map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(90_001);

    let (checkpoint, next_seq, prefix_events) = {
        let journal = Arc::new(FjallJournal::open(&path, None)?);
        vb_storage::submit_artifact_with_contracts(
            &journal,
            &workflow,
            RuntimePolicy::Strict,
            &contracts,
        )
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("artifact submit failed: {e}"))
        })?;

        let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
        let mut runtime = Runtime::new(
            shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
            ShardConfig::default(),
            shared,
        )
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("valid test configuration: {e}"))
        })?;

        runtime
            .submit_direct_with_inputs_grants_and_contracts(
                run,
                workflow.clone(),
                Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
                CapabilitySet::empty(),
                contracts.clone(),
            )
            .map_err(|e| {
                proptest::test_runner::TestCaseError::fail(format!("submit failed: {e}"))
            })?;
        runtime
            .tick_all()
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick failed: {e}")))?;

        let ticket =
            pending_ticket(&runtime, run).map_err(proptest::test_runner::TestCaseError::fail)?;
        runtime
            .fail_action(ticket, non_retryable_failure())
            .map_err(|e| {
                proptest::test_runner::TestCaseError::fail(format!("fail_action failed: {e}"))
            })?;
        runtime
            .tick_all()
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick failed: {e}")))?;

        let counters = runtime.counters_snapshot();
        proptest::prop_assert_eq!(counters.runs_failed, 1, "first attempt must fail");
        proptest::prop_assert_eq!(counters.runs_completed, 0);

        let events = journal.events_for_run(run)?;
        proptest::prop_assert!(
            events
                .iter()
                .any(|e| matches!(e, JournalEvent::RetryCheckpoint { .. })),
            "failure boundary must persist a durable retry checkpoint"
        );
        let checkpoint =
            latest_retry_checkpoint(&events).map_err(proptest::test_runner::TestCaseError::fail)?;
        proptest::prop_assert_eq!(checkpoint.run_id, run);
        proptest::prop_assert_eq!(checkpoint.retry_step, StepIdx::ZERO);
        let next_seq =
            next_seq_after(&events).map_err(proptest::test_runner::TestCaseError::fail)?;
        (checkpoint, next_seq, events)
    };

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let mut runtime = Runtime::new(
        shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
        ShardConfig::default(),
        shared,
    )
    .map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("valid test configuration: {e}"))
    })?;

    runtime
        .recover_retry(run, checkpoint, next_seq)
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("recover_retry failed: {e}"))
        })?;
    runtime
        .tick_all()
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick failed: {e}")))?;

    let retry_ticket =
        pending_ticket(&runtime, run).map_err(proptest::test_runner::TestCaseError::fail)?;
    proptest::prop_assert_eq!(
        retry_ticket.step,
        StepIdx::ZERO,
        "retry must re-execute the failed step"
    );
    proptest::prop_assert_eq!(
        retry_ticket.attempt,
        1,
        "re-executed action is its first action attempt"
    );
    proptest::prop_assert_eq!(
        retry_ticket.run_attempt,
        2,
        "retry must carry new run attempt number"
    );

    runtime
        .complete_action_with_output(
            retry_ticket,
            action_output(SlotValue::I64(42))
                .map_err(proptest::test_runner::TestCaseError::fail)?,
        )
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("complete_action failed: {e}"))
        })?;
    runtime
        .tick_all()
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick failed: {e}")))?;

    let counters = runtime.counters_snapshot();
    proptest::prop_assert_eq!(counters.runs_completed, 1, "retry must complete the run");
    proptest::prop_assert_eq!(counters.runs_failed, 0, "retry must not fail the run");

    let events = journal.events_for_run(run)?;
    proptest::prop_assert!(
        events.len() > prefix_events.len(),
        "retry must append events after the checkpoint"
    );
    proptest::prop_assert_eq!(
        events.get(..prefix_events.len()),
        Some(prefix_events.as_slice()),
        "prior journal prefix must be byte-identical after retry"
    );

    let scheduled = events
        .iter()
        .filter(|e| {
            matches!(e, JournalEvent::ActionScheduledTicket { ticket, .. }
            if ticket.run == run && ticket.step == StepIdx::ZERO)
        })
        .count();
    proptest::prop_assert_eq!(
        scheduled,
        2,
        "first attempt and retry attempt each schedule the action once"
    );

    let finished = events
        .iter()
        .any(|e| matches!(e, JournalEvent::RunFinished { attempt: 2, .. }));
    proptest::prop_assert!(finished, "retry attempt must finish durably");
    Ok(())
}

#[test]
fn checkpoint_roundtrips_full_retry_authority() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();

    let workflow = retry_action_workflow().map_err(proptest::test_runner::TestCaseError::fail)?;
    let contracts = contracts().map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(90_002);

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let artifact = vb_storage::submit_artifact_with_contracts(
        &journal,
        &workflow,
        RuntimePolicy::Strict,
        &contracts,
    )
    .map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("artifact submit failed: {e}"))
    })?;

    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let mut runtime = Runtime::new(
        shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
        ShardConfig::default(),
        shared,
    )
    .map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("valid test configuration: {e}"))
    })?;
    runtime
        .submit_direct_with_inputs_grants_and_contracts(
            run,
            workflow.clone(),
            Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
            CapabilitySet::empty(),
            contracts.clone(),
        )
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("submit failed: {e}")))?;
    runtime
        .tick_all()
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick failed: {e}")))?;
    let ticket =
        pending_ticket(&runtime, run).map_err(proptest::test_runner::TestCaseError::fail)?;
    runtime
        .fail_action(ticket, non_retryable_failure())
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("fail_action failed: {e}"))
        })?;
    runtime
        .tick_all()
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick failed: {e}")))?;

    let events = journal.events_for_run(run)?;
    let checkpoint =
        latest_retry_checkpoint(&events).map_err(proptest::test_runner::TestCaseError::fail)?;

    proptest::prop_assert_eq!(checkpoint.run_id, run);
    proptest::prop_assert_eq!(
        checkpoint.run_attempt.get(),
        2,
        "checkpoint authorizes next attempt"
    );
    proptest::prop_assert_eq!(checkpoint.retry_step, StepIdx::ZERO);
    proptest::prop_assert_eq!(
        checkpoint.artifact_digest,
        artifact.digest,
        "checkpoint must bind the accepted artifact identity"
    );
    proptest::prop_assert_eq!(checkpoint.workflow_digest, workflow.digest());

    proptest::prop_assert_eq!(checkpoint.frame.pc, StepIdx::ZERO);
    proptest::prop_assert_eq!(
        checkpoint.frame.states.as_slice(),
        [
            vb_core::frame::CheckpointStepState::Pending,
            vb_core::frame::CheckpointStepState::Pending
        ]
    );

    proptest::prop_assert_eq!(checkpoint.action_attempts.as_ref(), [1, 0]);

    proptest::prop_assert!(
        checkpoint.admission.is_some(),
        "admission authority retained"
    );
    proptest::prop_assert_eq!(checkpoint.action_contracts.as_ref(), contracts.as_ref());

    let run_failed_seq = events
        .iter()
        .find(|e| matches!(e, JournalEvent::RunFailedEvent { .. }))
        .map(JournalEvent::seq)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("no RunFailed event"))?;
    proptest::prop_assert_eq!(checkpoint.prior_seq, run_failed_seq.get());
    Ok(())
}
