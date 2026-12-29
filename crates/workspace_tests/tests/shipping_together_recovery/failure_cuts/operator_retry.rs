#![forbid(unsafe_code)]

//! An operator retry starts the next run attempt from the durable checkpoint.
//! The process may die at any later point; the reopened run must continue
//! exactly like one that never died.

use super::support::{Case, RUN, TestResult};
use std::sync::Arc;
use vb_core::action::{
    ActionFailure, ActionFailureCode, ActionOutputReady, ActionTicket, RetryPolicy,
};
use vb_core::{SlotValue, Taint};
use vb_runtime::run_checkpoint::RunCheckpointV1;
use vb_runtime::runtime::Runtime;
use vb_runtime::shard::AskAnswer;
use vb_storage::{EventSeq, FjallJournal, JournalEvent};

const HEAD: &str = "version: velvet-ballistics/v1\nname: operator_retry\nwhen: {manual: {}}\ninputs: {payload: {is: list, of: number, max: 4}}\nvars: {prompt: 'Go on?'}\nsteps:\n";
const TAIL: &str = "  - id: done\n    finish: {result: '$step.group'}\n";
const PLAIN: &str = "@do: {action: '0', input: '$input.payload'}\n";
const DELAYED: &str =
    "try_again: {max_attempts: 2, delay: '5ms'}\n@do: {action: '0', input: '$input.payload'}\n";
const IMMEDIATE: &str =
    "try_again: {max_attempts: 2, delay: '0ms'}\n@do: {action: '0', input: '$input.payload'}\n";

fn step(id: &str, indent: usize, body: &str) -> String {
    let pad = " ".repeat(indent);
    let inner = format!("{pad}  ");
    let body = body.replace('@', &inner);
    let body = body.strip_prefix(&inner).unwrap_or(&body);
    format!("{pad}- id: {id}\n{pad}  {body}")
}

const LOOPS: [(&str, &str); 4] = [
    (
        "for_each",
        "for_each:\n      variable: entry\n      input: $input.payload\n",
    ),
    (
        "reduce",
        "reduce:\n      variable: total\n      input: $input.payload\n      initial: '0'\n",
    ),
    (
        "collect",
        "collect:\n      variable: batch\n      source: \"$input.payload\"\n      pages: 2\n      items: 1\n",
    ),
    ("repeat", "repeat:\n      max_attempts: 2\n"),
];

fn cases() -> Vec<(String, String)> {
    let mut cases = Vec::new();
    for (policy, work) in [
        ("once", PLAIN),
        ("delayed", DELAYED),
        ("immediate", IMMEDIATE),
        ("spent delayed", DELAYED),
        ("spent immediate", IMMEDIATE),
    ] {
        let mut add = |name: &str, steps: String| {
            cases.push((format!("{policy} {name}"), format!("{HEAD}{steps}{TAIL}")));
        };
        add("plain", step("group", 2, work));
        add(
            "second step",
            step("first", 2, work) + &step("group", 2, work),
        );
        for (name, head) in LOOPS {
            add(
                name,
                format!(
                    "  - id: group\n    {head}      steps:\n{}",
                    step("work", 8, work)
                ),
            );
        }
        add(
            "together",
            format!(
                "  - id: group\n    together:\n      branches:\n        - label: a\n          steps:\n{}        - label: b\n          steps:\n{}",
                step("first", 12, work),
                step("second", 12, work)
            ),
        );
        let suspended = |indent| {
            step("soon", indent, "set: {output: soon, value: '1'}\n")
                + &step("question", indent, "ask: {prompt: '$vars.prompt'}\n")
                + &step("pause", indent, "wait: {timeout: '$step.soon'}\n")
        };
        add(
            "before an ask and a wait",
            step("first", 2, work) + &suspended(2) + &step("group", 2, work),
        );
        for (name, head) in LOOPS {
            add(
                &format!("{name} with an ask and a wait"),
                format!(
                    "  - id: group\n    {head}      steps:\n{}{}{}",
                    step("before", 8, work),
                    suspended(8),
                    step("after", 8, work)
                ),
            );
        }
        add(
            "handled failure first",
            step(
                "doomed",
                2,
                "on_error: {handler: group}\n@do: {action: '0', input: '$input.payload'}\n",
            ) + &step("group", 2, work),
        );
    }
    cases
}

/// The plans to crash after every write. Each boundary of a write is in one of
/// them: a retried action with its own timer, in and around each kind of block.
const EVERY_WRITE: [&str; 7] = [
    "once plain",
    "immediate second step",
    "delayed second step",
    "delayed for_each",
    "delayed collect",
    "delayed together",
    "delayed before an ask and a wait",
];

