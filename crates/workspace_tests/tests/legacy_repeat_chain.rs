//! Cold replay of an ordinary loop pass, without the failure-handler exit.
#![forbid(unsafe_code)]

use std::{
    num::NonZeroUsize,
    path::Path,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};
use vb_core::{ActionOutputReady, ActionTicket, RunId, RuntimePolicy, SlotValue, Taint};
use vb_runtime::{
    RuntimeError, journal::StorageRuntimeJournal, runtime::Runtime, shard::ShardConfig,
};
use vb_storage::{
    CompiledIrRecord, DurabilityProfile, FjallJournal, JournalEvent as E, RunInputsRecord,
};
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(31);
const STORED: &str = include_str!("fixtures/older_release/repeat_30000.txt");

struct History {
    artifact: CompiledIrRecord,
    inputs: RunInputsRecord,
    rows: Vec<E>,
}

fn bytes(hex: &str) -> Result<Vec<u8>> {
    (0..hex.len())
        .step_by(2)
        .map(|i| {
            let end = i.checked_add(2).ok_or("fixture offset overflow")?;
            let pair = hex.get(i..end).ok_or("truncated fixture")?;
            Ok(u8::from_str_radix(pair, 16)?)
        })
        .collect()
}

fn history() -> Result<History> {
    let mut lines = STORED.lines();
    let artifact = lines
        .next()
        .and_then(|l| l.strip_prefix("artifact "))
        .ok_or("missing artifact")?;
    let inputs = lines
        .next()
        .and_then(|l| l.strip_prefix("inputs "))
        .ok_or("missing inputs")?;
    let mut rows = Vec::new();
    for line in lines {
        let raw = bytes(line.strip_prefix("event ").ok_or("unknown record")?)?;
        let event: E = postcard::from_bytes(&raw)?;
        try_assert_eq!(postcard::to_allocvec(&event)?, raw)?;
        rows.push(event);
    }
    Ok(History {
        artifact: postcard::from_bytes(&bytes(artifact)?)?,
        inputs: postcard::from_bytes(&bytes(inputs)?)?,
        rows,
    })
}

fn store(path: &Path, history: &History) -> Result {
    let journal = FjallJournal::open(path, None)?;
    journal.put_compiled_ir(&history.artifact)?;
    journal.append_runtime_admission_batch(
        &history.rows,
        &history.inputs,
        DurabilityProfile::Strict,
    )?;
    Ok(())
}

fn open(path: &Path) -> Result<(Arc<FjallJournal>, Runtime)> {
    let journal = Arc::new(FjallJournal::open(path, None)?);
    let mut runtime = Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Journaled,
            ..ShardConfig::default()
        },
        StorageRuntimeJournal::shared_strict(journal.clone()),
    )?;
    runtime.set_resource_quotas(4, 4)?;
    Ok((journal, runtime))
}

fn ticket(runtime: &Runtime) -> Result<ActionTicket> {
    runtime
        .lookup_pending_action_ticket(RUN, 2)
        .ok_or_else(|| "missing work ticket".into())
}

fn advance(runtime: &mut Runtime, work: ActionTicket) -> Result<ActionTicket> {
    let value = SlotValue::I64(7);
    let output_slot = runtime
        .inspect_run_state(RUN)?
        .workflow
        .node(work.step)
        .and_then(|node| node.output.slot())
        .ok_or("missing work output")?;
    let output = ActionOutputReady {
        output_slot,
        value,
        taint: Taint::Clean,
        encoded_len: u32::try_from(postcard::to_allocvec(&value)?.len())?,
    };
    runtime.complete_action_with_output(work, output)?;
    for _ in 0..4 {
        runtime.tick_all()?;
    }
    let next = ticket(runtime)?;
    ensure!(next.seq > work.seq && next.fencing_token > work.fencing_token)?;
    ensure!(next.idempotency_key != work.idempotency_key)?;
    try_assert_eq!((next.attempt, next.run_attempt), (1, work.run_attempt))?;
    try_assert_eq!(runtime.global_cost_usage(), 4)?;
    Ok(next)
}

fn pending(rows: &[E]) -> Result<ActionTicket> {
    match rows.last() {
        Some(E::ActionScheduledTicket { ticket, .. }) => Ok(*ticket),
        _ => Err("expected durable pending action".into()),
    }
}

fn live_history() -> Result<History> {
    let mut h = history()?;
    // Replay the original wire rows before rebasing only the live lifetime clock.
    let artifact = postcard::from_bytes(&h.artifact.ir)?;
    let plan = vb_storage::admission::verify_accepted_artifact(&artifact)?;
    let mut replay = vb_storage::recovery::complete_scalar::RunReplay::new(&plan, &[], None, RUN)?;
    for row in &h.rows {
        replay.push(row)?;
    }
    replay.finish()?;
    let origin = h
        .rows
        .iter_mut()
        .find_map(|row| match row {
            E::RunBudgetOriginEvent { started_millis, .. } => Some(started_millis),
            _ => None,
        })
        .ok_or("missing budget origin")?;
    *origin = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?;
    Ok(h)
}

