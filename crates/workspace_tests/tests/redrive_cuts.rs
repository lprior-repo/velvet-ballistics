#![forbid(unsafe_code)]
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use vb_core::RunId;
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};
#[path = "shipping_open_wait_reentry/plan.rs"]
mod open_wait;
#[path = "recovery_cuts/plans.rs"]
mod plans;
#[path = "recovery_cuts/server.rs"]
mod server;
use plans::Plan;
use server::Server;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const RUN: RunId = RunId::new(7_501);

fn now_ms() -> TestResult<u64> {
    Ok(u64::try_from(
        SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis(),
    )?)
}

#[test]
fn redrive_has_a_fresh_budget() -> TestResult {
    let mut server = Server::start(&Arc::new(Plan::new("line-Now-all")?))?;
    for (op, attempt) in [
        ("go", 1),
        ("fail", 2),
        ("fail", 0),
        ("retry", 1),
        ("fail", 2),
    ] {
        server.apply(op, 1)?;
        try_assert_eq!(server.ticket().map_or(0, |t| t.attempt), attempt, "{op}")?;
    }
    Ok(())
}

use vb_core::action::{ActionFailureCode, ActionTicket};
use vb_runtime::manual_gate::verify_bound_receipt;
use vb_storage::JournalEvent as E;
use vb_storage::recovery::run_attempt;

/// Use the very same receipt and gate. The only difference is the run attempt.
fn check_receipt(rows: &[E], epoch: u16) -> TestResult {
    let mut opened = rows
        .iter()
        .find_map(|e| match e {
            E::GateOpenedBoundEvent { gate, .. } => Some(gate.clone()),
            _ => None,
        })
        .ok_or("gate opening")?;
    let receipt = rows
        .iter()
        .find_map(|e| match e {
            E::GateDecisionBoundEvent { record, .. } => record.bound_receipt.as_ref(),
            _ => None,
        })
        .ok_or("bound approval")?;
    ensure!(verify_bound_receipt(receipt, &opened)?)?;
    opened.binding.attempt = epoch;
    try_assert_eq!(verify_bound_receipt(receipt, &opened)?, epoch == 1)?;
    Ok(())
}

fn check_pending(server: &Server, rows: &[E], ticket: ActionTicket) -> TestResult {
    let (next, result) = server.leaves(rows)?;
    result?;
    try_assert_eq!(next.ticket(), Some(ticket))?;
    check_receipt(rows, ticket.run_attempt)?;
    if ticket.run_attempt == 2 {
        let prior = rows
            .iter()
            .find_map(|row| match row {
                E::ActionScheduledTicket { ticket: old, .. }
                    if old.run_attempt == 1 && old.attempt == ticket.attempt =>
                {
                    Some(*old)
                }
                _ => None,
            })
            .ok_or("prior invocation")?;
        try_assert_ne!(ticket.idempotency_key, prior.idempotency_key)?;
        ensure!(ticket.fencing_token > prior.fencing_token)?;
        let late = next
            .runtime
            .fail_action_from_ipc(prior, ActionFailureCode::Timeout.into());
        ensure!(
            matches!(
                late,
                Err(vb_runtime::RuntimeError::StaleAttempt {
                    incoming: 1,
                    current: 2
                })
            ),
            "{late:?}"
        )?;
        try_assert_eq!(next.ticket(), Some(ticket))?;
        try_assert_eq!(next.rows()?, rows)?;
    }
    Ok(())
}

