#![forbid(unsafe_code)]

use std::num::NonZeroUsize;
use std::path::Path;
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

type TestResult = Result<(), String>;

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

fn single_action_workflow() -> Result<CompiledWorkflow, String> {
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
        name: Box::from("retry-action-resume"),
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

fn open_runtime(path: &Path) -> Result<(Arc<FjallJournal>, Runtime), String> {
    let journal = Arc::new(FjallJournal::open(path, None).map_err(|e| format!("open: {e}"))?);
    let shared = StorageRuntimeJournal::shared_journaled(journal.clone());
    let runtime = Runtime::new(shard_count()?, ShardConfig::default(), shared)
        .map_err(|e| format!("valid test configuration: {e}"))?;
    Ok((journal, runtime))
}

/// Drives attempt 1 to a durable RunFailed plus RetryCheckpoint, then returns
/// the checkpoint and the next sequence number. Everything is dropped on return.
fn fail_first_attempt(path: &Path, run: RunId) -> Result<(RunCheckpointV1, EventSeq), String> {
    let workflow = single_action_workflow()?;
    let contracts: Box<[ActionContract]> = Box::from([action_contract()?]);
    let (journal, mut runtime) = open_runtime(path)?;
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &workflow,
        RuntimePolicy::Strict,
        &contracts,
    )
    .map_err(|e| format!("artifact submit failed: {e}"))?;
    runtime
        .submit_direct_with_inputs_grants_and_contracts(
            run,
            workflow.clone(),
            Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
            CapabilitySet::empty(),
            contracts.clone(),
        )
        .map_err(|e| format!("submit failed: {e}"))?;
    runtime.tick_all().map_err(|e| format!("tick failed: {e}"))?;
    let ticket = pending_ticket(&runtime, run)?;
    runtime
        .fail_action(ticket, non_retryable_failure())
        .map_err(|e| format!("fail_action failed: {e}"))?;
    runtime.tick_all().map_err(|e| format!("tick failed: {e}"))?;
    let events = journal
        .events_for_run(run)
        .map_err(|e| format!("events: {e}"))?;
    let checkpoint = latest_retry_checkpoint(&events)?;
    Ok((checkpoint, next_seq_after(&events)?))
}

/// Attempt 2 is started with recover_retry and driven one tick, so its action
/// is pending. Then the process is dropped without any further work.
fn start_retry_attempt(path: &Path, run: RunId) -> Result<ActionTicket, String> {
    let (checkpoint, next_seq) = fail_first_attempt(path, run)?;
    let (_journal, mut runtime) = open_runtime(path)?;
    runtime
        .recover_retry(run, checkpoint, next_seq)
        .map_err(|e| format!("recover_retry failed: {e}"))?;
    runtime.tick_all().map_err(|e| format!("tick failed: {e}"))?;
    pending_ticket(&runtime, run)
}

#[test]
fn retry_attempt_pending_action_survives_process_restart() -> TestResult {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = dir.path().to_path_buf();
    let run = RunId::new(91_001);

    let live_ticket = start_retry_attempt(&path, run)?;
    if live_ticket.run_attempt != 2 {
        return Err(format!("expected run attempt 2, got {}", live_ticket.run_attempt));
    }

    let (_journal, mut runtime) = open_runtime(&path)?;
    runtime
        .recover_and_resume(run)
        .map_err(|e| format!("recover_and_resume failed: {e}"))?;
    runtime.tick_all().map_err(|e| format!("tick failed: {e}"))?;
    let resumed_ticket = pending_ticket(&runtime, run)?;
    if resumed_ticket != live_ticket {
        return Err(format!(
            "resumed ticket {resumed_ticket:?} differs from live ticket {live_ticket:?}"
        ));
    }
    runtime
        .complete_action_with_output(
            resumed_ticket,
            action_output(SlotValue::I64(42)).map_err(|e| e.to_string())?,
        )
        .map_err(|e| format!("complete_action failed: {e}"))?;
    runtime.tick_all().map_err(|e| format!("tick failed: {e}"))?;
    let counters = runtime.counters_snapshot();
    if counters.runs_completed != 1 || counters.runs_failed != 0 {
        return Err(format!(
            "expected completed run, got completed={} failed={}",
            counters.runs_completed, counters.runs_failed
        ));
    }
    Ok(())
}
