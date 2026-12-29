//! Stores as release 85a7bfbaa wrote them: the artifact, the retained inputs and the journal
//! of a run that waits for its action, byte for byte but for the time when the run started. That release counted an action in a loop
//! once, and let a lane write a slot of its parent.
use super::*;
use std::collections::BTreeSet;
use std::path::Path;
use vb_core::{SlotIdx, SlotValue, Taint, action::ActionOutputReady};
use vb_runtime::runtime::Runtime;
use vb_storage::{CompiledIrRecord, RunInputsRecord};

const REPEAT: &str = include_str!("../fixtures/older_release/repeat_30000.txt");
const LANES: &str = include_str!("../fixtures/older_release/lanes.txt");

fn bytes(hex: &str) -> TestResult<Vec<u8>> {
    let pairs = (0..hex.len()).step_by(2);
    let byte = |at: usize| -> TestResult<u8> {
        let digits = hex.get(at..at.saturating_add(2)).ok_or("odd digits")?;
        Ok(u8::from_str_radix(digits, 16)?)
    };
    pairs.map(byte).collect()
}

/// The run started when the fixture was made. It must not outlive its lifetime with the tests.
fn today(event: JournalEvent) -> TestResult<JournalEvent> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
    Ok(match event {
        JournalEvent::RunBudgetOriginEvent { run, seq, .. } => JournalEvent::RunBudgetOriginEvent {
            run,
            seq,
            started_millis: u64::try_from(now.as_millis())?,
        },
        event => event,
    })
}

fn older_store(target: &Path, stored: &str) -> TestResult<vb_core::WorkflowDigest> {
    older_store_with(target, stored, |_| {})
}

fn older_store_with(
    target: &Path,
    stored: &str,
    change: impl Fn(&mut vb_core::AggregateResourceBudget),
) -> TestResult<vb_core::WorkflowDigest> {
    let (mut inputs, mut artifact, mut events) = (None, None, Vec::new());
    for line in stored.lines() {
        let (kind, hex) = line.split_once(' ').ok_or("short line")?;
        let bytes = bytes(hex)?;
        match kind {
            "artifact" => artifact = Some(postcard::from_bytes::<CompiledIrRecord>(&bytes)?),
            "inputs" => inputs = Some(postcard::from_bytes::<RunInputsRecord>(&bytes)?),
            "event" => events.push(today(postcard::from_bytes(&bytes)?)?),
            _ => return Err("unknown line".into()),
        }
    }
    for event in &mut events {
        if let JournalEvent::RunAdmissionBudget { budget, .. } = event {
            change(budget);
        }
    }
    let artifact = artifact.ok_or("no artifact")?;
    let (journal, _runtime) = open(target)?;
    journal.put_compiled_ir(&artifact)?;
    journal.append_runtime_admission_batch(
        &events,
        &inputs.ok_or("no inputs")?,
        vb_storage::DurabilityProfile::Strict,
    )?;
    Ok(artifact.digest)
}

fn work_ticket(runtime: &Runtime) -> TestResult<vb_core::action::ActionTicket> {
    Ok(runtime
        .lookup_pending_action_ticket(RUN, 2)
        .ok_or("the work step has no pending action")?)
}

fn pass(runtime: &mut Runtime) -> TestResult {
    let value = SlotValue::I64(7);
    let output = ActionOutputReady {
        output_slot: work_output(runtime)?,
        value,
        taint: Taint::Clean,
        encoded_len: u32::try_from(postcard::to_allocvec(&value)?.len())?,
    };
    runtime.complete_action_with_output(work_ticket(runtime)?, output)?;
    for _ in 0..4 {
        runtime.tick_all()?;
    }
    Ok(())
}

fn work_output(runtime: &Runtime) -> TestResult<SlotIdx> {
    let workflow = &runtime.inspect_run_state(RUN)?.workflow;
    let node = workflow
        .node(vb_core::StepIdx::new(2))
        .ok_or("no work step")?;
    Ok(node.output.slot().ok_or("no output")?)
}

/// `repeat: {max_attempts: 30000}` may issue more than the ceiling, and the run has issued
/// one action. It goes on, over another restart, until its handler ends the loop.
#[test]
fn an_older_run_in_a_long_loop_goes_on_after_the_upgrade() -> TestResult {
    let directory = tempfile::tempdir()?;
    older_store(directory.path(), REPEAT)?;
    let mut keys = BTreeSet::new();
    for _ in 0..2 {
        let (_journal, mut runtime) = open(directory.path())?;
        runtime.recover_stored_run(RUN)?;
        keys.insert(work_ticket(&runtime)?.idempotency_key);
        pass(&mut runtime)?;
        keys.insert(work_ticket(&runtime)?.idempotency_key);
    }
    try_assert_eq!(keys.len(), 3)?;
    let (journal, mut runtime) = open(directory.path())?;
    runtime.recover_stored_run(RUN)?;
    runtime.fail_action(work_ticket(&runtime)?, ActionFailureCode::Rejected.into())?;
    for _ in 0..4 {
        runtime.tick_all()?;
    }
    let events = journal.events_for_run_full(RUN)?;
    ensure!(matches!(
        events.last(),
        Some(JournalEvent::RunFinished { .. })
    ))?;
    Ok(())
}