/// Only the live gate approval queues RunResumed. A restart immediately
/// after the decision drives the very same plain step one row earlier.
fn behind_decision(live: &[E], prefix: &[E]) -> TestResult<Vec<E>> {
    let suffix = live.get(prefix.len()..).ok_or("gate suffix")?;
    let [
        E::RunResumed { run: RUN, .. },
        start @ E::StepStarted { .. },
        slot @ E::SlotWrittenEvent { .. },
        done @ E::StepSucceeded { .. },
        ..,
    ] = suffix
    else {
        return Err("expected resume and plain step behind approval".into());
    };
    let mut expected = prefix.to_vec();
    for mut row in [start.clone(), slot.clone(), done.clone()] {
        match &mut row {
            E::StepStarted { seq, .. }
            | E::SlotWrittenEvent { seq, .. }
            | E::StepSucceeded { seq, .. } => {
                try_assert_eq!(
                    seq.get(),
                    u64::try_from(expected.len())?
                        .checked_add(1)
                        .ok_or("expected sequence overflow")?
                )?;
                *seq = vb_storage::EventSeq::new(
                    seq.get().checked_sub(1).ok_or("sequence underflow")?,
                );
            }
            _ => return Err("unexpected step row".into()),
        }
        expected.push(row);
    }
    Ok(expected)
}

/// Cold-open every physical prefix from the gate decision, including rows
/// between modeled transitions. Incomplete batches must never mint a ticket.
fn non_ticket(server: &Server, rows: &[E]) -> TestResult {
    let (next, result) = server.leaves(rows)?;
    // A free run is driven for one step by handle_recover. Its exact new
    // journal suffix must equal that of the uninterrupted writer.
    let live = server.rows()?;
    let end = match rows.last() {
        Some(E::GateDecisionBoundEvent { .. }) => {
            result?;
            try_assert_eq!(next.ticket(), None)?;
            try_assert_eq!(next.rows()?, behind_decision(&live, rows)?)?;
            return Ok(());
        }
        Some(E::RunResumed { .. }) => rows.len().checked_add(3).ok_or("resume cut overflow")?,
        Some(E::StepSucceeded { .. }) => rows.len().checked_add(2).ok_or("step cut overflow")?,
        _ => rows.len(),
    };
    if end > rows.len() {
        result.as_ref().map_err(|error| error.to_string())?;
    }
    let expected = live.get(..end).ok_or("auto-drive past live history")?;
    let ticket = match expected.last() {
        Some(E::ActionScheduledTicket { ticket, .. }) => Some(*ticket),
        _ => None,
    };
    try_assert_eq!(next.ticket(), ticket)?;
    try_assert_eq!(next.rows()?, expected)?;
    if matches!(
        rows.last(),
        Some(E::ActionFailedEvent { .. } | E::RunFailedEvent { .. } | E::RetryCheckpoint { .. })
    ) {
        ensure!(result.is_err(), "unexpectedly resumed {:?}", rows.last())?;
        ensure!(next.holds_nothing(Some(rows))?)?;
    }
    Ok(())
}

fn cut(
    server: &Server,
    rows: &[E],
    action: &mut u16,
    step: vb_core::StepIdx,
) -> TestResult<Option<char>> {
    let last = rows.last().ok_or("empty prefix")?;
    if let E::ActionScheduledTicket { ticket, .. } = last {
        check_pending(server, rows, *ticket)?;
        *action = ticket.attempt;
        return Ok(Some('S'));
    }
    non_ticket(server, rows)?;
    let code = match last {
        E::GateDecisionBoundEvent { .. } => {
            check_receipt(rows, 1)?;
            'G'
        }
        E::StepStarted {
            step: current,
            attempt,
            ..
        } => {
            try_assert_eq!(*attempt, run_attempt(rows))?;
            if *current != step {
                try_assert_eq!(*attempt, 1, "redrive repeated a finished step")?;
                return Ok(None);
            }
            'B'
        }
        E::ActionFailedEvent { attempt, .. } => {
            try_assert_eq!(*attempt, *action)?;
            'X'
        }
        E::RunFailedEvent { .. } => 'F',
        E::RetryCheckpoint { attempt, .. } => {
            try_assert_eq!(
                *attempt,
                run_attempt(rows)
                    .checked_add(1)
                    .ok_or("retry epoch overflow")?
            )?;
            'K'
        }
        _ => return Ok(None),
    };
    Ok(Some(code))
}

