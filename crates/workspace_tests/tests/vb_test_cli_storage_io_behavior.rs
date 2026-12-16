use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

use std::sync::Arc;
use vb_core::RunId;
use vb_core::ids::{ActionId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::value::ConstValue;
use vb_core::workflow::{
    CompiledNodeKind, CompiledWorkflow, ResourceContract, WorkflowParts, node,
};
use vb_ipc::server::WorkflowResolutionError;
use vb_storage::{
    CompiledIrRecord, EventSeq, FjallJournal, JournalEvent,
    recovery::{ActionReplayTracker, extract_terminal, recover_full_journal},
};

fn test_tempdir() -> std::result::Result<tempfile::TempDir, Box<dyn std::error::Error>> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/vb-cli-storage-io-tests-tmp");
    std::fs::create_dir_all(&root)
        .map_err(|error| format!("test tmp dir must exist: {error:?}"))?;
    Ok(tempfile::Builder::new()
        .prefix("vb-cli-storage-io-")
        .tempdir_in(root)
        .map_err(|error| format!("tempdir must be available: {error:?}"))?)
}

fn dummy_digest() -> WorkflowDigest {
    WorkflowDigest::from_bytes([0xAB_u8; 32])
}

fn make_run_id(v: u64) -> RunId {
    RunId::new(v)
}

fn make_event_seq(v: u64) -> EventSeq {
    EventSeq::new(v)
}

fn make_step_idx(v: u16) -> StepIdx {
    StepIdx::new(v)
}

fn make_slot_idx(v: u16) -> SlotIdx {
    SlotIdx::new(v)
}

fn make_action_id(v: u16) -> ActionId {
    ActionId::new(v)
}

