//! Executable witnesses for retained completion rows and the loop edge between calls.
use super::{E, TestResult};
use vb_core::{ActionFailureCode, ActionId, ActionTicket, StepIdx};
use vb_storage::EventSeq;
use vb_storage::recovery::replay::summary::derive::recover_checkpoint_prefix_summary;
use vb_storage::recovery::{ActionReplayTracker, RecoveryError, replay_events};
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

#[path = "../shipping_nested_effects/repeat_retry_handler/owned.rs"]
mod owned;
use owned::{OwnedCase, RUN, action_output, action_step, output_for, pending_action};

const SOURCE: &str = "version: velvet-ballistics/v1
name: nested_invocation
when: {manual: {}}
inputs: {seed: {is: number, min: 0, max: 100}}
steps:
  - id: outer
    repeat:
      max_attempts: 2
      steps:
        - id: inner
          repeat:
            max_attempts: 2
            steps:
              - id: work
                try_again: {max_attempts: 2}
                do: {action: '0', input: '$input.seed'}
  - id: done
    finish: {result: '$step.outer'}
";

fn legacy(trace: &mut Vec<String>) -> TestResult {
    let action = ActionId::new(3);
    let step = StepIdx::new(4);
    let mut rows = vec![E::ActionScheduled {
        run: RUN,
        seq: EventSeq::new(1),
        step,
        action,
        attempt: 1,
    }];
    for n in 1..=3 {
        if n > 1 {
            rows.push(E::ActionCompletedEvent {
                run: RUN,
                seq: EventSeq::new(n),
                step,
                action,
                attempt: 1,
            });
        }
        let mut tracker = ActionReplayTracker::new();
        let outcome = match replay_events(&rows, &mut tracker, &[]) {
            Ok(replayed) => {
                try_assert_eq!(replayed, rows)?;
                "ok"
            }
            Err(RecoveryError::NonIdempotentActionBlocked { action: a, step: s })
                if (a, s) == (action, step) =>
            {
                "blocked"
            }
            Err(err) => return Err(err.into()),
        };
        let status = if tracker.has_completed(action, step) {
            "done"
        } else {
            "open"
        };
        ensure!(!tracker.has_completed(action, StepIdx::new(5)))?;
        trace.push(format!("legacy|{n}|{outcome}|{status}"));
    }
    Ok(())
}

fn damage(rows: &mut [E], case: &OwnedCase, fault: &str) -> TestResult {
    let start = rows.len().checked_sub(2).ok_or("no adjacent start")?;
    let end = rows
        .iter()
        .rposition(|r| matches!(r, E::ActionCompletedEnvelope { .. }))
        .ok_or("prior completion")?;
    match fault {
        "start" => {
            let Some(E::StepStarted { step, .. }) = rows.get_mut(start) else {
                return Err("no start".into());
            };
            *step = StepIdx::ZERO;
        }
        "edge" => {
            for row in rows.get_mut(end..start).ok_or("no loop interval")? {
                if let E::StepSucceeded { step, .. } = row
                    && case.workflow.loop_region(*step).is_some()
                {
                    *step = StepIdx::ZERO;
                }
            }
        }
        "sequence" => {
            let Some(E::ActionCompletedEnvelope {
                ticket: previous, ..
            }) = rows.get(end)
            else {
                return Err("missing previous ticket".into());
            };
            let seq = previous.seq;
            let Some(E::ActionScheduledTicket { ticket, .. }) = rows.last_mut() else {
                return Err("no schedule".into());
            };
            ticket.seq = seq;
            ticket.idempotency_key = vb_core::action::compute_step_action_key(
                ticket.run,
                ticket.run_attempt,
                ticket.step,
                seq,
                ticket.action,
            );
        }
        _ => return Err("unknown fault".into()),
    }
    Ok(())
}

fn invocation(
    trace: &mut Vec<String>,
    case: &OwnedCase,
    rows: &[E],
    pass: u64,
    ticket: ActionTicket,
) -> TestResult {
    let summary = recover_checkpoint_prefix_summary(rows, &case.workflow)?;
    try_assert_eq!(summary.actions_scheduled, pass)?;
    trace.push(format!("nested|{pass}|{}|valid|ok", ticket.seq.get()));
    if pass > 1 {
        for fault in ["start", "edge", "sequence"] {
            let mut bad = rows.to_vec();
            damage(&mut bad, case, fault)?;
            let status = match recover_checkpoint_prefix_summary(&bad, &case.workflow) {
                Ok(_) => "ok",
                Err(RecoveryError::NonIdempotentActionBlocked { action, step })
                    if (action, step) == (ticket.action, ticket.step) =>
                {
                    "blocked"
                }
                Err(err) => return Err(err.into()),
            };
            trace.push(format!(
                "nested|{pass}|{}|{fault}|{status}",
                ticket.seq.get()
            ));
        }
    }
    Ok(())
}

fn nested(trace: &mut Vec<String>) -> TestResult {
    let case = OwnedCase::new_from_source(RUN, SOURCE)?;
    let (journal, mut runtime) = case.activate()?;
    let step = action_step(&case)?;
    for pass in 1..=4 {
        let ticket = pending_action(&mut runtime, &journal, &case, step, 64)?;
        try_assert_eq!((ticket.attempt, ticket.run_attempt), (1, 1))?;
        invocation(
            trace,
            &case,
            &journal.events_for_run_full(RUN)?,
            pass,
            ticket,
        )?;
        if pass < 4 {
            runtime.complete_action_with_output(ticket, output_for(action_output(&case)?, 41)?)?;
        } else {
            runtime.fail_action(ticket, ActionFailureCode::Timeout.into())?;
            let current = pending_action(&mut runtime, &journal, &case, step, 64)?;
            try_assert_eq!(current.seq, ticket.seq)?;
            try_assert_eq!(current.idempotency_key, ticket.idempotency_key)?;
            let before = journal.events_for_run_full(RUN)?;
            callback(trace, "action", &runtime, ticket, current)?;
            try_assert_eq!(journal.events_for_run_full(RUN)?, before)?;
        }
    }
    Ok(())
}

fn callback(
    trace: &mut Vec<String>,
    label: &str,
    runtime: &vb_runtime::runtime::Runtime,
    old: ActionTicket,
    pending: ActionTicket,
) -> TestResult {
    let Err(vb_runtime::RuntimeError::StaleAttempt { incoming, current }) =
        runtime.fail_action_from_ipc(old, ActionFailureCode::Timeout.into())
    else {
        return Err("wrong late callback classification".into());
    };
    ensure!(runtime.is_pending_action_ticket(pending))?;
    trace.push(format!(
        "late|{label}|{}|{}|{incoming}|{current}",
        pending.run_attempt, pending.attempt
    ));
    Ok(())
}

#[test]
fn nested_and_legacy_invocation_replay() -> TestResult {
    let mut trace = Vec::new();
    legacy(&mut trace)?;
    nested(&mut trace)?;
    let plan = std::sync::Arc::new(super::Plan::new("line-Now-all")?);
    let mut server = super::Server::start(&plan)?;
    server.apply("go", 1)?;
    let old = server.ticket().ok_or("first ticket")?;
    for op in ["fail", "fail", "retry"] {
        server.apply(op, 1)?;
    }
    let pending = server.ticket().ok_or("redriven ticket")?;
    callback(&mut trace, "run", &server.runtime, old, pending)?;
    trace.sort();
    try_assert_eq!(
        trace,
        include_str!("../fixtures/invocation_replay.txt")
            .lines()
            .collect::<Vec<_>>()
    )?;
    Ok(())
}
