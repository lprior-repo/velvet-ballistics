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
    let contracts = Box::from([action_contract()?]);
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

#[test]
fn b_independent_verify_strict_durability_barrier() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(93_001);

    let (checkpoint, next_seq, _) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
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
    runtime.tick_all().map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("tick failed after recover_retry: {e}"))
    })?;

    if let Some(t) = runtime.lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get())) {
        let output = action_output(SlotValue::I64(42))
            .map_err(proptest::test_runner::TestCaseError::fail)?;
        runtime
            .complete_action_with_output(t, output)
            .map_err(|e| {
                proptest::test_runner::TestCaseError::fail(format!("complete_action failed: {e}"))
            })?;
    }
    runtime
        .tick_all()
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick_all failed: {e}")))?;

    let events = journal.events_for_run(run).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("events_for_run failed: {e}"))
    })?;
    let last = events
        .last()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("no last event"))?;
    proptest::prop_assert!(
        matches!(last, JournalEvent::RunFinished { .. }),
        "Run should be finished after retry completion"
    );

    let events2 = journal.events_for_run(run).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("events_for_run failed: {e}"))
    })?;
    proptest::prop_assert!(
        events2
            .iter()
            .any(|e| matches!(e, JournalEvent::RunFinished { .. })),
        "RunFinished must be visible in journal (SyncAll barrier)"
    );
    proptest::prop_assert_eq!(
        events.len(),
        events2.len(),
        "Event count must match (durability)"
    );
    Ok(())
}

#[test]
fn c_independent_multiple_auto_recovery_calls() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(93_002);

    let (_checkpoint, _next_seq, _old_ticket) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;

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

    let events_before = journal
        .events_for_run(run)
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("events_for_run failed: {e}"))
        })?
        .len();

    for i in 0..3 {
        let product = runtime.recover_product(run).map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("recover_product failed: {e}"))
        })?;
        proptest::prop_assert!(
            !product.is_resumable(),
            "Attempt {}: run should still be CannotResume",
            i
        );
        let result = runtime.recover_and_resume(run);
        proptest::prop_assert!(
            result.is_err(),
            "Attempt {}: recover_and_resume should fail",
            i
        );
    }

    let events_after = journal
        .events_for_run(run)
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("events_for_run failed: {e}"))
        })?
        .len();

    proptest::prop_assert_eq!(
        events_before,
        events_after,
        "Journal must not have mutated after 3 failed recovery attempts"
    );
    Ok(())
}

#[test]
fn c_independent_suspended_run_still_recovers() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(93_003);

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let workflow = retry_action_workflow().map_err(proptest::test_runner::TestCaseError::fail)?;
    let contracts =
        Box::from([action_contract().map_err(proptest::test_runner::TestCaseError::fail)?]);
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
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("submit failed: {e}")))?;
    runtime
        .tick_all()
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick failed: {e}")))?;

    let _ticket =
        pending_ticket(&runtime, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    let product = runtime.recover_product(run).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("recover_product failed: {e}"))
    })?;
    proptest::prop_assert!(
        product.is_resumable(),
        "Suspended run without terminal event should be resumable"
    );
    Ok(())
}

#[test]
fn d_independent_consumed_checkpoint_reuse_rejected() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(93_004);

    let (checkpoint, next_seq, _) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
    let mut runtime = Runtime::new(
        shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
        ShardConfig::default(),
        shared,
    )
    .map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("valid test configuration: {e}"))
    })?;

    runtime
        .recover_retry(run, checkpoint.clone(), next_seq)
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("first recover_retry failed: {e}"))
        })?;
    runtime.tick_all().map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("tick failed after first retry: {e}"))
    })?;

    if let Some(t) = runtime.lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get())) {
        let output = action_output(SlotValue::I64(42))
            .map_err(proptest::test_runner::TestCaseError::fail)?;
        runtime
            .complete_action_with_output(t, output)
            .map_err(|e| {
                proptest::test_runner::TestCaseError::fail(format!("complete_action failed: {e}"))
            })?;
    }
    runtime
        .tick_all()
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick_all failed: {e}")))?;

    let result = runtime.recover_retry(run, checkpoint, next_seq);
    proptest::prop_assert!(
        result.is_err(),
        "Re-using consumed checkpoint should be rejected"
    );

    let events = journal.events_for_run(run).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("events_for_run failed: {e}"))
    })?;
    let last = events
        .last()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("no last event"))?;
    proptest::prop_assert!(
        matches!(last, JournalEvent::RunFinished { .. }),
        "Journal should still end with RunFinished (no mutation from failed retry); last event: {last:?}"
    );
    Ok(())
}

#[test]
fn d_independent_cross_run_checkpoint_rejected() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run1 = RunId::new(93_005);
    let run2 = RunId::new(93_006);

    let (checkpoint, next_seq, _) =
        produce_failed_attempt(&path, run1).map_err(proptest::test_runner::TestCaseError::fail)?;

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
    let runtime = Runtime::new(
        shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
        ShardConfig::default(),
        shared,
    )
    .map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("valid test configuration: {e}"))
    })?;

    let result = runtime.recover_retry(run2, checkpoint, next_seq);
    proptest::prop_assert_eq!(
        result,
        Err(vb_runtime::RuntimeError::Recovery {
            error: "retry checkpoint run identity mismatch".to_owned()
        })
    );

    let events = journal.events_for_run(run2).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("events_for_run failed: {e}"))
    })?;
    proptest::prop_assert!(
        events.is_empty(),
        "run2 journal should be empty after failed retry"
    );
    Ok(())
}