fn finish_workflow() -> Option<CompiledWorkflow> {
    let set_const = node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: vb_core::ids::ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let finish = node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        input_slots: Box::new([]),
        name: Box::from("finish"),
        digest: WorkflowDigest::from_bytes([9; 32]),
        nodes: Box::from([set_const, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::Bool(true)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        resource_contract: ResourceContract::DEFAULT,
        step_names: Box::default(),
    };
    CompiledWorkflow::try_from_parts(parts).ok()
}

fn raw_payload_digest(bytes: &[u8]) -> WorkflowDigest {
    WorkflowDigest::from_bytes(blake3::hash(bytes).into())
}

fn raw_compiled_ir_record(ir: Vec<u8>) -> CompiledIrRecord {
    let digest = raw_payload_digest(&ir);
    CompiledIrRecord { digest, ir }
}

fn accepted_artifact_record(
    compiled: &CompiledWorkflow,
) -> std::result::Result<CompiledIrRecord, Box<dyn std::error::Error>> {
    let parts = compiled.to_parts();
    let ir = postcard::to_allocvec(&parts)
        .map_err(|error| format!("workflow parts must encode: {error:?}"))?;
    let zero = WorkflowDigest::from_bytes([0; 32]);
    let mut artifact = vb_storage::AcceptedArtifact {
        digest: zero,
        source_digest: compiled.digest(),
        policy_digest: vb_storage::admission::compute_policy_digest(compiled)
            .map_err(|error| format!("policy digest must encode: {error:?}"))?,
        ir,
        verification: vb_storage::VerificationProof::new(
            zero,
            vb_runtime::admission::REQUIRED_GATE_COUNT,
            true,
        ),
        accepted_at_seq: EventSeq::ZERO,
        required_capabilities: Box::new([]),
        action_contracts: Box::new([]),
        artifact_version: vb_storage::compat::CURRENT_IR_VERSION,
    };
    let digest = vb_storage::admission::accepted_artifact_digest(&artifact)
        .map_err(|error| format!("accepted artifact digest must encode: {error:?}"))?;
    artifact.digest = digest;
    artifact.verification.digest = digest;
    let ir = postcard::to_allocvec(&artifact)
        .map_err(|error| format!("accepted artifact must encode: {error:?}"))?;
    Ok(CompiledIrRecord { digest, ir })
}

struct TestStorageResolver {
    journal: Arc<FjallJournal>,
}

impl TestStorageResolver {
    fn new(journal: FjallJournal) -> Self {
        Self {
            journal: Arc::new(journal),
        }
    }

    fn resolve_workflow(
        &mut self,
        digest: WorkflowDigest,
    ) -> Result<CompiledWorkflow, WorkflowResolutionError> {
        let record = self.compiled_record_for_digest(digest)?;
        self.decode_compiled_record(&record, digest)
    }

    fn compiled_record_for_digest(
        &self,
        digest: WorkflowDigest,
    ) -> Result<CompiledIrRecord, WorkflowResolutionError> {
        match self.journal.compiled_ir(digest) {
            Ok(Some(record)) => Ok(record),
            Ok(None) => match self.journal.compiled_ir_for_source_digest(digest) {
                Ok(Some(record)) => Ok(record),
                Ok(None) => Err(WorkflowResolutionError::NotFound),
                Err(_) => Err(WorkflowResolutionError::InvalidArtifact),
            },
            Err(_) => Err(WorkflowResolutionError::InvalidArtifact),
        }
    }

    fn decode_compiled_record(
        &self,
        record: &CompiledIrRecord,
        requested: WorkflowDigest,
    ) -> Result<CompiledWorkflow, WorkflowResolutionError> {
        if raw_payload_digest(record.ir.as_slice()) == record.digest {
            return Self::decode_workflow_parts(record.ir.as_slice());
        }

        let artifact = postcard::from_bytes::<vb_storage::AcceptedArtifact>(record.ir.as_slice())
            .map_err(|_| WorkflowResolutionError::InvalidArtifact)?;
        let artifact_digest = vb_storage::admission::accepted_artifact_digest(&artifact)
            .map_err(|_| WorkflowResolutionError::InvalidArtifact)?;
        let digest_matches = artifact.digest == record.digest
            && artifact.verification.digest == record.digest
            && artifact_digest == record.digest;
        let lookup_matches = record.digest == requested || artifact.source_digest == requested;
        if !(digest_matches && lookup_matches) {
            return Err(WorkflowResolutionError::InvalidArtifact);
        }

        Self::decode_workflow_parts(artifact.ir.as_slice())
    }

    fn decode_workflow_parts(bytes: &[u8]) -> Result<CompiledWorkflow, WorkflowResolutionError> {
        let parts = postcard::from_bytes::<WorkflowParts>(bytes)
            .map_err(|_| WorkflowResolutionError::InvalidArtifact)?;
        CompiledWorkflow::try_from_parts(parts)
            .map_err(|_| WorkflowResolutionError::InvalidArtifact)
    }
}

fn event_name(event: &JournalEvent) -> &'static str {
    match event {
        JournalEvent::RunAccepted { .. } => "RunAccepted",
        JournalEvent::StepStarted { .. } => "StepStarted",
        JournalEvent::StepSucceeded { .. } => "StepSucceeded",
        JournalEvent::ActionScheduled { .. } => "ActionScheduled",
        JournalEvent::ActionCompletedEvent { .. } => "ActionCompleted",
        JournalEvent::ActionFailedEvent { .. } => "ActionFailed",
        JournalEvent::SlotWrittenEvent { .. } => "SlotWritten",
        JournalEvent::WaitScheduledEvent { .. } => "WaitScheduled",
        JournalEvent::AskScheduledEvent { .. } => "AskScheduled",
        JournalEvent::AskAnsweredEvent { .. } => "AskAnswered",
        JournalEvent::RetryScheduledEvent { .. } => "RetryScheduled",
        JournalEvent::RunCancelled { .. } => "RunCancelled",
        JournalEvent::RunFinished { .. } => "RunFinished",
        JournalEvent::RunFailedEvent { .. } => "RunFailed",
        JournalEvent::RunResumed { .. } => "RunResumed",
        JournalEvent::RunRetried { .. } => "RunRetried",
        JournalEvent::RunAnswered { .. } => "RunAnswered",
        JournalEvent::RunAdmission { .. } => "RunAdmission",
        _ => "Unknown",
    }
}

