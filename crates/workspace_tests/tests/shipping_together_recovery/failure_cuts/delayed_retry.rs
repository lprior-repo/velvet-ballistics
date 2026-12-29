#![forbid(unsafe_code)]

//! A delayed retry inside each composite: the process dies while the timer is
//! pending, and the reopened run must continue exactly like one that never died.

use super::support::{Case, RUN, TestResult};
use vb_core::action::{ActionFailureCode, ActionOutputReady, ActionTicket};
use vb_core::{SlotValue, Taint};
use vb_runtime::RuntimeError;
use vb_runtime::runtime::Runtime;
use vb_storage::JournalEvent;

const HEAD: &str = "version: velvet-ballistics/v1\nname: delayed_retry\nwhen: {manual: {}}\ninputs: {payload: {is: list, of: number, max: 4}}\nsteps:\n";
const TAIL: &str = "  - id: done\n    finish: {result: '$step.group'}\n";
const WORK: &str =
    "try_again: {max_attempts: 2, delay: '5ms'}\n@do: {action: '0', input: '$input.payload'}\n";

const LOOPS: [(&str, &str); 4] = [
    (
        "for_each before",
        "for_each:\n      variable: entry\n      input: $input.payload\n",
    ),
    (
        "reduce before",
        "reduce:\n      variable: total\n      input: $input.payload\n      initial: '0'\n",
    ),
    (
        "collect before",
        "collect:\n      variable: batch\n      source: \"$input.payload\"\n      pages: 2\n      items: 1\n",
    ),
    ("repeat before", "repeat:\n      max_attempts: 2\n"),
];

fn work(id: &str, indent: usize) -> String {
    let pad = " ".repeat(indent);
    let body = WORK.replace('@', &format!("{pad}  "));
    format!("{pad}- id: {id}\n{pad}  {body}")
}

fn cases() -> Vec<(&'static str, String)> {
    let loop_of = |head: &str| {
        format!(
            "{HEAD}  - id: group\n    {head}      steps:\n{}{TAIL}",
            work("work", 8)
        )
    };
    let branches = |inner: String| {
        format!(
            "{HEAD}  - id: group\n    together:\n      branches:\n        - label: a\n          steps:\n{inner}        - label: b\n          steps:\n{}{TAIL}",
            work("second", 12)
        )
    };
    let each_in_branch = format!(
        "            - id: inner\n              for_each:\n                variable: entry\n                input: $input.payload\n                steps:\n{}",
        work("third", 18)
    );
    let together_in_each = format!(
        "together:\n            branches:\n              - label: a\n                steps:\n{}              - label: b\n                steps:\n{}",
        work("first", 18),
        work("second", 18)
    );
    // The first branch divides by zero and leaves the block for its handler,
    // which then retries work of its own.
    let abandoned = format!(
        "{HEAD}  - id: block\n    on_error: {{handler: group}}\n    together:\n      branches:\n        - label: a\n          steps:\n            - id: ok\n              set: {{output: ok, value: '1'}}\n        - label: b\n          steps:\n            - id: fault\n              set: {{output: fault, value: '1 / (count($input.payload) - 2)'}}\n{}{TAIL}",
        work("group", 2)
    );
    let then_later = |head: &str| {
        format!(
            "{HEAD}  - id: first\n    {head}      steps:\n{}{}{TAIL}",
            work("work", 8),
            work("group", 2)
        )
    };
    // Every pass fails for good and is handled, then a later step retries.
    let handled = |head: &str| {
        format!(
            "{HEAD}  - id: first\n    {head}      steps:\n{}        - id: handled\n          set: {{output: handled, value: '1'}}\n{}{TAIL}",
            work("doomed", 8).replace("do:", "on_error: {handler: handled}\n          do:"),
            work("group", 2)
        )
    };
    let mut cases = vec![
        ("plain", format!("{HEAD}{}{TAIL}", work("group", 2))),
        (
            "for_each",
            loop_of("for_each:\n      variable: entry\n      input: $input.payload\n"),
        ),
        (
            "reduce",
            loop_of(
                "reduce:\n      variable: total\n      input: $input.payload\n      initial: '0'\n",
            ),
        ),
        (
            "collect",
            loop_of(
                "collect:\n      variable: batch\n      source: \"$input.payload\"\n      pages: 2\n      items: 1\n",
            ),
        ),
        ("repeat", loop_of("repeat:\n      max_attempts: 2\n")),
        ("together", branches(work("first", 12))),
        ("for_each in a branch", branches(each_in_branch)),
        (
            "together in for_each",
            format!(
                "{HEAD}  - id: group\n    for_each:\n      variable: entry\n      input: $input.payload\n      steps:\n        - id: inner\n          {together_in_each}{TAIL}"
            ),
        ),
        ("abandoned together", abandoned),
    ];
    cases.extend(LOOPS.map(|(name, head)| (name, then_later(head))));
    cases.extend(LOOPS.map(|(name, head)| (name, handled(head))));
    cases
}

