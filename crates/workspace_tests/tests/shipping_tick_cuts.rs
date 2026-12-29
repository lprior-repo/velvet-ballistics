#![forbid(unsafe_code)]

//! One tick may end after any step, for example when the journal has little
//! room. The process dies after every such tick here, and the run still has to
//! end exactly like one that never died.

use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Arc;

use vb_core::action::{
    ActionContract, ActionFailureCode, ActionName, ActionOutputReady, ActionTicket, Idempotency,
    RetrySafety, SideEffect,
};
use vb_core::{
    ActionId, CapabilitySet, CompiledNodeKind, CompiledWorkflow, RunId, RuntimePolicy, SlotValue,
    Taint,
};
use vb_runtime::journal::StorageRuntimeJournal;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::{AskAnswer, ShardConfig};
use vb_storage::{FjallJournal, JournalEvent as E};

#[path = "shipping_open_wait_reentry/plan.rs"]
mod plan;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const RUN: RunId = RunId::new(9_011);
const DO: &str = "do: {action: '0', input: '$vars.one'}";
const HANDLE: &str = "on_error: {handler: after}\n    ";
/// Marked for `plan::without_wait_timeout`.
const OPEN_WAIT: &str = "wait: {event: '$vars.one', timeout: '$vars.one'}";

/// What the run waits for, or fails at, between two plain steps.
fn middles() -> Vec<(&'static str, String)> {
    let delayed = format!("try_again: {{max_attempts: 2, delay: '5ms'}}\n    {DO}");
    let immediate = format!("try_again: {{max_attempts: 2}}\n    {DO}");
    let late_ask = "ask: {prompt: '$vars.prompt', timeout: '$vars.five'}";
    let late_wait = "wait: {event: '$vars.one', timeout: '$vars.five'}";
    vec![
        ("nothing", "set: {output: middle, value: '4'}".into()),
        ("an action", DO.into()),
        ("an immediate retry", immediate.clone()),
        ("a delayed retry", delayed.clone()),
        ("an ask", "ask: {prompt: '$vars.prompt'}".into()),
        (
            "a timed ask",
            "ask: {prompt: '$vars.prompt', timeout: '$vars.hour'}".into(),
        ),
        ("a delay", "wait: {timeout: '$vars.five'}".into()),
        ("a timed wait", late_wait.into()),
        ("an open wait", OPEN_WAIT.into()),
        ("a handled action", format!("{HANDLE}{DO}")),
        ("a handled immediate retry", format!("{HANDLE}{immediate}")),
        ("a handled delayed retry", format!("{HANDLE}{delayed}")),
        ("a handled late ask", format!("{HANDLE}{late_ask}")),
        ("a handled late wait", format!("{HANDLE}{late_wait}")),
        (
            "a handled expression",
            format!("{HANDLE}set: {{output: middle, value: '1 / ($vars.one - 1)'}}"),
        ),
    ]
}

/// The middle alone, and followed by a second suspension of each other sort.
fn plans() -> Vec<(String, String)> {
    let mut plans = Vec::new();
    for (root, inputs) in [
        ("no input", ""),
        ("an input", "inputs: {payload: number}\n"),
    ] {
        for (name, middle) in middles() {
            for (later, last) in [
                ("", "set: {output: last, value: '3'}".to_owned()),
                (
                    " then a delayed retry",
                    format!("try_again: {{max_attempts: 2, delay: '5ms'}}\n    {DO}"),
                ),
                (
                    " then a timed wait",
                    "wait: {event: '$vars.one', timeout: '$vars.five'}".to_owned(),
                ),
            ] {
                plans.push((
                    format!("{root}, {name}{later}"),
                    format!(
                        "version: velvet-ballistics/v1\nname: tick_cuts\nwhen: {{manual: {{}}}}\n{inputs}vars: {{prompt: 'Review', one: 1, five: 5, hour: 3600000}}\nsteps:\n  - id: before\n    set: {{output: before, value: '1'}}\n  - id: middle\n    {middle}\n  - id: after\n    set: {{output: after, value: '2'}}\n  - id: last\n    {last}\n  - id: done\n    finish: {{result: '$vars.one'}}\n"
                    ),
                ));
            }
        }
    }
    plans
}

