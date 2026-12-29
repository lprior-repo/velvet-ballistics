#![forbid(unsafe_code)]

use super::super::case::{SOURCE, replace_event, truncate_events_after};
use super::{
    OTHER_RUN, OwnedCase, RETRY_ONLY_SOURCE, RUN, TestResult, action_step, pending_action,
    retry_timer, wait_for_retry, action_output, output_for,
};
use vb_core::{
    ActionTicket, CompiledNodeKind, SlotValue, StepIdx,
    action::{ActionFailure, ActionFailureCode},
};
use vb_runtime::{RuntimeError, runtime::Runtime};
use vb_storage::{FjallJournal, JournalEvent};
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

const SECOND_REPEAT: &str = "  - id: other_loop
    repeat:
      max_attempts: 2
      steps:
        - id: other_work
          do: {action: '0', input: '$input.seed'}
          on_error: {handler: other_recovered}
          then: other_join
        - id: other_recovered
          set: {output: other_signal, value: '99'}
        - id: other_join
          set: {output: other_result, value: '42'}
  - id: done
";

#[derive(serde::Deserialize)]
struct Row {
    case: String,
    accepted: bool,
    events: Vec<String>,
    tickets: Vec<(u64, u16, u64)>,
}

#[derive(serde::Deserialize)]
struct Oracle {
    handler_cases: Vec<Row>,
    batches: super::super::case::RetryBatches,
}

pub(super) fn expected(
    name: &str,
    case: &OwnedCase,
    retry: ActionTicket,
    events: &[JournalEvent],
) -> TestResult<bool> {
    let oracle: Oracle =
        serde_json::from_str(include_str!("../../fixtures/nested_repeat_retry.json"))?;
    let mut rows = oracle.handler_cases.iter().filter(|row| row.case == name);
    let row = rows.next().ok_or("missing handler decision")?;
    ensure!(rows.next().is_none())?;
    let history_tickets: &[_] =
        if name == "abandoned" || name == "foreign_handler" || name == "foreign_backedge" {
            row.tickets.get(..2).ok_or("missing two-ticket prefix")?
        } else {
            &row.tickets
        };
    super::super::case::check_retry_history(case, events, history_tickets, &oracle.batches)?;
    let start = events
        .iter()
        .position(|event| {
            matches!(event,
                JournalEvent::ActionScheduledTicket { ticket, .. } if *ticket == retry
            )
        })
        .ok_or("missing exhausted ticket")?;
    let suffix = events.get(start..).ok_or("missing handler history")?;
    let mut observed = Vec::with_capacity(suffix.len());
    for (offset, event) in suffix.iter().enumerate() {
        try_assert_eq!(event.run_id(), case.run)?;
        let index = start.checked_add(offset).ok_or("handler index overflow")?;
        try_assert_eq!(event.seq().get(), u64::try_from(index)?)?;
        observed.push(match event {
            JournalEvent::ActionScheduledTicket { ticket, .. } if *ticket == retry => "RetryIssued",
            JournalEvent::ActionScheduledTicket { ticket, .. } => {
                ensure!(ticket.seq > retry.seq && ticket.fencing_token > retry.fencing_token)?;
                ensure!(vb_core::action::action_ticket_has_valid_key(*ticket))?;
                try_assert_eq!(
                    *ticket,
                    ActionTicket {
                        seq: ticket.seq,
                        fencing_token: ticket.fencing_token,
                        idempotency_key: ticket.idempotency_key,
                        attempt: 1,
                        ..retry
                    }
                )?;
                "FreshTicket"
            }
            JournalEvent::ActionFailedEvent {
                step,
                action,
                attempt,
                ..
            } if (*step, *action, *attempt) == (retry.step, retry.action, retry.capacity) => {
                "CapacityFailure"
            }
            JournalEvent::ActionAbandoned { ticket, .. } if *ticket == retry => "Abandoned",
            JournalEvent::RunCancelled { .. } => "RunCancelled",
            JournalEvent::RunFailedEvent { attempt: 1, .. } => "RunFailed",
            JournalEvent::RetryCheckpoint {
                step,
                attempt: 2,
                payload,
                payload_digest,
                seq,
                ..
            } if *step == retry.step => {
                try_assert_eq!(blake3::hash(payload).as_bytes(), payload_digest)?;
                let record = vb_runtime::run_checkpoint::decode_checkpoint_payload(payload)?;
                try_assert_eq!(
                    (record.run_id, record.retry_step, record.run_attempt.get()),
                    (case.run, *step, 2)
                )?;
                try_assert_eq!(record.prior_seq.checked_add(1), Some(seq.get()))?;
                "RetryCheckpoint"
            }
            other => control_effect(case, retry.step, other)?,
        });
    }
    try_assert_eq!(observed, row.events)?;
    Ok(row.accepted)
}