fn project(server: &Server, mode: &str) -> TestResult<Vec<String>> {
    let rows = server.rows()?;
    let start = rows
        .iter()
        .position(|e| matches!(e, E::GateDecisionBoundEvent { .. }))
        .ok_or("approval")?;
    let step = rows
        .iter()
        .find_map(|e| match e {
            E::ActionScheduledTicket { ticket, .. } => Some(ticket.step),
            _ => None,
        })
        .ok_or("missing action")?;
    let mut action = 0;
    let mut trace = Vec::new();
    for n in start.checked_add(1).ok_or("first cut overflow")?..=rows.len() {
        let prefix = rows.get(..n).ok_or("cut")?;
        if let Some(kind) = cut(server, prefix, &mut action, step)? {
            let epoch = run_attempt(prefix);
            let index = trace.len().checked_add(1).ok_or("trace index overflow")?;
            trace.push(format!("{mode}|{index}|{kind}|{epoch}|{action}"));
        }
    }
    Ok(trace)
}

/// The old writer retained the exhausted counter. Only the stored attempt
/// differs. Recover that schedule and let the real engine write its suffix.
fn historical(server: &Server) -> TestResult<Server> {
    let mut rows = server.rows()?;
    let Some(E::ActionScheduledTicket { ticket, .. }) = rows.last_mut() else {
        return Err("missing redrive ticket".into());
    };
    try_assert_eq!((ticket.run_attempt, ticket.attempt), (2, 1))?;
    ticket.attempt = 2;
    let expected = *ticket;
    let (mut old, result) = server.leaves(&rows)?;
    result?;
    try_assert_eq!(old.ticket(), Some(expected))?;
    old.apply("fail", 1)?;
    Ok(old)
}

#[test]
fn redrive_cuts_match_tlc() -> TestResult {
    let plan = Arc::new(Plan::new("line-Now-step")?);
    let mut server = Server::start(&plan)?;
    for op in ["go", "gate", "approve", "go", "fail", "fail", "retry"] {
        server.apply(op, 1)?;
    }
    let old = historical(&server)?;
    server.apply("fail", 1)?;
    server.apply("fail", 1)?;
    let mut actual = project(&server, "new")?;
    actual.extend(project(&old, "old")?);
    actual.sort();
    let expected = include_str!("fixtures/redrive_cuts.txt")
        .lines()
        .collect::<Vec<_>>();
    try_assert_eq!(actual, expected)?;
    Ok(())
}

mod support {
    pub(super) type TestResult<T = ()> = super::TestResult<T>;
}
#[path = "redrive_cuts/invocations.rs"]
mod invocations;
#[path = "redrive_cuts/operator.rs"]
mod operator;

/// Start with only admission on disk. A second crash after the redrive must
/// retain the new epoch and its entire budget, never a timer or a stale ticket.
#[test]
fn immediate_redrive_survives_admission_and_reissue_cuts() -> TestResult {
    let plan = Arc::new(Plan::new("line-Now-all")?);
    let (mut server, recovered) = Server::admits(&plan)?.dies()?;
    recovered?;
    server.apply("go", 1)?;
    let old = server.ticket().ok_or("initial action")?;
    server.apply("give-up", 1)?;
    let (next, recovered) = server.dies_behind_first_batch("retry", 1)?;
    recovered?;
    let ticket = next.ticket().ok_or("reissued action")?;
    try_assert_eq!(
        (ticket.run_attempt, ticket.attempt, ticket.capacity),
        (2, 1, 2)
    )?;
    try_assert_ne!(old.idempotency_key, ticket.idempotency_key)?;
    try_assert_eq!(server.whole(true)?, next.whole(true)?)?;
    try_assert_eq!(next.deadline(), None)?;
    for damage in ["lose", "late"] {
        ensure!(next.refuses_damage(damage)?, "{damage}")?;
    }
    Ok(())
}