#[test]
fn inspect_returns_running_for_incomplete_run()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let run = make_run_id(1);
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::StepStarted {
            run,
            seq: make_event_seq(1),
            step: make_step_idx(0),
            attempt: 1,
        },
    ];

    journal
        .append_strict_batch(&events)
        .map_err(|error| format!("events must append: {error:?}"))?;

    drop(journal);
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must reopen: {error:?}"))?;

    let result = journal.events_for_run(run);
    ensure!(result.is_ok(), "events_for_run must succeed")?;
    let events = result.map_err(|error| format!("events ok: {error:?}"))?;

    let terminal = events.last();
    ensure!(
        !matches!(
            terminal,
            Some(JournalEvent::RunFinished { .. })
                | Some(JournalEvent::RunFailedEvent { .. })
                | Some(JournalEvent::RunCancelled { .. })
        ),
        "incomplete run must not have terminal event"
    )?;

    Ok(())
}

#[test]
fn inspect_returns_finished_for_completed_run()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let run = make_run_id(1);
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::RunFinished {
            run,
            seq: make_event_seq(1),
            result: make_slot_idx(0),
            attempt: 1,
        },
    ];

    journal
        .append_strict_batch(&events)
        .map_err(|error| format!("events must append: {error:?}"))?;

    drop(journal);
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must reopen: {error:?}"))?;

    let result = journal.events_for_run(run);
    ensure!(result.is_ok(), "events_for_run must succeed")?;
    let events = result.map_err(|error| format!("events ok: {error:?}"))?;

    let terminal = events.last();
    ensure!(
        matches!(terminal, Some(JournalEvent::RunFinished { .. })),
        "completed run must have RunFinished terminal"
    )?;

    Ok(())
}

#[test]
fn inspect_returns_failed_for_failed_run() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let run = make_run_id(1);
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::RunFailedEvent {
            run,
            seq: make_event_seq(1),
            attempt: 1,
        },
    ];

    journal
        .append_strict_batch(&events)
        .map_err(|error| format!("events must append: {error:?}"))?;

    drop(journal);
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must reopen: {error:?}"))?;

    let result = journal.events_for_run(run);
    ensure!(result.is_ok(), "events_for_run must succeed")?;
    let events = result.map_err(|error| format!("events ok: {error:?}"))?;

    let terminal = events.last();
    ensure!(
        matches!(terminal, Some(JournalEvent::RunFailedEvent { .. })),
        "failed run must have RunFailedEvent terminal"
    )?;

    Ok(())
}

#[test]
fn inspect_returns_cancelled_for_cancelled_run()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let run = make_run_id(1);
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::RunCancelled {
            run,
            seq: make_event_seq(1),
            attempt: 1,
            reason: Some("user requested".to_string()),
        },
    ];

    journal
        .append_strict_batch(&events)
        .map_err(|error| format!("events must append: {error:?}"))?;

    drop(journal);
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must reopen: {error:?}"))?;

    let result = journal.events_for_run(run);
    ensure!(result.is_ok(), "events_for_run must succeed")?;
    let events = result.map_err(|error| format!("events ok: {error:?}"))?;

    let terminal = events.last();
    ensure!(
        matches!(terminal, Some(JournalEvent::RunCancelled { .. })),
        "cancelled run must have RunCancelled terminal"
    )?;

    Ok(())
}

#[test]
fn inspect_returns_empty_for_nonexistent_run() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let result = journal.events_for_run(make_run_id(999));
    ensure!(
        result.is_ok(),
        "events_for_run must succeed for missing run"
    )?;
    let events = result.map_err(|error| format!("events ok: {error:?}"))?;
    ensure!(events.is_empty(), "missing run must return empty events")?;

    Ok(())
}