fn control_effect(
    case: &OwnedCase,
    action: StepIdx,
    event: &JournalEvent,
) -> TestResult<&'static str> {
    let (handler, control) = owners(case, action, false)?;
    let node = |id| case.workflow.node(id).ok_or("missing control node");
    let next = |id| node(id)?.routing.next.step().ok_or("missing control edge");
    let join = next(handler)?;
    let copy = next(join)?;
    try_assert_eq!((next(copy)?, next(control)?), (control, action))?;
    for (id, expected, start, write, success) in [
        (
            handler,
            99,
            "HandlerStart",
            "HandlerWrite",
            "HandlerSucceeded",
        ),
        (join, 42, "JoinStart", "JoinWrite", "JoinSucceeded"),
        (copy, 42, "CopyStart", "CopyWrite", "CopySucceeded"),
        (
            control,
            (2_i64 << 32) | 1,
            "RepeatStart",
            "RepeatWrite",
            "Backedge",
        ),
    ] {
        let out = node(id)?.output.slot().ok_or("control output missing")?;
        match event {
            JournalEvent::StepStarted {
                step, attempt: 1, ..
            } if *step == id => return Ok(start),
            JournalEvent::SlotWrittenEvent {
                slot,
                value: Some(bytes),
                attempt: 1,
                ..
            } if *slot == out => {
                try_assert_eq!(
                    postcard::from_bytes::<SlotValue>(bytes)?,
                    SlotValue::I64(expected)
                )?;
                return Ok(write);
            }
            JournalEvent::StepSucceeded { step, output, .. } if (*step, *output) == (id, out) => {
                return Ok(success);
            }
            _ => {}
        }
    }
    if let JournalEvent::StepStarted {
        step, attempt: 1, ..
    } = event
    {
        if *step == action {
            return Ok("BodyStart");
        }
        let (foreign_handler, foreign_control) = owners(case, action, true)?;
        if *step == foreign_handler {
            return Ok("ForeignStart");
        }
        if *step == foreign_control {
            return Ok("ForeignCheck");
        }
    }
    Err(format!("unexpected handler effect {event:?}").into())
}

pub(super) fn exhaust(
    case: &OwnedCase,
    journal: &FjallJournal,
    runtime: &mut Runtime,
    step: StepIdx,
    bound: usize,
) -> TestResult<ActionTicket> {
    let first = pending_action(runtime, journal, case, step, bound)?;
    runtime.fail_action(first, ActionFailure::from(ActionFailureCode::Timeout))?;
    runtime.tick_all()?;
    let events = journal.events_for_run_full(case.run)?;
    let timer = retry_timer(&events, first)?;
    let retry = wait_for_retry(runtime, journal, case, step, &timer)?;
    try_assert_eq!(retry.attempt, retry.capacity)?;
    runtime.fail_action(retry, ActionFailure::from(ActionFailureCode::Timeout))?;
    runtime.tick_all()?;
    Ok(retry)
}