struct Process {
    journal: Arc<FjallJournal>,
    runtime: Runtime,
}

impl Process {
    fn open(path: &Path) -> TestResult<Self> {
        let journal = Arc::new(FjallJournal::open(path, None)?);
        let config = ShardConfig {
            policy: RuntimePolicy::Strict,
            step_budget_per_tick: 1,
            ..ShardConfig::default()
        };
        let adapter = StorageRuntimeJournal::shared_strict(journal.clone());
        let runtime = Runtime::new(NonZeroUsize::MIN, config, adapter)?;
        Ok(Self { journal, runtime })
    }

    fn submit(&self, workflow: &CompiledWorkflow) -> TestResult {
        let contracts = contracts(workflow)?;
        vb_storage::submit_artifact_with_contracts(
            &self.journal,
            workflow,
            RuntimePolicy::Strict,
            &contracts,
        )?;
        let inputs: Box<[_]> = workflow
            .input_slots()
            .iter()
            .map(|input| (input.slot, SlotValue::I64(19)))
            .collect();
        let grants = CapabilitySet::empty();
        if inputs.is_empty() {
            self.runtime.submit_direct_with_grants_and_contracts(
                RUN,
                workflow.clone(),
                grants,
                contracts,
            )?;
        } else {
            self.runtime
                .submit_direct_with_inputs_grants_and_contracts(
                    RUN,
                    workflow.clone(),
                    inputs,
                    grants,
                    contracts,
                )?;
        }
        Ok(())
    }

    fn events(&self) -> TestResult<Vec<E>> {
        Ok(self.journal.events_for_run_full(RUN)?)
    }

    fn ticket(&self, workflow: &CompiledWorkflow) -> Option<ActionTicket> {
        (0..workflow.node_count()).find_map(|step| {
            self.runtime
                .lookup_pending_action_ticket(RUN, u64::from(step))
        })
    }

    fn ended(&self) -> bool {
        let counters = self.runtime.counters_snapshot();
        counters.runs_completed > 0 || counters.runs_failed > 0
    }

    /// Everything the engine carries for the run, as text.
    fn state(&self, workflow: &CompiledWorkflow) -> TestResult<String> {
        let state = self.runtime.inspect_run_state(RUN)?;
        Ok(format!(
            "{:?} {:?} {:?} {} {:?} {:?} {:?}",
            state.frame.checkpoint_v1(),
            state.store.checkpoint_v1(),
            state.action_attempts,
            state.journal_bytes_written,
            self.ticket(workflow),
            self.runtime.current_pending_ask_ticket(RUN),
            self.runtime
                .capture_timer_entry(RUN)
                .ok()
                .map(|timer| (timer.generation, timer.kind)),
        ))
    }

    /// Settles what the run waits for. Returns whether there was anything.
    fn settle(&mut self, workflow: &CompiledWorkflow, late: bool) -> TestResult<bool> {
        if let Some(ticket) = self.ticket(workflow) {
            self.settle_action(workflow, ticket)?;
        } else if let Some(ask) = self
            .runtime
            .current_pending_ask_ticket(RUN)
            .filter(|_| !late)
        {
            let answer = AskAnswer::new(ask, ask.answer_slot(), SlotValue::I64(5), Taint::Clean);
            self.runtime.answer_ask(answer)?;
        } else if let Ok(timer) = self.runtime.capture_timer_entry(RUN) {
            let now = std::time::Instant::now();
            std::thread::sleep(timer.deadline.saturating_duration_since(now));
            self.runtime.timer_entry_fired(timer)?;
        } else {
            return Ok(false);
        }
        Ok(true)
    }

