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

fn zero_delay_retry_action_workflow() -> Result<CompiledWorkflow, String> {
    let mut parts = retry_action_workflow()?.to_parts();
    let do_node = parts
        .nodes
        .first_mut()
        .ok_or_else(|| String::from("missing action node"))?;
    do_node.retry = Some(vb_core::workflow::CompiledRetryPolicy {
        max_attempts: 2,
        delay_ms: 0,
    });
    parts.digest = canonical_workflow_digest(&parts)?;
    CompiledWorkflow::try_from_parts(parts)
        .map_err(|e| format!("zero-delay retry workflow invalid: {e:?}"))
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

fn pending_ticket(runtime: &Runtime, run: RunId) -> Result<ActionTicket, String> {
    runtime
        .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
        .ok_or_else(|| format!("run {run:?} has no pending action ticket"))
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
fn auto_recovery_restores_zero_delay_retry_ticket_after_step_restart()
-> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(92_003);
    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let workflow =
        zero_delay_retry_action_workflow().map_err(proptest::test_runner::TestCaseError::fail)?;
    let contracts = contracts().map_err(proptest::test_runner::TestCaseError::fail)?;
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &workflow,
        RuntimePolicy::Strict,
        &contracts,
    )?;
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let mut live = Runtime::new(
        shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
        ShardConfig::default(),
        shared,
    )
    .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    live.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        CapabilitySet::empty(),
        contracts,
    )?;
    live.tick_all()?;
    let first = pending_ticket(&live, run).map_err(proptest::test_runner::TestCaseError::fail)?;
    live.fail_action(first, ActionFailureCode::Timeout.into())?;
    live.tick_all()?;

    let events = journal.events_for_run(run)?;
    let retry_rows = events
        .windows(3)
        .find(|rows| {
            matches!(
                rows,
                [
                    JournalEvent::ActionFailedEvent { attempt: 1, .. },
                    JournalEvent::StepStarted { attempt: 1, .. },
                    JournalEvent::ActionScheduledTicket { ticket, .. },
                ] if ticket.attempt == 2
            )
        })
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail(format!(
                "missing ActionFailed -> StepStarted -> attempt 2 ticket: {events:?}"
            ))
        })?;
    let JournalEvent::ActionScheduledTicket { ticket, .. } = retry_rows[2] else {
        unreachable!();
    };

    drop(live);
    drop(journal);
    let reopened = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_journaled(reopened);
    let recovered = Runtime::new(
        shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
        ShardConfig::default(),
        shared,
    )
    .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    let product = recovered.recover_product(run).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("recover_product failed: {error}"))
    })?;
    proptest::prop_assert!(
        product.is_resumable(),
        "zero-delay retry must remain resumable"
    );
    let vb_runtime::recovery::RuntimeRecoveryProduct::Resumable(product) = product else {
        return Err(proptest::test_runner::TestCaseError::fail(
            "zero-delay retry recovery was not resumable",
        ));
    };
    proptest::prop_assert_eq!(product.pending_action_ticket(), Some(ticket));
    Ok(())
}

#[test]
fn auto_recovery_does_not_resume_failed_run() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(92_004);

    let (_checkpoint, _next_seq, _old_ticket) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;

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

    let product = runtime.recover_product(run).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("recover_product failed: {e}"))
    })?;
    let resumable = product.is_resumable();

    let events_before = journal.events_for_run(run)?.len();
    let result = runtime.recover_and_resume(run);
    let tick = runtime.tick_all();
    let events_after = journal.events_for_run(run)?.len();

    proptest::prop_assert!(
        !resumable,
        "recover_product must classify a terminal failed run as CannotResume"
    );
    proptest::prop_assert!(
        matches!(product.cannot_resume_reason(), Some("terminal_state")),
        "reason must be terminal_state, got {:?}",
        product.cannot_resume_reason()
    );
    proptest::prop_assert!(
        result.is_err(),
        "recover_and_resume must reject a terminal failed run, got {result:?}"
    );
    proptest::prop_assert_eq!(tick, Ok(true));
    proptest::prop_assert_eq!(
        events_after,
        events_before,
        "automatic recovery must not mutate the journal"
    );
    Ok(())
}