#[test]
fn unhandled_exhaustion_stays_terminal_after_reopen() -> TestResult {
    let case = OwnedCase::new_from_source(OTHER_RUN, RETRY_ONLY_SOURCE)?;
    let step = action_step(&case)?;
    let (journal, mut runtime) = case.activate()?;
    let retry = exhaust(&case, &journal, &mut runtime, step, 128)?;
    let events = journal.events_for_run_full(case.run)?;
    ensure!(
        events
            .iter()
            .any(|e| matches!(e, JournalEvent::RunFailedEvent { .. }))
    )?;
    try_assert_eq!(
        events
            .iter()
            .filter(|event| matches!(event, JournalEvent::ActionScheduledTicket { .. }))
            .count(),
        2
    )?;
    drop(runtime);
    drop(journal);
    let accepted = expected("unhandled", &case, retry, &events)?;
    try_assert_eq!(accepted, false)?;
    for _ in 0..2 {
        let (journal, runtime) = case.open()?;
        let product = runtime.recover_product(case.run)?;
        try_assert_eq!(product.is_resumable(), accepted)?;
        try_assert_eq!(product.cannot_resume_reason(), Some("terminal_state"))?;
        ensure!(matches!(
            runtime.recover_and_resume(case.run),
            Err(RuntimeError::RecoveryCannotResume { .. })
        ))?;
        try_assert_eq!(
            runtime.lookup_pending_action_ticket(case.run, u64::from(step.get())),
            None
        )?;
        try_assert_eq!(journal.events_for_run_full(case.run)?, events)?;
    }
    Ok(())
}

pub(super) fn owners(
    case: &OwnedCase,
    step: StepIdx,
    other: bool,
) -> TestResult<(StepIdx, StepIdx)> {
    let nodes = (0..case.workflow.node_count()).map(StepIdx::new);
    let action = nodes
        .clone()
        .filter_map(|id| case.workflow.node(id))
        .find(|n| matches!(n.kind, CompiledNodeKind::Do { .. }) && ((n.id != step) == other))
        .ok_or("action owner missing")?;
    let handler = action.routing.error.handler().ok_or("handler missing")?;
    let control = nodes
        .into_iter()
        .find_map(|id| {
            case.workflow
                .loop_region(id)
                .filter(|r| r.body() <= action.id && action.id < r.control())
                .map(|r| r.control())
        })
        .ok_or("Repeat owner missing")?;
    Ok((handler, control))
}

pub(super) fn cut(
    events: &[JournalEvent],
    case: &OwnedCase,
    retry: ActionTicket,
    name: &str,
) -> TestResult<(JournalEvent, String)> {
    let (handler, control) = owners(case, retry.step, false)?;
    let (foreign_handler, foreign_control) = owners(case, retry.step, true)?;
    let exhausted = events.iter().rposition(|e| matches!(e, JournalEvent::ActionFailedEvent { step, attempt, .. } if *step == retry.step && *attempt == retry.attempt)).ok_or("exhaustion missing")?;
    if name == "abandoned" {
        let seq = events.get(exhausted).ok_or("exhaustion missing")?.seq();
        return Ok((
            JournalEvent::ActionAbandoned {
                run: case.run,
                seq,
                ticket: retry,
            },
            vb_storage::recovery::RecoveryError::NonIdempotentActionBlocked {
                action: retry.action,
                step: retry.step,
            }
            .to_string(),
        ));
    }
    let (from, to, reason) = match name {
        "foreign_handler" => (
            handler,
            foreign_handler,
            "action failure outcome evidence missing",
        ),
        "foreign_backedge" => (
            control,
            foreign_control,
            "StepStarted differs from replay control edge",
        ),
        _ => return Err("unknown ownership cut".into()),
    };
    ensure!(from != to)?;
    let mut event = events
        .iter()
        .skip(exhausted)
        .find(|event| matches!(event, JournalEvent::StepStarted {step, ..} if *step == from))
        .ok_or("owned step start missing")?
        .clone();
    let JournalEvent::StepStarted { step, .. } = &mut event else {
        return Err("wrong record".into());
    };
    *step = to;
    Ok((event, reason.to_owned()))
}

fn ticket_count(events: &[JournalEvent]) -> usize {
    events
        .iter()
        .filter(|event| matches!(event, JournalEvent::ActionScheduledTicket { .. }))
        .count()
}

fn step_started_prefix(
    case: &OwnedCase,
    journal: &FjallJournal,
    runtime: &mut Runtime,
    target: StepIdx,
    bound: usize,
) -> TestResult<Vec<JournalEvent>> {
    for _ in 0..bound {
        let events = journal.events_for_run_full(case.run)?;
        if events
            .iter()
            .any(|event| matches!(event, JournalEvent::StepStarted { step, .. } if *step == target))
        {
            return Ok(events);
        }
        runtime.tick_all()?;
    }
    Err(format!("step {target:?} did not start within the bounded drive").into())
}