    /// The first try fails, and so does every try of an action with a handler.
    fn settle_action(&mut self, workflow: &CompiledWorkflow, ticket: ActionTicket) -> TestResult {
        let node = workflow.node(ticket.step).ok_or("action node missing")?;
        if ticket.attempt < ticket.capacity || node.routing.error.handler().is_some() {
            return Ok(self
                .runtime
                .fail_action(ticket, ActionFailureCode::Timeout.into())?);
        }
        let value = SlotValue::I64(i64::from(ticket.step.get()));
        let output = ActionOutputReady {
            output_slot: node.output.slot().ok_or("action output missing")?,
            value,
            taint: Taint::Clean,
            encoded_len: u32::try_from(postcard::to_allocvec(&value)?.len())?,
        };
        Ok(self.runtime.complete_action_with_output(ticket, output)?)
    }
}

fn contracts(workflow: &CompiledWorkflow) -> TestResult<Box<[ActionContract]>> {
    let acts = |node: &vb_core::CompiledNode| matches!(node.kind, CompiledNodeKind::Do { .. });
    if !workflow.to_parts().nodes.iter().any(acts) {
        return Ok(Box::new([]));
    }
    Ok(Box::new([ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("tick-cut")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 128,
        max_output_bytes: 128,
        timeout_ms: 5_000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::new([]),
    }]))
}

/// The history without resume rows, sequence numbers and wall-clock data.
fn shape(events: &[E]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            E::RunResumed { .. } | E::RunBudgetOriginEvent { .. } => None,
            E::StepStarted { step, attempt, .. } => Some(format!("start {step:?} {attempt}")),
            E::StepSucceeded { step, output, .. } => Some(format!("done {step:?} {output:?}")),
            E::SlotWrittenEvent { slot, value, .. } => Some(format!("write {slot:?} {value:?}")),
            E::ActionScheduledTicket { ticket, .. } => Some(format!("schedule {ticket:?}")),
            other => Some(format!("{:?}", other.record_kind())),
        })
        .collect()
}

/// Runs a plan to its end or to a wait that nothing resolves. With `crash` the
/// process dies after every tick, whatever that tick wrote.
fn drive(source: &str, late: bool, crash: bool) -> TestResult<Vec<String>> {
    let mut workflow = vb_compile::compile_workflow(source.as_bytes())?;
    if source.contains(OPEN_WAIT) {
        workflow = plan::without_wait_timeout(&workflow)?;
    }
    let directory = tempfile::tempdir()?;
    let mut process = Process::open(directory.path())?;
    process.submit(&workflow)?;
    let mut rows = 0;
    for _ in 0..64 {
        process.runtime.tick_all()?;
        if process.ended() {
            break;
        }
        let events = process.events()?;
        if crash {
            let live = process.state(&workflow)?;
            drop(process);
            process = Process::open(directory.path())?;
            process
                .runtime
                .recover_and_resume(RUN)
                .map_err(|error| format!("{error} after {:?}", shape(&events)))?;
            process.runtime.tick_all()?;
            if process.ended() {
                break;
            }
            // Between two suspensions the reopened run has already gone on.
            if process.events()?.len() == events.len() && process.state(&workflow)? != live {
                let back = process.state(&workflow)?;
                return Err(format!("reopened {back}\nlive     {live}").into());
            }
        }
        let settled = process.settle(&workflow, late)?;
        if !settled && process.events()?.len() == rows {
            break;
        }
        rows = process.events()?.len();
    }
    if process.ended() {
        let reason = process.runtime.recover_product(RUN)?.cannot_resume_reason();
        if reason != Some("terminal_state") {
            return Err(format!("an ended run is reported as {reason:?}").into());
        }
    }
    Ok(shape(&process.events()?))
}

#[test]
fn a_crash_after_every_tick_changes_nothing() -> TestResult {
    let mut failures = Vec::new();
    for (name, source) in plans() {
        let late = name.contains("late");
        let expected = drive(&source, late, false).map_err(|error| format!("{name}: {error}"))?;
        match drive(&source, late, true) {
            Ok(found) if found == expected => {}
            Ok(found) => failures.push(format!("{name}: {found:?}\n  not {expected:?}")),
            Err(error) => failures.push(format!("{name}: {error}")),
        }
    }
    failures
        .is_empty()
        .then_some(())
        .ok_or_else(|| failures.join("\n").into())
}