/// What stops the process after the first operator retry.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Crash {
    Never,
    AtSuspension,
    /// Every journal write after the first retry survives, up to this many.
    AfterWrites(usize),
}

struct Outcome {
    history: Vec<String>,
    crashes: usize,
    retries: usize,
}

struct Drive<'a> {
    case: &'a Case,
    /// The invocations, counted over the whole history, that fail for good.
    doomed: &'a [usize],
    crash: Crash,
    /// A doomed invocation times out until no try is left.
    spend: bool,
    settled: usize,
    retries: usize,
    crashes: usize,
}

impl Drive<'_> {
    fn run(mut self) -> TestResult<Outcome> {
        // Activation itself takes the first writes.
        let (mut journal, mut runtime) = match self.crash {
            Crash::AfterWrites(writes) if self.doomed.is_empty() => {
                self.case.open_write_limited(writes)?
            }
            _ => self.case.open()?,
        };
        runtime.activate_owned_submission(RUN, self.case.source_digest)?;
        for _ in 0..512 {
            let ticked = runtime.tick_all();
            if ticked.is_err() && matches!(self.crash, Crash::AfterWrites(_)) {
                self.crash = Crash::Never;
                self.crashes = self
                    .crashes
                    .checked_add(1)
                    .ok_or("crashes count overflow")?;
                drop(runtime);
                drop(journal);
                (journal, runtime) = self.case.open()?;
                self.reopen(&journal, &runtime)?;
                continue;
            }
            ticked?;
            if runtime.counters_snapshot().runs_completed == 1 {
                let events = self.case.events(&journal)?;
                if runtime.recover_product(RUN)?.cannot_resume_reason() != Some("terminal_state") {
                    return Err("a finished run is not reported as terminal".into());
                }
                return Ok(Outcome {
                    history: shape(&events),
                    crashes: self.crashes,
                    retries: self.retries,
                });
            }
            if runtime.counters_snapshot().runs_failed > 0 {
                drop(runtime);
                drop(journal);
                (journal, runtime) = self.open_for_retry()?;
                if runtime.recover_product(RUN)?.cannot_resume_reason() != Some("terminal_state") {
                    return Err("a failed run is not reported as terminal".into());
                }
                retry(&runtime, &self.case.events(&journal)?)?;
                continue;
            }
            if self.crash == Crash::AtSuspension && self.retries > 0 {
                (journal, runtime) = self.restart(journal, runtime)?;
            }
            // A cut that fires while settling shows up as an error of the next tick.
            if let Err(error) = self.settle(&mut runtime)
                && !matches!(self.crash, Crash::AfterWrites(_))
            {
                return Err(error);
            }
        }
        Err(format!(
            "run did not finish: {:?}",
            shape(&self.case.events(&journal)?)
        )
        .into())
    }

    fn open_for_retry(&mut self) -> TestResult<(Arc<FjallJournal>, Runtime)> {
        self.retries = self
            .retries
            .checked_add(1)
            .ok_or("retries count overflow")?;
        if self.retries > self.doomed.len() {
            return Err("the run failed without a doomed invocation".into());
        }
        match self.crash {
            Crash::AfterWrites(writes) if self.retries == 1 => self.case.open_write_limited(writes),
            _ => self.case.open(),
        }
    }

    /// Recovers whatever the cut left: an unconsumed checkpoint is retried again.
    fn reopen(&self, journal: &FjallJournal, runtime: &Runtime) -> TestResult {
        let events = self.case.events(journal)?;
        if matches!(events.last(), Some(JournalEvent::RetryCheckpoint { .. })) {
            if runtime.recover_and_resume(RUN).is_ok() {
                return Err("an unconsumed retry checkpoint resumed by itself".into());
            }
            return retry(runtime, &events);
        }
        runtime
            .recover_and_resume(RUN)
            .map_err(|error| format!("{error} after {:?}", shape(&events)).into())
    }

    fn restart(
        &mut self,
        journal: Arc<FjallJournal>,
        runtime: Runtime,
    ) -> TestResult<(Arc<FjallJournal>, Runtime)> {
        let ticket = pending(self.case, &runtime);
        let ask = runtime.current_pending_ask_ticket(RUN);
        if ticket.is_none() && ask.is_none() && runtime.capture_timer_entry(RUN).is_err() {
            return Ok((journal, runtime));
        }
        let live = snapshot(&runtime)?;
        drop(runtime);
        drop(journal);
        let (journal, mut runtime) = self.case.open()?;
        self.reopen(&journal, &runtime)?;
        runtime.tick_all()?;
        let reopened = snapshot(&runtime)?;
        if reopened != live {
            return Err(format!("reopened {reopened}\nlive     {live}").into());
        }
        if pending(self.case, &runtime) != ticket || runtime.current_pending_ask_ticket(RUN) != ask
        {
            return Err("reopened run holds another ticket".into());
        }
        self.crashes = self
            .crashes
            .checked_add(1)
            .ok_or("crashes count overflow")?;
        Ok((journal, runtime))
    }

    fn settle(&mut self, runtime: &mut Runtime) -> TestResult {
        if let Some(ticket) = pending(self.case, runtime) {
            let ordinal = self.settled;
            if self.settle_action(runtime, ticket, ordinal)? {
                self.settled = self
                    .settled
                    .checked_add(1)
                    .ok_or("settled count overflow")?;
            }
        } else if let Some(ticket) = runtime.current_pending_ask_ticket(RUN) {
            runtime.answer_ask(AskAnswer::new(
                ticket,
                ticket.answer_slot(),
                SlotValue::I64(5),
                Taint::Clean,
            ))?;
        } else if let Ok(timer) = runtime.capture_timer_entry(RUN) {
            std::thread::sleep(
                timer
                    .deadline
                    .saturating_duration_since(std::time::Instant::now()),
            );
            runtime.timer_entry_fired(timer)?;
        }
        Ok(())
    }

    /// Returns whether this settles an invocation that `doomed` counts.
    fn settle_action(
        &self,
        runtime: &mut Runtime,
        ticket: ActionTicket,
        ordinal: usize,
    ) -> TestResult<bool> {
        let parts = self.case.workflow.to_parts();
        let name = parts.step_names.get(ticket.step.as_usize());
        let handled = name.is_some_and(|name| name.contains("doomed"));
        if handled || self.doomed.contains(&ordinal) {
            if self.spend && ticket.capacity > 1 {
                runtime.fail_action(ticket, ActionFailureCode::Timeout.into())?;
                return Ok(!handled && ticket.attempt == ticket.capacity);
            }
            reject(runtime, ticket)?;
            return Ok(!handled);
        }
        if ticket.attempt < ticket.capacity {
            runtime.fail_action(ticket, ActionFailureCode::Timeout.into())?;
            return Ok(false);
        }
        complete(self.case, runtime, ticket)?;
        Ok(true)
    }
}