#[test]
fn abandoned_retry_has_no_handler_authority_and_cold_recovery_is_read_only() -> TestResult {
    let case = OwnedCase::new(RUN)?;
    let step = action_step(&case)?;
    let bound = usize::from(case.workflow.node_count())
        .checked_mul(64)
        .ok_or("drive bound")?;
    let (journal, mut runtime) = case.activate()?;
    let first = pending_action(&mut runtime, &journal, &case, step, bound)?;
    runtime.fail_action(first, ActionFailure::from(ActionFailureCode::Timeout))?;
    runtime.tick_all()?;
    let before_retry = journal.events_for_run_full(case.run)?;
    let timer = retry_timer(&before_retry, first)?;
    let retry = wait_for_retry(&mut runtime, &journal, &case, step, &timer)?;
    runtime.cancel_run(case.run)?;
    runtime.tick_all()?;
    let events = journal.events_for_run_full(case.run)?;
    ensure!(events.iter().any(
        |event| matches!(event, JournalEvent::ActionAbandoned { ticket, .. } if *ticket == retry)
    ))?;
    ensure!(
        events
            .iter()
            .any(|event| matches!(event, JournalEvent::RunCancelled { .. }))
    )?;
    let accepted = expected("abandoned", &case, retry, &events)?;
    try_assert_eq!(accepted, false)?;
    try_assert_eq!(ticket_count(&events), 2)?;
    drop(runtime);
    drop(journal);
    for _ in 0..2 {
        let (journal, runtime) = case.open()?;
        let durable = journal.events_for_run_full(case.run)?;
        try_assert_eq!(durable, events)?;
        let product = runtime.recover_product(case.run)?;
        try_assert_eq!(product.is_resumable(), false)?;
        try_assert_eq!(product.cannot_resume_reason(), Some("terminal_state"))?;
        ensure!(matches!(
            runtime.recover_and_resume(case.run),
            Err(RuntimeError::RecoveryCannotResume { .. })
        ))?;
        try_assert_eq!(
            runtime.lookup_pending_action_ticket(case.run, u64::from(step.get())),
            None
        )?;
        try_assert_eq!(journal.events_for_run_full(case.run)?, durable)?;
    }
    Ok(())
}

#[test]
fn foreign_handler_or_repeat_backedge_prefix_cannot_grant_authority() -> TestResult {
    for name in ["foreign_handler", "foreign_backedge"] {
        let source = SOURCE.replace("  - id: done\n", SECOND_REPEAT);
        let case = OwnedCase::new_from_source(RUN, &source)?;
        let step = action_step(&case)?;
        let bound = usize::from(case.workflow.node_count())
            .checked_mul(64)
            .ok_or("drive bound")?;
        let (journal, mut runtime) = case.activate()?;
        let retry = exhaust(&case, &journal, &mut runtime, step, bound)?;
        let (handler, control) = owners(&case, step, false)?;
        let target = if name == "foreign_handler" {
            handler
        } else {
            control
        };
        let events = step_started_prefix(&case, &journal, &mut runtime, target, bound)?;
        let (mut event, reason) = cut(&events, &case, retry, name)?;
        let last = events.last().ok_or("missing durable prefix")?.seq();
        let JournalEvent::StepStarted { step: replaced, .. } = &mut event else {
            return Err("ownership cut was not a step start".into());
        };
        let (foreign_handler, foreign_control) = owners(&case, retry.step, true)?;
        *replaced = if name == "foreign_handler" {
            foreign_handler
        } else {
            foreign_control
        };
        drop(runtime);
        drop(journal);
        replace_event(&case, &event)?;
        truncate_events_after(&case, event.seq(), last)?;
        let mut durable: Vec<_> = events
            .into_iter()
            .filter(|saved| saved.seq() <= event.seq())
            .collect();
        let saved = durable
            .iter_mut()
            .find(|saved| saved.seq() == event.seq())
            .ok_or("missing ownership cut")?;
        *saved = event.clone();
        try_assert_eq!(durable.last(), Some(&event))?;
        try_assert_eq!(ticket_count(&durable), 2)?;
        try_assert_eq!(expected(name, &case, retry, &durable)?, false)?;
        for _ in 0..2 {
            let (journal, runtime) = case.open()?;
            let before = journal.events_for_run_full(case.run)?;
            try_assert_eq!(before, durable)?;
            let result = runtime.recover_product(case.run);
            try_assert_eq!(
                result.as_ref().is_ok_and(|product| product.is_resumable()),
                false
            )?;
            let Err(RuntimeError::Recovery { error }) = result else {
                return Err(format!("{name}: unexpected recovery product: {result:?}").into());
            };
            if !error.contains(&reason) {
                return Err(format!("{name}: expected {reason}, got {error}").into());
            }
            try_assert_eq!(
                runtime.recover_and_resume(case.run),
                Err(RuntimeError::Recovery { error })
            )?;
            try_assert_eq!(
                runtime.lookup_pending_action_ticket(case.run, u64::from(step.get())),
                None
            )?;
            try_assert_eq!(journal.events_for_run_full(case.run)?, before)?;
        }
    }
    Ok(())
}