#[test]
fn inspect_returns_correct_event_count() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let run = make_run_id(1);
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::StepStarted {
            run,
            seq: make_event_seq(1),
            step: make_step_idx(0),
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: make_event_seq(2),
            step: make_step_idx(0),
            output: make_slot_idx(0),
        },
        JournalEvent::RunFinished {
            run,
            seq: make_event_seq(3),
            result: make_slot_idx(0),
            attempt: 1,
        },
    ];

    journal
        .append_strict_batch(&events)
        .map_err(|error| format!("events must append: {error:?}"))?;

    let result = journal.events_for_run(run);
    ensure!(result.is_ok(), "events_for_run must succeed")?;
    let fetched = result.map_err(|error| format!("events ok: {error:?}"))?;
    try_assert_eq!(fetched.len(), 4, "must return all 4 events")?;

    Ok(())
}

#[test]
fn replay_recovers_all_events() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let run = make_run_id(1);
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::StepStarted {
            run,
            seq: make_event_seq(1),
            step: make_step_idx(0),
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: make_event_seq(2),
            step: make_step_idx(0),
            output: make_slot_idx(0),
        },
        JournalEvent::RunFinished {
            run,
            seq: make_event_seq(3),
            result: make_slot_idx(0),
            attempt: 1,
        },
    ];

    journal
        .append_strict_batch(&events)
        .map_err(|error| format!("events must append: {error:?}"))?;

    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);
    ensure!(result.is_ok(), "recover_full_journal must succeed")?;
    let recovered = result.map_err(|error| format!("recover ok: {error:?}"))?;
    try_assert_eq!(recovered.len(), 4, "must recover all 4 events")?;

    Ok(())
}

#[test]
fn replay_extracts_terminal_event() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let run = make_run_id(1);
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::RunFinished {
            run,
            seq: make_event_seq(1),
            result: make_slot_idx(0),
            attempt: 1,
        },
    ];

    journal
        .append_strict_batch(&events)
        .map_err(|error| format!("events must append: {error:?}"))?;

    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);
    ensure!(result.is_ok(), "recover_full_journal must succeed")?;
    let recovered = result.map_err(|error| format!("recover ok: {error:?}"))?;

    let terminal = extract_terminal(&recovered);
    ensure!(terminal.is_some(), "terminal event must be extracted")?;
    ensure!(
        matches!(terminal, Some(JournalEvent::RunFinished { .. })),
        "terminal must be RunFinished"
    )?;

    Ok(())
}

#[test]
fn replay_fails_for_nonexistent_run() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, make_run_id(999), &mut tracker, &[], &[]);
    ensure!(
        result.is_err(),
        "recover_full_journal must fail for missing run"
    )?;

    Ok(())
}

#[test]
fn replay_terminal_none_for_incomplete_run() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let run = make_run_id(1);
    let events = vec![JournalEvent::RunAccepted {
        run,
        seq: make_event_seq(0),
        workflow: dummy_digest(),
    }];

    journal
        .append_strict_batch(&events)
        .map_err(|error| format!("events must append: {error:?}"))?;

    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);
    ensure!(result.is_ok(), "recover_full_journal must succeed")?;
    let recovered = result.map_err(|error| format!("recover ok: {error:?}"))?;

    let terminal = extract_terminal(&recovered);
    ensure!(terminal.is_none(), "incomplete run must have no terminal")?;

    Ok(())
}

#[test]
fn replay_terminal_returns_last_terminal() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let run = make_run_id(1);
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::RunFailedEvent {
            run,
            seq: make_event_seq(1),
            attempt: 1,
        },
    ];

    journal
        .append_strict_batch(&events)
        .map_err(|error| format!("events must append: {error:?}"))?;

    let mut tracker = ActionReplayTracker::new();
    let result = recover_full_journal(&journal, run, &mut tracker, &[], &[]);
    ensure!(result.is_ok(), "recover_full_journal must succeed")?;
    let recovered = result.map_err(|error| format!("recover ok: {error:?}"))?;

    let terminal = extract_terminal(&recovered);
    ensure!(
        matches!(terminal, Some(JournalEvent::RunFailedEvent { seq, .. }) if seq.get() == 1),
        "terminal must be the last RunFailedEvent with seq 1"
    )?;

    Ok(())
}

