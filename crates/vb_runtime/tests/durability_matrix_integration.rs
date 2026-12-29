#![forbid(unsafe_code)]
#![allow(
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::get_first,
    clippy::indexing_slicing
)]

use std::sync::Arc;
use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::capability::{Capability, CapabilitySet};
use vb_core::ids::{ActionId, RunId, SlotIdx, StepIdx, WorkflowDigest};
use vb_core::value::{SlotValue, Taint};
use vb_core::workflow::{CompiledNodeKind, ResourceContract, WorkflowParts};
use vb_runtime::journal::{RuntimeJournalEvent, VolatileRuntimeJournal};
use vb_runtime::shard::{Shard, ShardCommand, ShardConfig};

fn contract_required_capability(action: ActionId) -> Capability {
    Capability::new("__contract_required__".into(), action)
}

fn suspended_action_contracts() -> Result<Box<[ActionContract]>, Box<dyn std::error::Error>> {
    let action = ActionId::new(0);
    Ok(Box::from([ActionContract {
        id: action,
        name: ActionName::new("test-action")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([contract_required_capability(action)]),
    }]))
}

fn submit_suspended(
    shard: &Shard,
    run: RunId,
    workflow: vb_core::workflow::CompiledWorkflow,
) -> Result<(), Box<dyn std::error::Error>> {
    let action = ActionId::new(0);
    shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
        run,
        workflow,
        inputs: Box::from([(SlotIdx::new(0), SlotValue::Bool(false))]),
        caps: CapabilitySet::from_grants(Box::from([contract_required_capability(action)])),
        action_contracts: suspended_action_contracts()?,
    })?;
    Ok(())
}