#[test]
fn auto_recovery_resumes_suspended_pending_action_run() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(92_005);

    {
        let journal = Arc::new(FjallJournal::open(&path, None)?);
        let workflow =
            retry_action_workflow().map_err(proptest::test_runner::TestCaseError::fail)?;
        let contracts = contracts().map_err(proptest::test_runner::TestCaseError::fail)?;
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
                workflow,
                Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
                CapabilitySet::empty(),
                contracts,
            )
            .map_err(|e| {
                proptest::test_runner::TestCaseError::fail(format!("submit failed: {e}"))
            })?;
        runtime
            .tick_all()
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick failed: {e}")))?;
        let _ =
            pending_ticket(&runtime, run).map_err(proptest::test_runner::TestCaseError::fail)?;
    }

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let runtime = Runtime::new(
        shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
        ShardConfig::default(),
        shared,
    )
    .map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("valid test configuration: {e}"))
    })?;

    let product = runtime.recover_product(run).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("recover_product failed: {e:?}"))
    })?;
    proptest::prop_assert!(
        product.is_resumable(),
        "a suspended pending-action run must remain resumable"
    );
    Ok(())
}

#[test]
fn recover_retry_rejects_tampered_run_attempt() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(92_006);

    let (mut checkpoint, next_seq, _old_ticket) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;
    let events_before = {
        let journal = FjallJournal::open(&path, None)?;
        journal.events_for_run(run)?.len()
    };
    checkpoint.run_attempt = core::num::NonZeroU16::new(99)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("99 is non-zero"))?;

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

    let result = runtime.recover_retry(run, checkpoint, next_seq);
    proptest::prop_assert!(
        result.is_err(),
        "tampered run_attempt must be rejected, got {result:?}"
    );
    proptest::prop_assert_eq!(runtime.tick_all(), Ok(true));
    let events_after = journal.events_for_run(run)?.len();
    proptest::prop_assert_eq!(
        events_after,
        events_before,
        "rejected recover_retry must not mutate the journal"
    );
    Ok(())
}

#[test]
fn recover_retry_rejects_tampered_prior_seq() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(92_007);

    let (mut checkpoint, next_seq, _old_ticket) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;
    checkpoint.prior_seq = checkpoint
        .prior_seq
        .checked_add(7)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("prior_seq overflow"))?;

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let runtime = Runtime::new(
        shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
        ShardConfig::default(),
        shared,
    )
    .map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("valid test configuration: {e}"))
    })?;

    let result = runtime.recover_retry(run, checkpoint, next_seq);
    proptest::prop_assert!(
        result.is_err(),
        "tampered prior_seq must be rejected, got {result:?}"
    );
    Ok(())
}

#[test]
fn recover_retry_rejects_tampered_next_seq() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(92_008);

    let (checkpoint, next_seq, _old_ticket) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;
    let wrong_next_seq = EventSeq::new(
        next_seq
            .get()
            .checked_add(5)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("next_seq overflow"))?,
    );

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let runtime = Runtime::new(
        shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
        ShardConfig::default(),
        shared,
    )
    .map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("valid test configuration: {e}"))
    })?;

    let result = runtime.recover_retry(run, checkpoint, wrong_next_seq);
    proptest::prop_assert!(
        result.is_err(),
        "tampered next_seq must be rejected, got {result:?}"
    );
    Ok(())
}

#[test]
fn recover_retry_rejects_cross_run_checkpoint() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run_a = RunId::new(92_009);
    let run_b = RunId::new(92_010);

    let (checkpoint, next_seq, _old_ticket) =
        produce_failed_attempt(&path, run_a).map_err(proptest::test_runner::TestCaseError::fail)?;

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let runtime = Runtime::new(
        shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
        ShardConfig::default(),
        shared,
    )
    .map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("valid test configuration: {e}"))
    })?;

    let result = runtime.recover_retry(run_b, checkpoint, next_seq);
    proptest::prop_assert!(
        result.is_err(),
        "cross-run checkpoint must be rejected, got {result:?}"
    );
    Ok(())
}

#[test]
fn recover_retry_rejects_missing_durable_checkpoint() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run_a = RunId::new(92_011);
    let run_b = RunId::new(92_012);

    let (mut checkpoint, next_seq, _old_ticket) =
        produce_failed_attempt(&path, run_a).map_err(proptest::test_runner::TestCaseError::fail)?;
    checkpoint.run_id = run_b;

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let runtime = Runtime::new(
        shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
        ShardConfig::default(),
        shared,
    )
    .map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("valid test configuration: {e}"))
    })?;

    let result = runtime.recover_retry(run_b, checkpoint, next_seq);
    proptest::prop_assert!(
        result.is_err(),
        "a run with no durable RetryCheckpoint must be rejected, got {result:?}"
    );
    Ok(())
}