#[derive(Clone, Copy, PartialEq)]
enum Crash {
    Never,
    AtTimers,
    AtActions,
}

/// Runs to completion, failing the first try of every invocation that may be
/// retried, and dropping and reopening the runtime at each boundary `crash` names.
fn drive(case: &Case, crash: Crash) -> TestResult<(Vec<String>, usize)> {
    let (mut journal, mut runtime) = case.open()?;
    runtime.activate_owned_submission(RUN, case.source_digest)?;
    let mut crashes = 0usize;
    for _ in 0..512 {
        runtime.tick_all()?;
        if runtime.counters_snapshot().runs_completed == 1 {
            return Ok((shape(&case.events(&journal)?), crashes));
        }
        if runtime.counters_snapshot().runs_failed > 0 {
            return Err(format!("run failed: {:?}", runtime.list_events(RUN)?).into());
        }
        let ticket = pending(case, &runtime);
        let here = if ticket.is_some() {
            Crash::AtActions
        } else {
            Crash::AtTimers
        };
        if crash == here && (ticket.is_some() || runtime.capture_timer_entry(RUN).is_ok()) {
            let live = snapshot(&runtime)?;
            drop(runtime);
            drop(journal);
            (journal, runtime) = case.open()?;
            runtime.recover_and_resume(RUN)?;
            runtime.tick_all()?;
            if snapshot(&runtime)? != live || pending(case, &runtime) != ticket {
                return Err("reopened run differs from the live run".into());
            }
            crashes = crashes.checked_add(1).ok_or("crash count overflow")?;
        }
        if let Some(ticket) = ticket {
            settle(case, &mut runtime, ticket)?;
        } else if let Ok(timer) = runtime.capture_timer_entry(RUN) {
            std::thread::sleep(
                timer
                    .deadline
                    .saturating_duration_since(std::time::Instant::now()),
            );
            runtime.timer_entry_fired(timer)?;
        }
    }
    Err("run did not finish".into())
}

fn snapshot(runtime: &Runtime) -> Result<impl PartialEq + std::fmt::Debug + use<>, RuntimeError> {
    let state = runtime.inspect_run_state(RUN)?;
    Ok((state.frame.checkpoint_v1(), state.store.checkpoint_v1()))
}

fn pending(case: &Case, runtime: &Runtime) -> Option<ActionTicket> {
    (0..case.workflow.node_count())
        .find_map(|step| runtime.lookup_pending_action_ticket(RUN, u64::from(step)))
}

fn settle(case: &Case, runtime: &mut Runtime, ticket: ActionTicket) -> TestResult {
    let name = case
        .workflow
        .to_parts()
        .step_names
        .get(ticket.step.as_usize())
        .cloned();
    if (ticket.attempt == 1 && ticket.capacity > 1)
        || name.is_some_and(|name| name.contains("doomed"))
    {
        return Ok(runtime.fail_action(ticket, ActionFailureCode::Timeout.into())?);
    }
    let output_slot = case
        .workflow
        .node(ticket.step)
        .and_then(|node| node.output.slot())
        .ok_or("missing output slot")?;
    let value = SlotValue::I64(i64::from(ticket.step.get()));
    let encoded = postcard::to_allocvec(&value)?;
    Ok(runtime.complete_action_with_output(
        ticket,
        ActionOutputReady {
            output_slot,
            value,
            taint: Taint::Clean,
            encoded_len: u32::try_from(encoded.len())?,
        },
    )?)
}