fn finished_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_const = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: vb_core::ids::ConstIdx::new(0),
        },
        Some(SlotIdx::new(0)),
        Some(StepIdx::new(1)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(0),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("finished"),
        digest: WorkflowDigest::from_bytes([2; 32]),
        nodes: Box::from([set_const, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([vb_core::value::ConstValue::Bool(true)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::new([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn suspended_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let node = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::Do {
            action: vb_core::ids::ActionId::new(0),
            input: SlotIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("suspended"),
        digest: WorkflowDigest::from_bytes([1; 32]),
        nodes: Box::from([node]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([]),
        slot_count: 1,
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
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn timed_wait_then_finish_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_deadline = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: vb_core::ids::ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let wait = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::WaitUntil {
            deadline_slot: SlotIdx::ZERO,
        },
        None,
        Some(StepIdx::new(2)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::Finish {
            result: SlotIdx::ZERO,
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("timed_wait_then_finish"),
        digest: WorkflowDigest::from_bytes([4; 32]),
        nodes: Box::from([set_deadline, wait, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([vb_core::value::ConstValue::I64(10)]),
        slot_count: 1,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::new([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn timed_ask_without_answer_workflow() -> Option<vb_core::workflow::CompiledWorkflow> {
    let set_prompt = vb_core::workflow::node(
        StepIdx::ZERO,
        CompiledNodeKind::SetConst {
            value: vb_core::ids::ConstIdx::new(0),
        },
        Some(SlotIdx::ZERO),
        Some(StepIdx::new(1)),
    );
    let set_timeout = vb_core::workflow::node(
        StepIdx::new(1),
        CompiledNodeKind::SetConst {
            value: vb_core::ids::ConstIdx::new(1),
        },
        Some(SlotIdx::new(1)),
        Some(StepIdx::new(2)),
    );
    let ask = vb_core::workflow::node(
        StepIdx::new(2),
        CompiledNodeKind::Ask {
            prompt: SlotIdx::ZERO,
            timeout_slot: Some(SlotIdx::new(1)).into(),
        },
        Some(vb_core::ids::SlotIdx::new(2)),
        Some(StepIdx::new(3)),
    );
    let resume = vb_core::workflow::node(
        StepIdx::new(3),
        CompiledNodeKind::AskResume {
            answer: SlotIdx::new(2),
        },
        None,
        Some(StepIdx::new(4)),
    );
    let finish = vb_core::workflow::node(
        StepIdx::new(4),
        CompiledNodeKind::Finish {
            result: SlotIdx::new(2),
        },
        None,
        None,
    );
    let parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("ask_then_finish"),
        digest: WorkflowDigest::from_bytes([7; 32]),
        nodes: Box::from([set_prompt, set_timeout, ask, resume, finish]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([
            vb_core::value::ConstValue::Symbol(vb_core::ids::SymbolId::new(1)),
            vb_core::value::ConstValue::I64(10),
        ]),
        slot_count: 3,
        symbols_count: 2,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: ResourceContract::DEFAULT,
        input_slots: Box::new([]),
    };
    vb_core::workflow::CompiledWorkflow::try_from_parts(parts).ok()
}

fn small_config() -> ShardConfig {
    ShardConfig {
        command_queue_capacity: 16,
        trace_capacity: 16,
        step_budget_per_tick: 4,
        max_active_runs: 4,
        max_open_gates: 1024,
        policy: vb_core::policy::RuntimePolicy::Relaxed,
    }
}

#[test]
fn submit_handler_persists_before_ack() -> proptest::test_runner::TestCaseResult {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    let workflow = finished_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("finished workflow"))?;
    let run = RunId::new(1);

    shard.enqueue(ShardCommand::SubmitWithContracts {
        run,
        workflow,
        caps: CapabilitySet::empty(),
        action_contracts: Box::new([]),
    })?;
    shard.tick()?;

    let events = journal.snapshot()?;
    let has_run_submitted = events
        .iter()
        .any(|e| matches!(e, RuntimeJournalEvent::RunSubmitted { run: r, .. } if *r == run));
    proptest::prop_assert!(
        has_run_submitted,
        "RunSubmitted must be persisted before ack"
    );
    Ok(())
}

#[test]
fn action_completed_persists_before_ack() -> proptest::test_runner::TestCaseResult {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    let workflow = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("suspended workflow"))?;
    let run = RunId::new(1);
    submit_suspended(&shard, run, workflow)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    shard.tick()?;
    let before = journal.snapshot()?;
    let ticket = shard
        .pending_action_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("issued action ticket"))?;
    let value = SlotValue::Bool(true);
    let encoded = postcard::to_allocvec(&value)?;
    let output = vb_core::action::ActionOutputReady {
        output_slot: SlotIdx::ZERO,
        value,
        taint: Taint::Clean,
        encoded_len: u32::try_from(encoded.len())?,
    };
    shard.enqueue(ShardCommand::ActionCompleted { ticket, output })?;
    shard.tick()?;

    let events = journal.snapshot()?;
    let completed = events
        .strip_prefix(before.as_slice())
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("journal prefix changed"))?;
    let contract = suspended_action_contracts()
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?
        .into_vec()
        .into_iter()
        .next()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("action contract"))?;
    let expected = RuntimeJournalEvent::ActionCompletedEnvelope {
        ticket,
        output: output.output_slot,
        value: encoded.clone(),
        encoded_len: output.encoded_len,
        taint: output.taint,
        value_digest: *blake3::hash(&encoded).as_bytes(),
        action_abi_digest: WorkflowDigest::from_bytes(
            *blake3::hash(&postcard::to_allocvec(&contract)?).as_bytes(),
        ),
    };
    proptest::prop_assert_eq!(
        completed.first(),
        Some(&expected),
        "the atomic value/completion envelope must persist before ack"
    );
    proptest::prop_assert_eq!(
        completed
            .iter()
            .filter(|event| matches!(event, RuntimeJournalEvent::ActionCompletedEnvelope { .. }))
            .collect::<Vec<_>>(),
        vec![&expected]
    );
    proptest::prop_assert!(
        !completed
            .iter()
            .any(|event| matches!(event, RuntimeJournalEvent::SlotWritten { .. })),
        "Do dispatch must not fabricate a separate output write"
    );
    Ok(())
}

#[test]
fn action_failed_persists_before_ack() -> proptest::test_runner::TestCaseResult {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    let workflow = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("suspended workflow"))?;
    let run = RunId::new(1);

    submit_suspended(&shard, run, workflow)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    shard.tick()?;

    let _ = journal.snapshot()?;

    let seq = vb_core::ids::SeqNo::ZERO;
    let action = vb_core::ids::ActionId::new(0);
    let ticket = vb_core::action::ActionTicket {
        run,
        step: StepIdx::ZERO,
        seq,
        action,
        run_attempt: 1,
        attempt: 1,
        idempotency_key: vb_core::action::compute_step_action_key(
            run,
            1,
            StepIdx::ZERO,
            seq,
            action,
        ),
        capacity: 1,
        fencing_token: 0,
    };
    let failure = vb_core::action::ActionFailure {
        code: vb_core::ActionFailureCode::Timeout,
        retry_policy: vb_core::action::RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    shard.enqueue(ShardCommand::ActionFailed { ticket, failure })?;
    shard.tick()?;

    let events = journal.snapshot()?;
    let has_action_failed = events
        .iter()
        .any(|e| matches!(e, RuntimeJournalEvent::ActionFailed { run: r, .. } if *r == run));
    proptest::prop_assert!(
        has_action_failed,
        "ActionFailed must be persisted before ack"
    );
    Ok(())
}

#[test]
fn ask_answered_persists_before_ack() -> proptest::test_runner::TestCaseResult {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    let workflow = timed_ask_without_answer_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("timed ask workflow"))?;
    let run = RunId::new(1);

    shard.enqueue(ShardCommand::SubmitWithContracts {
        run,
        workflow,
        caps: CapabilitySet::empty(),
        action_contracts: Box::new([]),
    })?;
    shard.tick()?;

    let _ = journal.snapshot()?;
    let ticket = shard
        .lookup_pending_ask_ticket(run, StepIdx::new(2))
        .ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("suspended ask must issue a ticket")
        })?;

    let answer = vb_runtime::shard::AskAnswer {
        ticket,
        answer_slot: SlotIdx::new(2),
        value: SlotValue::I64(99),
        taint: Taint::Clean,
        encoded_len: 0,
    };
    shard.enqueue(ShardCommand::AskAnswered { answer })?;
    shard.tick()?;

    let events = journal.snapshot()?;
    let has_ask_answered = events
        .iter()
        .any(|e| matches!(e, RuntimeJournalEvent::AskAnswered { run: r, .. } if *r == run));
    let has_slot_written = events
        .iter()
        .any(|e| matches!(e, RuntimeJournalEvent::SlotWritten { run: r, .. } if *r == run));
    let has_step_succeeded = events
        .iter()
        .any(|e| matches!(e, RuntimeJournalEvent::StepSucceeded { run: r, .. } if *r == run));

    proptest::prop_assert!(has_ask_answered, "AskAnswered must be persisted before ack");
    proptest::prop_assert!(has_slot_written, "SlotWritten must be persisted before ack");
    proptest::prop_assert!(
        has_step_succeeded,
        "StepSucceeded must be persisted before ack"
    );
    Ok(())
}

#[test]
fn cancel_persists_before_ack() -> proptest::test_runner::TestCaseResult {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    let workflow = suspended_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("suspended workflow"))?;
    let run = RunId::new(1);

    submit_suspended(&shard, run, workflow)
        .map_err(|error| proptest::test_runner::TestCaseError::fail(error.to_string()))?;
    shard.tick()?;

    let _ = journal.snapshot()?;

    shard.enqueue(ShardCommand::Cancel { run, reason: None })?;
    shard.tick()?;

    let events = journal.snapshot()?;
    let has_run_cancelled = events
        .iter()
        .any(|e| matches!(e, RuntimeJournalEvent::RunCancelled { run: r, reason: _, attempt: 1} if *r == run));
    proptest::prop_assert!(
        has_run_cancelled,
        "RunCancelled must be persisted before ack"
    );
    Ok(())
}

#[test]
fn timer_fired_persists_before_ack() -> proptest::test_runner::TestCaseResult {
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    let workflow = timed_wait_then_finish_workflow()
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("timed wait workflow"))?;
    let run = RunId::new(1);

    shard.enqueue(ShardCommand::Submit {
        run,
        workflow,
        caps: CapabilitySet::empty(),
    })?;
    shard.tick()?;

    let _ = journal.snapshot()?;

    let entry = shard
        .timer_entry(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing timer entry"))?;
    std::thread::sleep(
        entry
            .deadline
            .saturating_duration_since(std::time::Instant::now()),
    );
    shard.enqueue(ShardCommand::TimerFired {
        run: entry.run,
        generation: entry.generation,
        deadline: entry.deadline,
        kind: entry.kind,
    })?;
    shard.tick()?;

    let events = journal.snapshot()?;
    let has_wait_resolved = events
        .iter()
        .any(|e| matches!(e, RuntimeJournalEvent::WaitResolved { run: r, .. } if *r == run));
    proptest::prop_assert!(
        has_wait_resolved,
        "WaitResolved must be persisted before ack"
    );
    Ok(())
}

use vb_runtime::durability_matrix::{AckPoint, DURABILITY_MATRIX, REQUIRED_PRIMITIVES};

fn observed_record_kinds(events: &[RuntimeJournalEvent]) -> Vec<vb_storage::RecordKind> {
    events
        .iter()
        .filter_map(|event| match event {
            RuntimeJournalEvent::StepStarted { .. } => Some(vb_storage::RecordKind::StepStarted),
            RuntimeJournalEvent::SlotWritten { .. } => Some(vb_storage::RecordKind::SlotWritten),
            RuntimeJournalEvent::ActionScheduled { .. }
            | RuntimeJournalEvent::ActionScheduledTicket { .. } => {
                Some(vb_storage::RecordKind::ActionScheduled)
            }
            RuntimeJournalEvent::ActionCompleted { .. }
            | RuntimeJournalEvent::ActionCompletedEnvelope { .. } => {
                Some(vb_storage::RecordKind::ActionCompleted)
            }
            RuntimeJournalEvent::WaitScheduled { .. } => {
                Some(vb_storage::RecordKind::WaitScheduled)
            }
            RuntimeJournalEvent::AskScheduled { .. } => Some(vb_storage::RecordKind::AskScheduled),
            RuntimeJournalEvent::AskAnswered { .. } => Some(vb_storage::RecordKind::AskAnswered),
            RuntimeJournalEvent::StepSucceeded { .. } => {
                Some(vb_storage::RecordKind::StepSucceeded)
            }
            RuntimeJournalEvent::RunFinished { .. } => Some(vb_storage::RecordKind::RunFinished),
            _ => None,
        })
        .collect()
}

fn assert_row_events_were_recorded(
    primitive: &str,
    observed: &[vb_storage::RecordKind],
) -> Result<(), String> {
    let row = DURABILITY_MATRIX
        .iter()
        .find(|row| row.primitive == primitive)
        .ok_or_else(|| format!("missing matrix row for {primitive}"))?;
    for &required in row.journal_events {
        if !observed.contains(&required) {
            return Err(format!(
                "{primitive} row requires {required:?}, observed {observed:?}"
            ));
        }
    }
    Ok(())
}

#[test]
fn matrix_rows_match_recorded_finished_workflow_journal() -> Result<(), Box<dyn std::error::Error>>
{
    let journal = Arc::new(VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    shard.enqueue(ShardCommand::SubmitWithContracts {
        run: RunId::new(1),
        workflow: finished_workflow().ok_or("finished workflow")?,
        caps: CapabilitySet::empty(),
        action_contracts: Box::new([]),
    })?;
    shard.tick()?;

    let observed = observed_record_kinds(&journal.snapshot()?);
    assert_row_events_were_recorded("set", &observed)?;
    assert_row_events_were_recorded("finish", &observed)?;
    Ok(())
}

#[test]
fn gate_fails_when_primitive_row_is_missing() {
    for &primitive in REQUIRED_PRIMITIVES {
        assert!(
            DURABILITY_MATRIX
                .iter()
                .any(|row| row.primitive == primitive),
            "missing primitive {primitive}"
        );
    }
}

#[test]
fn gate_fails_when_row_omits_replay_evidence() {
    for row in DURABILITY_MATRIX {
        assert!(
            !row.test_evidence.is_empty(),
            "missing evidence for {row:?}"
        );
    }
}

#[test]
fn gate_fails_when_row_claims_ack_before_persist() {
    for row in DURABILITY_MATRIX {
        assert_ne!(row.ack_point, AckPoint::BeforeJournalAppend, "{row:?}");
    }
}
