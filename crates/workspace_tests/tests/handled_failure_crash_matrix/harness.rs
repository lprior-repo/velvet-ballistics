use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use vb_core::action::{
    ActionContract, ActionFailureCode, ActionName, ActionOutputReady, ActionTicket, Idempotency,
    RetrySafety, SideEffect,
};
use vb_core::{
    ActionId, CapabilitySet, CompiledNodeKind, CompiledWorkflow, RunId, RuntimePolicy, SlotValue,
    StepIdx, Taint,
};
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::{AskAnswer, ShardConfig};
use vb_storage::{FjallJournal, JournalEvent};

use crate::sources::Case;

pub(crate) type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const RUN: RunId = RunId::new(9_208);
const TICKS: usize = 400;

struct Node {
    journal: Arc<FjallJournal>,
    runtime: Runtime,
}

fn open(path: &Path) -> TestResult<Node> {
    let journal = Arc::new(FjallJournal::open(path, None)?);
    let runtime = Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig {
            policy: RuntimePolicy::Strict,
            step_budget_per_tick: 1,
            ..ShardConfig::default()
        },
        StorageRuntimeJournal::shared_strict(journal.clone()),
    )?;
    Ok(Node { journal, runtime })
}

fn contract() -> TestResult<ActionContract> {
    Ok(ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("matrix")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 128,
        max_output_bytes: 128,
        timeout_ms: 5_000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    })
}

fn start(node: &mut Node, workflow: &CompiledWorkflow) -> TestResult {
    // A collect writes its start time into the journal.
    vb_runtime::primitives::collect::install_deterministic_time_source_for_test(
        vb_core::time::DeterministicTimeSource::new(1_700_000_000_000),
    );
    let calls_action = workflow
        .to_parts()
        .nodes
        .iter()
        .any(|node| matches!(node.kind, CompiledNodeKind::Do { .. }));
    let contracts = if calls_action {
        vec![contract()?]
    } else {
        Vec::new()
    };
    vb_storage::submit_artifact_with_contracts(
        &node.journal,
        workflow,
        RuntimePolicy::Strict,
        &contracts,
    )?;
    let inputs: Box<[_]> = workflow
        .input_slots()
        .iter()
        .map(|input| (input.slot, SlotValue::Bool(true)))
        .collect();
    let contracts = contracts.into_boxed_slice();
    let granted = CapabilitySet::empty();
    if inputs.is_empty() {
        node.runtime.submit_direct_with_grants_and_contracts(
            RUN,
            workflow.clone(),
            granted,
            contracts,
        )?;
    } else {
        node.runtime
            .submit_direct_with_inputs_grants_and_contracts(
                RUN,
                workflow.clone(),
                inputs,
                granted,
                contracts,
            )?;
    }
    Ok(())
}

fn pending_action(runtime: &Runtime, workflow: &CompiledWorkflow) -> Option<ActionTicket> {
    (0..workflow.node_count())
        .find_map(|step| runtime.lookup_pending_action_ticket(RUN, u64::from(step)))
}

fn settle_action(
    runtime: &mut Runtime,
    workflow: &CompiledWorkflow,
    ticket: ActionTicket,
) -> TestResult {
    if ticket.capacity > 1 && ticket.attempt == 1 {
        runtime.fail_action(ticket, ActionFailureCode::Timeout.into())?;
        return Ok(());
    }
    let output_slot = workflow
        .node(ticket.step)
        .and_then(|node| node.output.slot())
        .ok_or("action output slot")?;
    let value = SlotValue::I64(7);
    let encoded_len = u32::try_from(postcard::to_allocvec(&value)?.len())?;
    runtime.complete_action_with_output(
        ticket,
        ActionOutputReady {
            output_slot,
            value,
            taint: Taint::Clean,
            encoded_len,
        },
    )?;
    Ok(())
}