fn reject(runtime: &Runtime, ticket: ActionTicket) -> TestResult {
    let failure = ActionFailure {
        code: ActionFailureCode::Rejected,
        retry_policy: RetryPolicy::NonRetryable,
        taint: Taint::Clean,
        detail: None,
        encoded_len: 0,
    };
    Ok(runtime.fail_action(ticket, failure)?)
}

fn complete(case: &Case, runtime: &mut Runtime, ticket: ActionTicket) -> TestResult {
    let output_slot = case
        .workflow
        .node(ticket.step)
        .and_then(|node| node.output.slot())
        .ok_or("missing output slot")?;
    let value = SlotValue::I64(i64::from(ticket.step.get()));
    let encoded_len = u32::try_from(postcard::to_allocvec(&value)?.len())?;
    let output = ActionOutputReady {
        output_slot,
        value,
        taint: Taint::Clean,
        encoded_len,
    };
    Ok(runtime.complete_action_with_output(ticket, output)?)
}

/// Drives the run to its next action.
pub(super) fn next_ticket(case: &Case, runtime: &mut Runtime) -> TestResult<ActionTicket> {
    for _ in 0..64 {
        runtime.tick_all()?;
        if let Some(ticket) = pending(case, runtime) {
            return Ok(ticket);
        }
    }
    Err("no action was dispatched".into())
}

pub(super) fn complete_next(case: &Case, runtime: &mut Runtime) -> TestResult {
    let ticket = next_ticket(case, runtime)?;
    complete(case, runtime, ticket)
}

pub(super) fn fail_for_good(case: &Case, runtime: &mut Runtime) -> TestResult {
    let ticket = next_ticket(case, runtime)?;
    reject(runtime, ticket)
}

pub(super) fn retry(runtime: &Runtime, events: &[JournalEvent]) -> TestResult {
    let Some(JournalEvent::RetryCheckpoint { payload, seq, .. }) = events.last() else {
        return Err("a failed run has no retry checkpoint".into());
    };
    let checkpoint: RunCheckpointV1 = postcard::from_bytes(payload)?;
    let next = seq.get().checked_add(1).ok_or("sequence overflow")?;
    Ok(runtime.recover_retry(RUN, checkpoint, EventSeq::new(next))?)
}