#[test]
fn events_for_run_returns_ascending_sequences()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let run = make_run_id(1);
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::StepStarted {
            run,
            seq: make_event_seq(1),
            step: make_step_idx(0),
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: make_event_seq(2),
            step: make_step_idx(0),
            output: make_slot_idx(0),
        },
        JournalEvent::RunFinished {
            run,
            seq: make_event_seq(3),
            result: make_slot_idx(0),
            attempt: 1,
        },
    ];

    journal
        .append_strict_batch(&events)
        .map_err(|error| format!("events must append: {error:?}"))?;

    let result = journal.events_for_run(run);
    ensure!(result.is_ok(), "events_for_run must succeed")?;
    let fetched = result.map_err(|error| format!("events ok: {error:?}"))?;

    let mut prev_seq: Option<u64> = None;
    for (i, event) in fetched.iter().enumerate() {
        let seq = event.seq().get();
        if let Some(prev) = prev_seq {
            ensure!(
                seq > prev,
                "sequence {} at index {} must be greater than previous {}",
                seq,
                i,
                prev
            )?;
        }
        prev_seq = Some(seq);
    }

    Ok(())
}

#[test]
fn events_for_run_returns_empty_for_run_without_events()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let run_a = make_run_id(1);
    journal
        .append_strict_batch(&[JournalEvent::RunAccepted {
            run: run_a,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        }])
        .map_err(|error| format!("event must append: {error:?}"))?;

    let result = journal.events_for_run(make_run_id(2));
    ensure!(result.is_ok(), "events_for_run must succeed for empty run")?;
    let events = result.map_err(|error| format!("events ok: {error:?}"))?;
    ensure!(events.is_empty(), "empty run must return empty vec")?;

    Ok(())
}

#[test]
fn journal_events_persist_after_reopen() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let path = dir.path().to_path_buf();

    {
        let journal = FjallJournal::open(&path, None)
            .map_err(|error| format!("journal must open: {error:?}"))?;
        let run = make_run_id(1);
        journal
            .append_strict_batch(&[JournalEvent::RunAccepted {
                run,
                seq: make_event_seq(0),
                workflow: dummy_digest(),
            }])
            .map_err(|error| format!("event must append: {error:?}"))?;
    }

    {
        let journal = FjallJournal::open(&path, None)
            .map_err(|error| format!("journal must reopen: {error:?}"))?;
        let result = journal.events_for_run(make_run_id(1));
        ensure!(result.is_ok(), "events must be readable after reopen")?;
        let events = result.map_err(|error| format!("events ok: {error:?}"))?;
        try_assert_eq!(events.len(), 1, "one event must persist")?;
    }

    Ok(())
}

#[test]
fn journal_rejects_duplicate_event() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let run = make_run_id(1);
    let event = JournalEvent::RunAccepted {
        run,
        seq: make_event_seq(0),
        workflow: dummy_digest(),
    };

    journal
        .append_strict_batch(std::slice::from_ref(&event))
        .map_err(|error| format!("first append must succeed: {error:?}"))?;

    let result = journal.append_strict_batch(&[event]);
    ensure!(result.is_err(), "duplicate event must be rejected")?;

    Ok(())
}

#[test]
fn journal_handles_multiple_runs_independently()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let run_a = make_run_id(1);
    let run_b = make_run_id(2);

    journal
        .append_strict_batch(&[JournalEvent::RunAccepted {
            run: run_a,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        }])
        .map_err(|error| format!("run A event must append: {error:?}"))?;

    journal
        .append_strict_batch(&[JournalEvent::RunAccepted {
            run: run_b,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        }])
        .map_err(|error| format!("run B event must append: {error:?}"))?;

    let result_a = journal.events_for_run(run_a);
    let result_b = journal.events_for_run(run_b);

    ensure!(result_a.is_ok(), "run A events must be readable")?;
    ensure!(result_b.is_ok(), "run B events must be readable")?;

    try_assert_eq!(
        result_a.map_err(|error| format!("a ok: {error:?}"))?.len(),
        1,
        "run A must have 1 event"
    )?;
    try_assert_eq!(
        result_b.map_err(|error| format!("b ok: {error:?}"))?.len(),
        1,
        "run B must have 1 event"
    )?;

    Ok(())
}