#[test]
fn recover_retry_rejects_stale_checkpoint_but_accepts_current()
-> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(92_013);

    let (checkpoint_1, next_seq_1, _old_ticket) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    let (checkpoint_2, next_seq_2) = {
        let mut runtime = recover_and_schedule(&path, run, checkpoint_1.clone(), next_seq_1)
            .map_err(proptest::test_runner::TestCaseError::fail)?;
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
        drop(runtime);

        let journal = Arc::new(FjallJournal::open(&path, None)?);
        let events = journal.events_for_run(run)?;
        let checkpoint =
            latest_retry_checkpoint(&events).map_err(proptest::test_runner::TestCaseError::fail)?;
        let next_seq =
            next_seq_after(&events).map_err(proptest::test_runner::TestCaseError::fail)?;
        (checkpoint, next_seq)
    };
    proptest::prop_assert_eq!(checkpoint_2.run_attempt.get(), 3);

    {
        let journal = Arc::new(FjallJournal::open(&path, None)?);
        let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
        let runtime = Runtime::new(
            shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
            ShardConfig::default(),
            shared,
        )
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("valid test configuration: {e}"))
        })?;
        let result = runtime.recover_retry(run, checkpoint_1, next_seq_1);
        proptest::prop_assert!(
            result.is_err(),
            "stale checkpoint must be rejected, got {result:?}"
        );
    }

    {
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
            .recover_retry(run, checkpoint_2, next_seq_2)
            .map_err(|e| {
                proptest::test_runner::TestCaseError::fail(format!("recover_retry failed: {e}"))
            })?;
        runtime
            .tick_all()
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick failed: {e}")))?;
        let ticket =
            pending_ticket(&runtime, run).map_err(proptest::test_runner::TestCaseError::fail)?;
        proptest::prop_assert_eq!(
            ticket.step,
            StepIdx::ZERO,
            "current checkpoint must re-drive the failed step"
        );
    }
    Ok(())
}

#[test]
fn recover_retry_rejects_already_consumed_checkpoint() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(92_016);

    let (checkpoint, next_seq, _old_ticket) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    {
        let mut runtime = recover_and_schedule(&path, run, checkpoint.clone(), next_seq)
            .map_err(proptest::test_runner::TestCaseError::fail)?;
        let ticket =
            pending_ticket(&runtime, run).map_err(proptest::test_runner::TestCaseError::fail)?;
        runtime
            .complete_action_with_output(
                ticket,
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
    }

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let runtime = Runtime::new(
        shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
        ShardConfig::default(),
        shared,
    )
    .map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("valid test configuration: {e}"))
    })?;

    let events_before = journal.events_for_run(run)?.len();
    let result = runtime.recover_retry(run, checkpoint, next_seq);
    proptest::prop_assert!(
        result.is_err(),
        "already-consumed checkpoint must be rejected, got {result:?}"
    );
    let events_after = journal.events_for_run(run)?.len();
    proptest::prop_assert_eq!(
        events_after,
        events_before,
        "rejected consumed checkpoint must not mutate the journal"
    );
    Ok(())
}

#[test]
fn shared_strict_journal_persists_each_append() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
    let run = RunId::new(92_014);
    let workflow = WorkflowDigest::from_bytes([42; 32]);

    shared
        .append_sequenced(
            vb_runtime::journal::RuntimeJournalEvent::RunSubmitted { run, workflow },
            EventSeq::new(0),
        )
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("strict append failed: {e}"))
        })?;

    let events = journal.events_for_run(run)?;
    proptest::prop_assert_eq!(events.len(), 1, "strict append must be immediately durable");
    let event = events.first().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail(
            "strict append must produce exactly one durable event",
        )
    })?;
    proptest::prop_assert!(
        matches!(
            event,
            JournalEvent::RunAccepted { run: r, seq, workflow: w }
                if *r == run && *seq == EventSeq::new(0) && *w == workflow
        ),
        "assertion failed: {}",
        stringify!(matches!(
            event,
            JournalEvent::RunAccepted { run: r, seq, workflow: w }
                if *r == run && *seq == EventSeq::new(0) && *w == workflow
        ))
    );
    Ok(())
}

#[path = "durable_retry_boundary/zero_delay.rs"]
mod zero_delay;