/// Everything the engine carries for a run, as text.
fn snapshot(runtime: &Runtime) -> TestResult<String> {
    let state = runtime.inspect_run_state(RUN)?;
    Ok(format!(
        "attempt {} frame {:?} store {:?} tries {:?} bytes {} collect {:?}",
        state.run_attempt,
        state.frame.checkpoint_v1(),
        state.store.checkpoint_v1(),
        state.action_attempts,
        state.journal_bytes_written,
        state.collect_states.checkpoint_v1(),
    ))
}

pub(super) fn pending(case: &Case, runtime: &Runtime) -> Option<ActionTicket> {
    (0..case.workflow.node_count())
        .find_map(|step| runtime.lookup_pending_action_ticket(RUN, u64::from(step)))
}

/// The history without sequence numbers, fencing tokens and wall-clock data.
fn shape(events: &[JournalEvent]) -> Vec<String> {
    events
        .iter()
        .map(|event| match event {
            JournalEvent::StepStarted { step, attempt, .. } => {
                format!("start {} run {attempt}", step.get())
            }
            JournalEvent::StepSucceeded { step, output, .. } => {
                format!("done {} {output:?}", step.get())
            }
            JournalEvent::SlotWrittenEvent { slot, value, .. } => {
                format!("write {slot:?} {value:?}")
            }
            JournalEvent::ActionScheduledTicket { ticket, .. } => format!(
                "schedule {} seq {} run {} try {} key {}",
                ticket.step.get(),
                ticket.seq.get(),
                ticket.run_attempt,
                ticket.attempt,
                ticket.idempotency_key
            ),
            other => format!("{:?}", other.record_kind()),
        })
        .collect()
}

fn drive(name: &str, source: &str, doomed: &[usize], crash: Crash) -> TestResult<Outcome> {
    let case = Case::with_list(source.to_owned())?;
    Drive {
        case: &case,
        doomed,
        crash,
        spend: name.starts_with("spent"),
        settled: 0,
        retries: 0,
        crashes: 0,
    }
    .run()
}

fn check(
    doomed: &[usize],
    crashes: impl IntoIterator<Item = Crash> + Clone,
    plans: &[(String, String)],
    least: usize,
) -> TestResult {
    let mut failures = Vec::new();
    let mut checked = 0usize;
    for (name, source) in plans {
        let expected = match drive(name, source, doomed, Crash::Never) {
            Ok(expected) if expected.retries == doomed.len() => expected,
            // This plan has no invocation that late.
            Ok(_) => continue,
            Err(error) => {
                failures.push(format!("{name} without a crash: {error}"));
                continue;
            }
        };
        let mut crashed = false;
        for crash in crashes.clone() {
            match drive(name, source, doomed, crash) {
                Ok(cold) if cold.history != expected.history => failures.push(format!(
                    "{name} {crash:?}: history differs\n  {:?}\n  {:?}",
                    cold.history, expected.history
                )),
                // The run is shorter than this write limit.
                Ok(cold) if cold.crashes == 0 => break,
                Ok(_) => crashed = true,
                Err(error) => {
                    crashed = true;
                    failures.push(format!("{name} {crash:?}: {error}"));
                }
            }
        }
        if crashed {
            checked = checked.checked_add(1).ok_or("plan count overflow")?;
        }
    }
    if checked < least {
        failures.push(format!("only {checked} plans were retried"));
    }
    failures
        .is_empty()
        .then_some(())
        .ok_or_else(|| failures.join("\n").into())
}

fn check_every_write(doomed: &[usize]) -> TestResult {
    let mut plans = cases();
    plans.retain(|(name, _)| EVERY_WRITE.contains(&name.as_str()));
    let crashes = (0..24).map(Crash::AfterWrites);
    check(doomed, crashes, &plans, EVERY_WRITE.len())
}

#[test]
fn a_crash_after_an_operator_retry_changes_nothing() -> TestResult {
    check(&[0], [Crash::AtSuspension], &cases(), 30)
}

#[test]
fn a_crash_after_retrying_a_later_invocation_changes_nothing() -> TestResult {
    check(&[1], [Crash::AtSuspension], &cases(), 30)
}

#[test]
fn a_crash_after_two_operator_retries_in_a_row_changes_nothing() -> TestResult {
    check(&[0, 1], [Crash::AtSuspension], &cases(), 30)
}

#[test]
fn a_crash_after_any_journal_write_of_the_next_attempt_changes_nothing() -> TestResult {
    check_every_write(&[0])
}