#[test]
fn event_name_returns_correct_static_strings() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let events = [
        (
            JournalEvent::RunAccepted {
                run: make_run_id(1),
                seq: make_event_seq(0),
                workflow: dummy_digest(),
            },
            "RunAccepted",
        ),
        (
            JournalEvent::StepStarted {
                run: make_run_id(1),
                seq: make_event_seq(1),
                step: make_step_idx(0),
                attempt: 1,
            },
            "StepStarted",
        ),
        (
            JournalEvent::StepSucceeded {
                run: make_run_id(1),
                seq: make_event_seq(2),
                step: make_step_idx(0),
                output: make_slot_idx(0),
            },
            "StepSucceeded",
        ),
        (
            JournalEvent::ActionScheduled {
                run: make_run_id(1),
                seq: make_event_seq(3),
                step: make_step_idx(0),
                action: make_action_id(1),
                attempt: 1,
            },
            "ActionScheduled",
        ),
        (
            JournalEvent::ActionCompletedEvent {
                run: make_run_id(1),
                seq: make_event_seq(4),
                step: make_step_idx(0),
                action: make_action_id(1),
                attempt: 1,
            },
            "ActionCompleted",
        ),
        (
            JournalEvent::ActionFailedEvent {
                run: make_run_id(1),
                seq: make_event_seq(5),
                step: make_step_idx(0),
                action: make_action_id(1),
                attempt: 1,
            },
            "ActionFailed",
        ),
        (
            JournalEvent::RunFinished {
                run: make_run_id(1),
                seq: make_event_seq(6),
                result: make_slot_idx(0),
                attempt: 1,
            },
            "RunFinished",
        ),
        (
            JournalEvent::RunFailedEvent {
                run: make_run_id(1),
                seq: make_event_seq(7),
                attempt: 1,
            },
            "RunFailed",
        ),
        (
            JournalEvent::RunCancelled {
                run: make_run_id(1),
                seq: make_event_seq(8),
                attempt: 1,
                reason: None,
            },
            "RunCancelled",
        ),
    ];

    for (event, expected_name) in events {
        let name = event_name(&event);
        try_assert_eq!(
            name,
            expected_name,
            "event_name must return '{}' for {:?}",
            expected_name,
            event
        )?;
    }

    Ok(())
}

#[test]
fn journal_open_fails_for_missing_directory() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    // A path below a regular file cannot be created by any user, root included.
    let dir = test_tempdir()?;
    let blocker = dir.path().join("not-a-directory");
    std::fs::write(&blocker, b"")?;
    let result = FjallJournal::open(blocker.join("journal"), None);
    ensure!(
        result.is_err(),
        "journal open must fail for missing directory"
    )?;

    Ok(())
}

#[test]
fn resolver_returns_not_found_for_unknown_digest()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let mut resolver = TestStorageResolver::new(journal);

    let result = resolver.resolve_workflow(dummy_digest());
    ensure!(
        matches!(result, Err(WorkflowResolutionError::NotFound)),
        "unknown digest must return NotFound"
    )?;

    Ok(())
}

#[test]
fn resolver_loads_compiled_ir_when_present() -> std::result::Result<(), Box<dyn std::error::Error>>
{
    let compiled = finish_workflow();
    ensure!(compiled.is_some(), "test workflow must compile")?;

    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    if let Some(compiled) = compiled {
        let record = accepted_artifact_record(&compiled)?;
        journal
            .put_compiled_ir(&record)
            .map_err(|error| format!("put_compiled_ir must succeed: {error:?}"))?;

        drop(journal);

        let journal = FjallJournal::open(dir.path(), None)
            .map_err(|error| format!("journal must reopen: {error:?}"))?;
        let mut resolver = TestStorageResolver::new(journal);

        let result = resolver.resolve_workflow(compiled.digest());
        ensure!(result.is_ok(), "resolver must load compiled IR")?;
        try_assert_eq!(
            result.map_err(|error| format!("ok: {error:?}"))?.digest(),
            compiled.digest()
        )?;
    }

    Ok(())
}