#[test]
fn cold_handler_recovery_refuses_forged_ticket_history_after_abandon_and_foreign_ownership()
-> TestResult {
    for name in ["abandoned", "foreign_handler", "foreign_backedge"] {
        let case =
            OwnedCase::new_from_source(RUN, &SOURCE.replace("  - id: done\n", SECOND_REPEAT))?;
        let step = action_step(&case)?;
        let (journal, mut runtime) = case.activate()?;
        let retry = exhaust(&case, &journal, &mut runtime, step, 128)?;
        let third = pending_action(&mut runtime, &journal, &case, step, 128)?;
        ensure!(third.seq > retry.seq)?;
        let events = journal.events_for_run_full(case.run)?;
        try_assert_eq!(expected("owned", &case, retry, &events)?, true)?;
        let owned_handler = case
            .workflow
            .node(step)
            .and_then(|node| node.routing.error.handler())
            .ok_or("handler missing")?;
        try_assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, JournalEvent::StepSucceeded { step, .. } if *step == owned_handler))
                .count(),
            1
        )?;
        drop(runtime);
        drop(journal);
        let (event, reason) = cut(&events, &case, retry, name)?;
        let handler = case
            .workflow
            .node(step)
            .and_then(|node| node.routing.error.handler())
            .ok_or("handler missing")?;
        try_assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, JournalEvent::StepSucceeded { step, .. } if *step == handler))
                .count(),
            1
        )?;
        replace_event(&case, &event)?;
        let mut durable = events;
        let replaced = durable
            .iter_mut()
            .find(|e| e.seq() == event.seq())
            .ok_or("missing cut row")?;
        *replaced = event;
        for _ in 0..2 {
            let (journal, runtime) = case.open()?;
            try_assert_eq!(journal.events_for_run_full(case.run)?, durable)?;
            ensure!(
                matches!(durable.last(), Some(JournalEvent::ActionScheduledTicket {ticket, ..}) if *ticket == third)
            )?;
            try_assert_eq!(ticket_count(&durable), 3)?;
            let result = runtime.recover_product(case.run);
            try_assert_eq!(
                durable
                    .iter()
                    .filter(|event| matches!(event, JournalEvent::StepSucceeded { step: succeeded, .. } if *succeeded == handler))
                    .count(),
                1
            )?;
            try_assert_eq!(result.as_ref().is_ok_and(|p| p.is_resumable()), false)?;
            let Err(RuntimeError::Recovery { error }) = result else {
                return Err(format!("{name}: unexpected product: {result:?}").into());
            };
            if !error.contains(&reason) {
                return Err(format!("{name}: expected {reason}, got {error}").into());
            }
            try_assert_eq!(
                runtime.recover_and_resume(case.run),
                Err(RuntimeError::Recovery { error })
            )?;
            try_assert_eq!(
                runtime.lookup_pending_action_ticket(case.run, u64::from(step.get())),
                None
            )?;
            try_assert_eq!(journal.events_for_run_full(case.run)?, durable)?;
        }
    }
    Ok(())
}