#[test]
fn a_crash_after_any_journal_write_of_the_first_attempt_changes_nothing() -> TestResult {
    check_every_write(&[])
}

/// Starts a second attempt and leaves it waiting for its action or its timer.
fn second_attempt(case: &Case) -> TestResult<Runtime> {
    let (_, mut runtime) = case.activate()?;
    fail_for_good(case, &mut runtime)?;
    runtime.tick_all()?;
    drop(runtime);
    let (journal, runtime) = case.open()?;
    retry(&runtime, &case.events(&journal)?)?;
    Ok(runtime)
}

#[test]
fn a_retried_run_that_was_stopped_or_failed_again_is_over() -> TestResult {
    type End = fn(&Case, &mut Runtime) -> TestResult;
    let ends: [(&str, &str, End); 5] = [
        (
            "cancelled",
            PLAIN,
            |_, runtime| Ok(runtime.cancel_run(RUN)?),
        ),
        ("killed", PLAIN, |_, runtime| Ok(runtime.kill_run(RUN)?)),
        ("cancelled in a delay", DELAYED, |case, runtime| {
            let ticket = next_ticket(case, runtime)?;
            runtime.fail_action(ticket, ActionFailureCode::Timeout.into())?;
            runtime.tick_all()?;
            Ok(runtime.cancel_run(RUN)?)
        }),
        ("rejected", DELAYED, fail_for_good),
        ("failed in a later step", PLAIN, complete_next),
    ];
    for (name, work, end) in ends {
        let fault = if name == "failed in a later step" {
            "  - id: fault\n    set: {output: fault, value: '1 / (count($input.payload) - 2)'}\n"
        } else {
            ""
        };
        let case = Case::with_list(format!("{HEAD}{}{fault}{TAIL}", step("group", 2, work)))?;
        let mut runtime = second_attempt(&case)?;
        next_ticket(&case, &mut runtime)?;
        end(&case, &mut runtime)?;
        for _ in 0..4 {
            runtime.tick_all()?;
        }
        drop(runtime);
        let (journal, runtime) = case.open()?;
        let product = runtime
            .recover_product(RUN)
            .map_err(|error| format!("{name}: {error}"))?;
        if product.cannot_resume_reason() != Some("terminal_state") {
            let rows = shape(&case.events(&journal)?);
            return Err(format!("{name}: {product:?} after {rows:?}").into());
        }
    }
    Ok(())
}

/// The ask is charged when it is asked. The retry asks it again.
#[test]
fn an_expired_ask_that_is_retried_survives_a_crash() -> TestResult {
    let ask = "  - id: soon\n    set: {output: soon, value: '5'}\n  - id: group\n    ask: {prompt: '$vars.prompt', timeout: '$step.soon'}\n  - id: later\n    do: {action: '0', input: '$input.payload'}\n";
    let case = Case::with_list(format!("{HEAD}{ask}{TAIL}"))?;
    let (journal, mut runtime) = case.open()?;
    runtime.activate_owned_submission(RUN, case.source_digest)?;
    while runtime.capture_timer_entry(RUN).is_err() {
        runtime.tick_all()?;
    }
    expire(&mut runtime)?;
    if runtime.counters_snapshot().runs_failed != 1 {
        return Err("the expired ask did not fail the run".into());
    }
    drop((journal, runtime));
    let (journal, mut runtime) = case.open()?;
    retry(&runtime, &case.events(&journal)?)?;
    runtime.tick_all()?;
    let (live, ask) = (snapshot(&runtime)?, runtime.current_pending_ask_ticket(RUN));
    drop((journal, runtime));
    let (_, mut runtime) = case.open()?;
    runtime.recover_and_resume(RUN)?;
    runtime.tick_all()?;
    if snapshot(&runtime)? != live || runtime.current_pending_ask_ticket(RUN) != ask {
        return Err(format!("reopened {}\nlive     {live}", snapshot(&runtime)?).into());
    }
    expire(&mut runtime)?;
    drop(runtime);
    let (_, runtime) = case.open()?;
    match runtime.recover_product(RUN)?.cannot_resume_reason() {
        Some("terminal_state") => Ok(()),
        other => Err(format!("the run that expired twice is reported as {other:?}").into()),
    }
}

fn expire(runtime: &mut Runtime) -> TestResult {
    let timer = runtime.capture_timer_entry(RUN)?;
    let now = std::time::Instant::now();
    std::thread::sleep(timer.deadline.saturating_duration_since(now));
    runtime.timer_entry_fired(timer)?;
    runtime.tick_all()?;
    Ok(())
}