#[test]
fn resolver_returns_invalid_artifact_for_corrupted_ir()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let record = raw_compiled_ir_record(vec![0xDE, 0xAD, 0xBE, 0xEF]);
    journal
        .put_compiled_ir(&record)
        .map_err(|error| format!("put_compiled_ir must succeed: {error:?}"))?;

    drop(journal);

    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must reopen: {error:?}"))?;
    let mut resolver = TestStorageResolver::new(journal);

    let result = resolver.resolve_workflow(record.digest);
    ensure!(
        matches!(result, Err(WorkflowResolutionError::InvalidArtifact)),
        "corrupted IR must return InvalidArtifact"
    )?;

    Ok(())
}

#[test]
fn resolver_returns_invalid_artifact_for_tampered_digest()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let compiled = finish_workflow();
    ensure!(compiled.is_some(), "test workflow must compile")?;

    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    if let Some(compiled) = compiled {
        let record = accepted_artifact_record(&compiled)?;
        journal
            .put_compiled_ir(&record)
            .map_err(|error| format!("put_compiled_ir must succeed: {error:?}"))?;

        drop(journal);

        let journal = FjallJournal::open(dir.path(), None)
            .map_err(|error| format!("journal must reopen: {error:?}"))?;
        let mut resolver = TestStorageResolver::new(journal);

        let tampered_digest = WorkflowDigest::from_bytes([0xFF; 32]);
        let result = resolver.resolve_workflow(tampered_digest);
        ensure!(
            matches!(result, Err(WorkflowResolutionError::NotFound)),
            "tampered digest must return NotFound"
        )?;
    }

    Ok(())
}

#[test]
fn events_include_sequence_numbers() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)
        .map_err(|error| format!("journal must open: {error:?}"))?;

    let run = make_run_id(1);
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: make_event_seq(0),
            workflow: dummy_digest(),
        },
        JournalEvent::StepStarted {
            run,
            seq: make_event_seq(1),
            step: make_step_idx(0),
            attempt: 1,
        },
    ];

    journal
        .append_strict_batch(&events)
        .map_err(|error| format!("events must append: {error:?}"))?;

    let result = journal.events_for_run(run);
    ensure!(result.is_ok(), "events_for_run must succeed")?;
    let fetched = result.map_err(|error| format!("events ok: {error:?}"))?;

    try_assert_eq!(
        fetched
            .first()
            .ok_or("missing fetched entry 0")?
            .seq()
            .get(),
        0,
        "first event seq must be 0"
    )?;
    try_assert_eq!(
        fetched.get(1).ok_or("missing fetched entry 1")?.seq().get(),
        1,
        "second event seq must be 1"
    )?;

    Ok(())
}

#[test]
fn event_seq_returns_correct_value_for_variants()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let run = make_run_id(1);

    let events: Vec<JournalEvent> = vec![
        JournalEvent::RunAccepted {
            run,
            seq: make_event_seq(10),
            workflow: dummy_digest(),
        },
        JournalEvent::StepStarted {
            run,
            seq: make_event_seq(20),
            step: make_step_idx(0),
            attempt: 1,
        },
        JournalEvent::StepSucceeded {
            run,
            seq: make_event_seq(30),
            step: make_step_idx(0),
            output: make_slot_idx(0),
        },
        JournalEvent::RunFinished {
            run,
            seq: make_event_seq(40),
            result: make_slot_idx(0),
            attempt: 1,
        },
    ];

    try_assert_eq!(
        events.first().ok_or("missing events entry 0")?.seq().get(),
        10
    )?;
    try_assert_eq!(
        events.get(1).ok_or("missing events entry 1")?.seq().get(),
        20
    )?;
    try_assert_eq!(
        events.get(2).ok_or("missing events entry 2")?.seq().get(),
        30
    )?;
    try_assert_eq!(
        events.get(3).ok_or("missing events entry 3")?.seq().get(),
        40
    )?;

    Ok(())
}