#[test]
fn normal_repeat_recovers_each_completed_pass_at_the_original_charge() -> Result {
    let directory = tempfile::tempdir()?;
    let h = live_history()?;
    store(directory.path(), &h)?;
    let mut prefix = h.rows;
    for pass in 0..=2 {
        let (journal, mut runtime) = open(directory.path())?;
        let expected = pending(&prefix)?;
        runtime.recover_stored_run(RUN)?;
        try_assert_eq!(ticket(&runtime)?, expected)?;
        try_assert_eq!(runtime.global_cost_usage(), 4)?;
        try_assert_eq!(journal.events_for_run_full(RUN)?, prefix)?;
        if pass == 2 {
            break;
        }
        let next = advance(&mut runtime, expected)?;
        let rows = journal.events_for_run_full(RUN)?;
        check_pass(&prefix, &rows)?;
        try_assert_eq!(pending(&rows)?, next)?;
        prefix = rows;
    }
    Ok(())
}

fn reservation(h: &mut History) -> Result<&mut vb_core::AggregateResourceBudget> {
    Ok(h.rows
        .iter_mut()
        .find_map(|row| match row {
            E::RunAdmissionBudget { budget, .. } => Some(budget),
            _ => None,
        })
        .ok_or("missing budget")?)
}

fn reduce_reservation(h: &mut History, paired: bool) -> Result {
    let budget = reservation(h)?;
    try_assert_eq!(budget.max_journal_bytes_total, 94_376_034_304)?;
    let reduction = if paired {
        // Keep one batch per trace, but silently drop the final step from both caps.
        try_assert_eq!(budget.max_trace_events, 90_004)?;
        budget.max_trace_events = budget
            .max_trace_events
            .checked_sub(1)
            .ok_or("empty trace reservation")?;
        u64::from(budget.max_journal_batch_bytes)
    } else {
        1
    };
    budget.max_journal_bytes_total = budget
        .max_journal_bytes_total
        .checked_sub(reduction)
        .ok_or("journal reservation underflow")?;
    Ok(())
}

#[test]
fn reduced_historical_reservations_cannot_admit_the_pending_call() -> Result {
    for paired in [false, true] {
        let directory = tempfile::tempdir()?;
        let mut h = live_history()?;
        reduce_reservation(&mut h, paired)?;
        store(directory.path(), &h)?;
        refused(directory.path(), &h)?;
    }
    Ok(())
}

fn refused(path: &Path, h: &History) -> Result {
    let (journal, mut runtime) = open(path)?;
    let before = runtime.usage_snapshot();
    try_assert_eq!(
        runtime.recover_stored_run(RUN).err(),
        Some(RuntimeError::RecoveryCannotResume {
            reason: "admission_budget_insufficient".into(),
        })
    )?;
    try_assert_eq!(runtime.usage_snapshot(), before)?;
    ensure!(runtime.lookup_pending_action_ticket(RUN, 2).is_none())?;
    try_assert_eq!(journal.events_for_run_full(RUN)?, h.rows)?;
    Ok(())
}

fn check_pass(prefix: &[E], rows: &[E]) -> Result {
    ensure!(rows.starts_with(prefix))?;
    let suffix = rows.get(prefix.len()..).ok_or("lost journal prefix")?;
    ensure!(
        !suffix
            .iter()
            .any(|row| matches!(row, E::ActionFailedEvent { .. }))
    )?;
    let starts: Vec<_> = suffix
        .iter()
        .filter_map(|row| match row {
            E::StepStarted { step, .. } => Some(step.get()),
            _ => None,
        })
        .collect();
    try_assert_eq!(starts, vec![3, 4, 2])?;
    let completions = suffix
        .iter()
        .filter(|row| matches!(row, E::ActionCompletedEnvelope { .. }))
        .count();
    try_assert_eq!(completions, 1)?;
    Ok(())
}

/// Only the original release-wide ceiling qualifies for loop normalization.
#[test]
fn one_step_below_the_historical_ceiling_is_not_promoted() -> Result {
    let directory = tempfile::tempdir()?;
    let mut h = live_history()?;
    let budget = reservation(&mut h)?;
    try_assert_eq!(budget.max_steps_executable, 32_768)?;
    budget.max_steps_executable = 32_767;
    store(directory.path(), &h)?;
    refused(directory.path(), &h)
}
