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
    let body = WORK.replace('@', &" ".repeat(indent + 2));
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

/// Runs to completion, failing the first try of every invocation. With `crash`,
/// the runtime is dropped and reopened at every pending timer.
fn drive(case: &Case, crash: bool) -> TestResult<(Vec<String>, usize)> {
    let (mut journal, mut runtime) = case.open()?;
    runtime.activate_owned_submission(RUN, case.source_digest)?;
    let mut crashes = 0;
    for _ in 0..512 {
        runtime.tick_all()?;
        if runtime.counters_snapshot().runs_completed == 1 {
            return Ok((shape(&case.events(&journal)?), crashes));
        }
        if runtime.counters_snapshot().runs_failed > 0 {
            return Err(format!("run failed: {:?}", runtime.list_events(RUN)?).into());
        }
        if let Some(ticket) = pending(case, &runtime) {
            settle(case, &mut runtime, ticket)?;
        } else if let Ok(timer) = runtime.capture_timer_entry(RUN) {
            if crash {
                let live = snapshot(&runtime)?;
                drop(runtime);
                drop(journal);
                (journal, runtime) = case.open()?;
                runtime.recover_and_resume(RUN)?;
                runtime.tick_all()?;
                if snapshot(&runtime)? != live {
                    return Err("reopened run differs from the live run".into());
                }
                crashes += 1;
            }
            let timer = runtime.capture_timer_entry(RUN).unwrap_or(timer);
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
    if ticket.attempt == 1 || name.is_some_and(|name| name.contains("doomed")) {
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

#[test]
fn a_crash_during_any_delayed_retry_changes_nothing() -> TestResult {
    let mut failures = Vec::new();
    for (name, source) in cases() {
        let run = |crash| Case::with_list(source.clone()).and_then(|case| drive(&case, crash));
        match (run(false), run(true)) {
            (Ok((expected, _)), Ok((events, crashes))) if crashes > 0 && events == expected => {}
            (Ok(_), Ok((_, crashes))) => {
                failures.push(format!("{name}: history differs, {crashes} crashes"));
            }
            (Err(error), _) => failures.push(format!("{name} without a crash: {error}")),
            (_, Err(error)) => failures.push(format!("{name}: {error}")),
        }
    }
    failures
        .is_empty()
        .then_some(())
        .ok_or_else(|| failures.join("\n").into())
}