/// Answers whatever the run waits for.
fn settle(runtime: &mut Runtime, workflow: &CompiledWorkflow) -> TestResult {
    if let Some(ticket) = pending_action(runtime, workflow) {
        return settle_action(runtime, workflow, ticket);
    }
    if let Some(ask) = runtime.current_pending_ask_ticket(RUN) {
        runtime.answer_ask(AskAnswer::new(
            ask,
            ask.answer_slot(),
            SlotValue::I64(5),
            Taint::Clean,
        ))?;
    } else if let Ok(timer) = runtime.capture_timer_entry(RUN) {
        std::thread::sleep(timer.deadline.saturating_duration_since(Instant::now()));
        runtime.timer_entry_fired(timer)?;
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Finished,
    Failed,
    Open,
}

/// Drives the run for at most `ticks` ticks. The last tick is not followed by an answer, so
/// a cut there leaves the suspension open.
fn drive(node: &mut Node, workflow: &CompiledWorkflow, ticks: usize) -> TestResult<(End, usize)> {
    for tick in 1..=ticks {
        node.runtime.tick_all()?;
        let counters = node.runtime.counters_snapshot();
        if counters.runs_completed > 0 {
            return Ok((End::Finished, tick));
        }
        if counters.runs_failed > 0 {
            return Ok((End::Failed, tick));
        }
        if tick < ticks {
            settle(&mut node.runtime, workflow)?;
        }
    }
    Ok((End::Open, ticks))
}

/// Recovery restarts the fencing token of a step whose earlier action has settled. That is a
/// defect of its own, so the token stays out of this comparison.
fn unfenced(row: &str) -> String {
    const FIELD: &str = "fencing_token: ";
    match row.split_once(FIELD) {
        Some((before, after)) => format!(
            "{before}{FIELD}*{}",
            after.trim_start_matches(|digit: char| digit.is_ascii_digit())
        ),
        None => row.to_owned(),
    }
}

/// Everything the history says, without sequence numbers, wall clock times and resume marks.
fn history(journal: &FjallJournal) -> TestResult<Vec<String>> {
    Ok(journal
        .events_for_run_full(RUN)?
        .iter()
        .filter_map(|event| match event {
            JournalEvent::RunBudgetOriginEvent { .. } | JournalEvent::RunResumed { .. } => None,
            JournalEvent::RetryTimerScheduled { timer, .. } => Some(unfenced(&format!(
                "RetryTimerScheduled {:?} next {}",
                timer.failed_ticket, timer.next_attempt
            ))),
            other => {
                let marker = format!("seq: {:?}", other.seq());
                Some(unfenced(&format!("{other:?}").replacen(&marker, "seq", 1)))
            }
        })
        .collect())
}

fn first_difference(got: &[String], want: &[String]) -> String {
    let at = got.iter().zip(want).take_while(|(a, b)| a == b).count();
    format!("row {at}: got {:?} want {:?}", got.get(at), want.get(at))
}

fn cut_and_recover(
    workflow: &CompiledWorkflow,
    cut: usize,
    want: &[String],
) -> TestResult<Option<String>> {
    let directory = tempfile::tempdir()?;
    {
        let mut node = open(directory.path())?;
        start(&mut node, workflow)?;
        drive(&mut node, workflow, cut)?;
    }
    let mut node = open(directory.path())?;
    if let Err(error) = node.runtime.recover_and_resume(RUN) {
        return Ok(Some(format!("refused: {error:?}")));
    }
    match drive(&mut node, workflow, TICKS) {
        Ok((End::Finished, _)) => {}
        other => return Ok(Some(format!("did not finish: {other:?}"))),
    }
    let got = history(&node.journal)?;
    Ok((got != want).then(|| first_difference(&got, want)))
}

fn sweep(case: &Case) -> TestResult<Vec<String>> {
    let name = case.name();
    let workflow = vb_compile::compile_workflow(case.source().as_bytes())
        .map_err(|error| format!("{name}: {error:?}\n{}", case.source()))?;
    let directory = tempfile::tempdir()?;
    let mut node = open(directory.path())?;
    start(&mut node, &workflow)?;
    let (end, ticks) = drive(&mut node, &workflow, TICKS)?;
    let want = history(&node.journal)?;
    if end != End::Finished {
        return Ok(vec![format!(
            "{name}: live run {end:?} after {ticks} ticks: {:?}",
            want.last()
        )]);
    }
    if !want.iter().any(|row| row.starts_with("StepFailed")) {
        return Err(format!("{name}: no step failed, the case checks nothing").into());
    }
    let mut bad = Vec::new();
    for cut in 1..ticks {
        if let Some(problem) = cut_and_recover(&workflow, cut, &want)? {
            bad.push(format!("{name}: cut {cut} of {ticks}: {problem}"));
        }
    }
    eprintln!("{name}: {ticks} ticks, {} bad cuts", bad.len());
    Ok(bad)
}

pub(crate) fn sweep_all(cases: &[Case]) -> TestResult {
    let mut bad = Vec::new();
    for case in cases {
        bad.extend(sweep(case)?);
    }
    if bad.is_empty() {
        return Ok(());
    }
    for problem in &bad {
        eprintln!("{problem}");
    }
    Err(format!("{} cuts lost the run", bad.len()).into())
}

pub(crate) struct Failure {
    pub(crate) kind: String,
    pub(crate) handled: bool,
    pub(crate) routed: bool,
}

fn failure(workflow: &CompiledWorkflow, step: StepIdx, routed: bool) -> TestResult<Failure> {
    let node = workflow
        .node(step)
        .ok_or("failed step is not in the plan")?;
    Ok(Failure {
        kind: format!("{:?}", node.kind)
            .chars()
            .take_while(char::is_ascii_alphanumeric)
            .collect(),
        handled: node.routing.error.handler().is_some(),
        routed,
    })
}

/// Runs the plan until its first failure and returns it, or `None` if nothing failed. A run
/// that went on is then cut at the failure, one step later and before its end, and must
/// recover to the same history.
pub(crate) fn compare_after_first_failure(
    workflow: &CompiledWorkflow,
) -> TestResult<Option<Failure>> {
    let directory = tempfile::tempdir()?;
    let mut node = open(directory.path())?;
    start(&mut node, workflow)?;
    let (end, ticks) = drive(&mut node, workflow, TICKS)?;
    let events = node.journal.events_for_run_full(RUN)?;
    let steps = events
        .iter()
        .filter_map(|event| match event {
            JournalEvent::StepStarted { step, .. } => Some((*step, false)),
            JournalEvent::StepFailed { step, .. } => Some((*step, true)),
            _ => None,
        })
        .collect::<Vec<_>>();
    let Some(failed_at) = steps.iter().position(|(_, failed)| *failed) else {
        return match (end, steps.last()) {
            (End::Finished, _) => Ok(None),
            (End::Failed, Some((step, _))) => Ok(Some(failure(workflow, *step, false)?)),
            other => Err(format!("the run did not end: {other:?}").into()),
        };
    };
    let (step, _) = steps.get(failed_at).ok_or("failed step row")?;
    let failure = failure(workflow, *step, true)?;
    let kind = &failure.kind;
    if end != End::Finished {
        return Err(format!("{kind}: the handled run ended {end:?}").into());
    }
    let want = history(&node.journal)?;
    drop(node);
    // One step is one tick, and the failed step has a start row and a failure row.
    for cut in [
        failed_at,
        failed_at.saturating_add(1),
        ticks.saturating_sub(1),
    ] {
        if let Some(problem) = cut_and_recover(workflow, cut, &want)? {
            return Err(format!("{kind}: cut {cut} of {ticks}: {problem}").into());
        }
    }
    Ok(Some(failure))
}