/// The history without resume rows, sequence numbers and wall-clock data.
fn shape(events: &[JournalEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|event| match event {
            JournalEvent::RunResumed { .. } | JournalEvent::RunBudgetOriginEvent { .. } => None,
            JournalEvent::StepStarted { step, attempt, .. } => {
                Some(format!("start {step:?} {attempt}"))
            }
            JournalEvent::StepSucceeded { step, output, .. } => {
                Some(format!("done {step:?} {output:?}"))
            }
            // The extra bytes of a page hold its wall-clock time; the checkpoints
            // compare them.
            JournalEvent::SlotWrittenEvent { slot, value, .. } => {
                Some(format!("write {slot:?} {value:?}"))
            }
            JournalEvent::ActionScheduledTicket { ticket, .. } => Some(format!(
                "schedule {:?} seq {:?} try {}",
                ticket.step, ticket.seq, ticket.attempt
            )),
            other => Some(format!("{:?}", std::mem::discriminant(other))),
        })
        .collect()
}

/// The same loops without retries, each naming a handler for its own failure.
/// The last one fails in its second pass and leaves for the handler.
fn handled_composites() -> Vec<(&'static str, String)> {
    let once = |id: &str, indent: usize| {
        let pad = " ".repeat(indent);
        format!("{pad}- id: {id}\n{pad}  do: {{action: '0', input: '$input.payload'}}\n")
    };
    let guarded = |head: &str, body: String| {
        format!(
            "{HEAD}  - id: first\n    on_error: {{handler: group}}\n    {head}      steps:\n{body}{}{TAIL}",
            once("group", 2)
        )
    };
    let mut cases: Vec<_> = LOOPS
        .map(|(name, head)| (name, guarded(head, once("work", 8))))
        .into();
    let fault = "        - id: fault\n          set: {output: fault, value: '1 / (count($input.payload) - 2)'}\n";
    cases.extend(LOOPS.map(|(name, head)| (name, guarded(head, once("work", 8) + fault))));
    // A wait that times out in every pass and is handled in the loop.
    let wait = "        - id: until\n          set: {output: until, value: '1'}\n        - id: late\n          on_error: {handler: work}\n          wait: {event: '$step.until', timeout: '$step.until'}\n";
    cases.extend(
        LOOPS.map(|(name, head)| (name, guarded(head, wait.to_owned() + &once("work", 8)))),
    );
    cases
}

fn check(cases: Vec<(&'static str, String)>, crash: Crash) -> TestResult {
    let mut failures = Vec::new();
    for (index, (name, source)) in cases.into_iter().enumerate() {
        let run = |crash| Case::with_list(source.clone()).and_then(|case| drive(&case, crash));
        match (run(Crash::Never), run(crash)) {
            (Ok((expected, _)), Ok((events, crashes))) if crashes > 0 && events == expected => {}
            (Ok(_), Ok((_, crashes))) => {
                failures.push(format!(
                    "{index} {name}: history differs, {crashes} crashes"
                ));
            }
            (Err(error), _) => failures.push(format!("{index} {name} without a crash: {error}")),
            (_, Err(error)) => failures.push(format!("{index} {name}: {error}")),
        }
    }
    failures
        .is_empty()
        .then_some(())
        .ok_or_else(|| failures.join("\n").into())
}

#[test]
fn a_crash_during_any_delayed_retry_changes_nothing() -> TestResult {
    check(cases(), Crash::AtTimers)
}

#[test]
fn a_crash_during_any_action_of_a_retried_composite_changes_nothing() -> TestResult {
    check(cases(), Crash::AtActions)
}

#[test]
fn a_crash_inside_a_composite_with_a_handler_changes_nothing() -> TestResult {
    check(handled_composites(), Crash::AtActions)
}