/// The recovery charges what the older release charged. The larger count of today would refuse
/// runs that fitted their quota when they were admitted.
#[test]
fn an_older_run_is_charged_what_it_was_admitted_with() -> TestResult {
    let directory = tempfile::tempdir()?;
    older_store(directory.path(), REPEAT)?;
    let (_journal, mut runtime) = open(directory.path())?;
    runtime.set_resource_quotas(4, 4)?;
    runtime.recover_stored_run(RUN)?;
    try_assert_eq!(runtime.global_cost_usage(), 4)?;
    pass(&mut runtime)?;
    try_assert_eq!(runtime.global_cost_usage(), 4)?;
    Ok(())
}

/// The workflow that an older release accepted takes new runs, with the limits of today.
#[test]
fn a_stored_workflow_with_a_long_loop_takes_new_runs() -> TestResult {
    let directory = tempfile::tempdir()?;
    older_store(directory.path(), REPEAT)?;
    let workflow = {
        let (_journal, mut runtime) = open(directory.path())?;
        runtime.recover_stored_run(RUN)?;
        runtime.inspect_run_state(RUN)?.workflow.clone()
    };
    let (_journal, mut runtime) = open(directory.path())?;
    let run = vb_core::RunId::new(32);
    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        Box::new([]),
        vb_core::CapabilitySet::empty(),
        Box::from([contract()?]),
    )?;
    runtime.tick_all()?;
    ensure!(runtime.lookup_pending_action_ticket(run, 2).is_some())?;
    try_assert_eq!(runtime.global_cost_usage(), 100_000)?;
    Ok(())
}

/// The parent of this plan reads a slot that a lane has overwritten, so the run must not go
/// on. The reason names the rule, and no row is written.
#[test]
fn an_older_run_whose_lane_writes_a_slot_of_its_parent_is_refused_with_the_reason() -> TestResult {
    let directory = tempfile::tempdir()?;
    older_store(directory.path(), LANES)?;
    let (journal, mut runtime) = open(directory.path())?;
    let before = journal.events_for_run_full(RUN)?;
    let refused = runtime.recover_stored_run(RUN);
    let reason = "plan refused: step StepIdx(2) in a lane writes slot SlotIdx(1) that step StepIdx(0) assigns outside the lane";
    try_assert_eq!(
        refused,
        Err(RuntimeError::RecoveryCannotResume {
            reason: reason.to_owned(),
        })
    )?;
    try_assert_eq!(journal.events_for_run_full(RUN)?, before)?;
    try_assert_eq!(runtime.occupancy(), Default::default())?;
    Ok(())
}

fn recorded(events: &[JournalEvent]) -> TestResult<vb_core::AggregateResourceBudget> {
    events
        .iter()
        .find_map(|event| match event {
            JournalEvent::RunAdmissionBudget { budget, .. } => Some(*budget),
            _ => None,
        })
        .ok_or_else(|| "missing admission".into())
}

#[test]
fn restart_preserves_the_old_envelope_but_a_new_run_reserves_retries() -> TestResult {
    let directory = tempfile::tempdir()?;
    older_store(directory.path(), REPEAT)?;
    let (journal, mut runtime) = open(directory.path())?;
    let before = journal.events_for_run_full(RUN)?;
    let old = recorded(&before)?;
    try_assert_eq!(old.max_trace_events, 90_004)?;
    try_assert_eq!(old.max_journal_bytes_total, 94_376_034_304)?;
    try_assert_eq!(old.max_transitions, 360_016)?;
    runtime.recover_stored_run(RUN)?;
    try_assert_eq!(journal.events_for_run_full(RUN)?, before)?;
    let workflow = runtime.inspect_run_state(RUN)?.workflow.clone();
    let required = vb_core::AggregateResourceBudget::from_workflow(&workflow)?;
    let run = vb_core::RunId::new(32);
    runtime.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        Box::new([]),
        vb_core::CapabilitySet::empty(),
        Box::from([contract()?]),
    )?;
    runtime.tick_all()?;
    let fresh = recorded(&journal.events_for_run_full(run)?)?;
    try_assert_eq!(fresh, required)?;
    ensure!(fresh.max_trace_events > old.max_trace_events)?;
    ensure!(fresh.max_journal_bytes_total > old.max_journal_bytes_total)?;
    Ok(())
}

#[test]
fn restart_rejects_partial_or_inconsistent_pre_retry_envelopes() -> TestResult {
    type Change = fn(&mut vb_core::AggregateResourceBudget);
    let changes: [Change; 7] = [
        |b| b.max_trace_events = 90_003,
        |b| b.max_trace_events = 90_005,
        |b| b.max_journal_bytes_total = 94_376_034_303,
        |b| b.max_journal_bytes_total = 94_376_034_305,
        |b| b.max_transitions = 360_015,
        |b| b.max_journal_batch_bytes = 1_048_575,
        |b| b.max_cost_units = 3,
    ];
    for change in changes {
        let directory = tempfile::tempdir()?;
        older_store_with(directory.path(), REPEAT, change)?;
        let (journal, mut runtime) = open(directory.path())?;
        let before = journal.events_for_run_full(RUN)?;
        try_assert_eq!(
            runtime.recover_stored_run(RUN),
            Err(RuntimeError::RecoveryCannotResume {
                reason: "admission_budget_insufficient".into(),
            })
        )?;
        try_assert_eq!(runtime.global_cost_usage(), 0)?;
        try_assert_eq!(journal.events_for_run_full(RUN)?, before)?;
    }
    Ok(())
}