#[test]
fn d_independent_wrong_prior_seq_rejected() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(93_007);

    let (checkpoint, next_seq, _) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    let mut tampered = checkpoint;
    tampered.prior_seq = tampered.prior_seq.checked_sub(1).ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("prior_seq must be > 0 for tampering")
    })?;

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
    let runtime = Runtime::new(
        shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
        ShardConfig::default(),
        shared,
    )
    .map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("valid test configuration: {e}"))
    })?;

    let result = runtime.recover_retry(run, tampered, next_seq);
    proptest::prop_assert!(
        result.is_err(),
        "Checkpoint with wrong prior_seq should be rejected"
    );
    Ok(())
}

#[test]
fn d_independent_wrong_run_attempt_rejected() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(93_008);

    let (checkpoint, next_seq, _) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    let mut tampered = checkpoint;
    let wrong_attempt = std::num::NonZeroU16::new(99)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("99 must be nonzero"))?;
    tampered.run_attempt = wrong_attempt;

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
    let runtime = Runtime::new(
        shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
        ShardConfig::default(),
        shared,
    )
    .map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("valid test configuration: {e}"))
    })?;

    let result = runtime.recover_retry(run, tampered, next_seq);
    proptest::prop_assert!(
        result.is_err(),
        "Checkpoint with wrong run_attempt should be rejected"
    );
    Ok(())
}

#[test]
fn d_independent_valid_retry_still_works() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(93_009);

    let (checkpoint, next_seq, _) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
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
    runtime.tick_all().map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("tick failed after recover_retry: {e}"))
    })?;

    let t = runtime
        .lookup_pending_action_ticket(run, u64::from(StepIdx::ZERO.get()))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("No pending ticket after recover_retry")
        })?;
    let output =
        action_output(SlotValue::I64(42)).map_err(proptest::test_runner::TestCaseError::fail)?;
    runtime
        .complete_action_with_output(t, output)
        .map_err(|e| {
            proptest::test_runner::TestCaseError::fail(format!("complete_action failed: {e}"))
        })?;
    runtime
        .tick_all()
        .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("tick_all failed: {e}")))?;

    let events = journal.events_for_run(run).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("events_for_run failed: {e}"))
    })?;
    let last = events
        .last()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("no last event"))?;
    proptest::prop_assert!(
        matches!(last, JournalEvent::RunFinished { .. }),
        "Run should complete after valid retry; last event: {last:?}"
    );
    Ok(())
}

#[test]
fn cross_independent_no_mutation_on_rejected_retry() -> proptest::test_runner::TestCaseResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(93_010);

    let (checkpoint, next_seq, _) =
        produce_failed_attempt(&path, run).map_err(proptest::test_runner::TestCaseError::fail)?;

    let journal = Arc::new(FjallJournal::open(&path, None)?);
    let shared = StorageRuntimeJournal::shared_strict(journal.clone());
    let runtime = Runtime::new(
        shard_count().map_err(proptest::test_runner::TestCaseError::fail)?,
        ShardConfig::default(),
        shared,
    )
    .map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("valid test configuration: {e}"))
    })?;

    let events_before = journal.events_for_run(run).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("events_for_run failed: {e}"))
    })?;

    let tampered_attempt = {
        let mut c = checkpoint.clone();
        c.run_attempt = std::num::NonZeroU16::new(99)
            .ok_or_else(|| proptest::test_runner::TestCaseError::fail("99 must be nonzero"))?;
        c
    };
    let result1 = runtime.recover_retry(run, tampered_attempt, next_seq);
    proptest::prop_assert_eq!(
        result1,
        Err(vb_runtime::RuntimeError::Recovery {
            error: "retry checkpoint does not match durable RetryCheckpoint evidence".to_owned()
        })
    );

    let tampered_prior = {
        let mut c = checkpoint.clone();
        c.prior_seq = checkpoint.prior_seq.checked_sub(1).ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("prior_seq must be > 0 for tampering")
        })?;
        c
    };
    let result2 = runtime.recover_retry(run, tampered_prior, next_seq);
    proptest::prop_assert_eq!(
        result2,
        Err(vb_runtime::RuntimeError::Recovery {
            error: "retry checkpoint does not match durable RetryCheckpoint evidence".to_owned()
        })
    );

    let events_after = journal.events_for_run(run).map_err(|e| {
        proptest::test_runner::TestCaseError::fail(format!("events_for_run failed: {e}"))
    })?;

    proptest::prop_assert_eq!(
        events_before.len(),
        events_after.len(),
        "Journal must be identical after rejected retry attempts"
    );

    for (i, (before, after)) in events_before.iter().zip(events_after.iter()).enumerate() {
        proptest::prop_assert_eq!(
            before.seq().get(),
            after.seq().get(),
            "Event {} seq must match",
            i
        );
    }
    Ok(())
}
