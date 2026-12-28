//! The key of a ticket names its step since the handler of a failed action got the key of
//! the action that failed. Tickets issued before that stay valid, and their retries keep
//! the key that the provider has already seen.
use super::*;
use std::path::Path;
use vb_core::action::{ActionTicket, compute_action_idempotency_key, compute_step_action_key};

fn older_key(ticket: ActionTicket) -> u128 {
    compute_action_idempotency_key(ticket.run, ticket.run_attempt, ticket.seq, ticket.action)
}

fn step_key(ticket: ActionTicket) -> u128 {
    let ActionTicket {
        run,
        run_attempt,
        step,
        seq,
        action,
        ..
    } = ticket;
    compute_step_action_key(run, run_attempt, step, seq, action)
}

fn older(ticket: ActionTicket) -> ActionTicket {
    ActionTicket {
        idempotency_key: older_key(ticket),
        ..ticket
    }
}

fn older_event(event: JournalEvent) -> JournalEvent {
    match event {
        JournalEvent::ActionScheduledTicket {
            run,
            seq,
            ticket,
            input,
            output,
            action_abi_digest,
        } => JournalEvent::ActionScheduledTicket {
            run,
            seq,
            ticket: older(ticket),
            input,
            output,
            action_abi_digest,
        },
        JournalEvent::RetryTimerScheduled {
            run,
            seq,
            step,
            attempt,
            mut timer,
        } => {
            timer.failed_ticket = older(timer.failed_ticket);
            JournalEvent::RetryTimerScheduled {
                run,
                seq,
                step,
                attempt,
                timer,
            }
        }
        event => event,
    }
}

/// Leaves in `target` the journal an older release would have written for a run of
/// `workflow` that has one pending action, and has failed it when `failed`.
fn older_journal(target: &Path, delay: &str, failed: bool) -> TestResult {
    let (_directory, journal, mut runtime) = durable()?;
    let workflow = compile(3, delay, false)?;
    let accept = |journal: &vb_storage::FjallJournal| -> TestResult {
        vb_storage::submit_artifact_with_contracts(
            journal,
            &workflow,
            RuntimePolicy::Journaled,
            &[contract()?],
        )?;
        Ok(())
    };
    accept(&journal)?;
    submit(&mut runtime, workflow.clone())?;
    let issued = ticket(&runtime)?;
    try_assert_eq!(issued.idempotency_key, step_key(issued))?;
    ensure!(issued.idempotency_key != older_key(issued))?;
    if failed {
        fail(&mut runtime, ActionFailureCode::Timeout)?;
    }
    let inputs = journal.run_inputs(RUN)?.ok_or("retained inputs absent")?;
    let events: Vec<JournalEvent> = journal
        .events_for_run_full(RUN)?
        .into_iter()
        .map(older_event)
        .collect();
    let (journal, _runtime) = open(target)?;
    accept(&journal)?;
    journal.append_runtime_admission_batch(
        &events,
        &inputs,
        vb_storage::DurabilityProfile::Strict,
    )?;
    Ok(())
}

fn finish_after_restart(path: &Path, retried: ActionTicket) -> TestResult {
    try_assert_eq!(retried.attempt, 2)?;
    try_assert_eq!(retried.idempotency_key, older_key(retried))?;
    let (_journal, mut runtime) = open(path)?;
    recover(&mut runtime, RecoveredRunBoundaryKind::PendingAction)?;
    try_assert_eq!(ticket(&runtime)?, retried)?;
    succeed(&mut runtime)
}

#[test]
fn a_retry_that_waits_in_an_older_journal_keeps_its_key() -> TestResult {
    let directory = tempfile::tempdir()?;
    older_journal(directory.path(), "200ms", true)?;
    let retried = {
        let (journal, mut runtime) = open(directory.path())?;
        recover(&mut runtime, RecoveredRunBoundaryKind::RetryTimer)?;
        let timer = last_timer(&journal.events_for_run_full(RUN)?)?;
        wait_for_action(&mut runtime, &timer)?;
        ticket(&runtime)?
    };
    finish_after_restart(directory.path(), retried)
}

#[test]
fn an_action_that_was_pending_in_an_older_journal_keeps_its_key_when_retried() -> TestResult {
    for delay in ["0ms", "200ms"] {
        let directory = tempfile::tempdir()?;
        older_journal(directory.path(), delay, false)?;
        let retried = {
            let (journal, mut runtime) = open(directory.path())?;
            recover(&mut runtime, RecoveredRunBoundaryKind::PendingAction)?;
            let pending = ticket(&runtime)?;
            try_assert_eq!(pending.idempotency_key, older_key(pending))?;
            fail(&mut runtime, ActionFailureCode::Timeout)?;
            if delay != "0ms" {
                let timer = last_timer(&journal.events_for_run_full(RUN)?)?;
                wait_for_action(&mut runtime, &timer)?;
            }
            ticket(&runtime)?
        };
        finish_after_restart(directory.path(), retried)?;
    }
    Ok(())
}

fn handler_ticket(runtime: &vb_runtime::runtime::Runtime) -> TestResult<ActionTicket> {
    Ok(runtime
        .lookup_pending_action_ticket(RUN, 2)
        .ok_or("the handler has no pending action")?)
}

#[test]
fn an_action_in_an_error_handler_does_not_repeat_the_key_of_the_failed_action() -> TestResult {
    let source = "version: velvet-ballistics/v1\nname: retry\nwhen: {manual: {}}\nsteps:\n  - id: seed\n    set: {output: seed, value: '42'}\n  - id: work\n    on_error: {handler: backup}\n    do: {action: '0', input: '$seed'}\n    then: done\n  - id: backup\n    do: {action: '0', input: '$seed'}\n  - id: done\n    finish: {result: seed}\n";
    let workflow = vb_compile::compile_workflow(source.as_bytes())?;
    let directory = tempfile::tempdir()?;
    let backup = {
        let (journal, mut runtime) = open(directory.path())?;
        vb_storage::submit_artifact_with_contracts(
            &journal,
            &workflow,
            RuntimePolicy::Journaled,
            &[contract()?],
        )?;
        submit(&mut runtime, workflow)?;
        let failed = ticket(&runtime)?;
        fail(&mut runtime, ActionFailureCode::Timeout)?;
        for _ in 0..8 {
            if runtime.lookup_pending_action_ticket(RUN, 2).is_some() {
                break;
            }
            runtime.tick_all()?;
        }
        let backup = handler_ticket(&runtime)?;
        try_assert_eq!(
            (backup.action, backup.seq, backup.run_attempt),
            (failed.action, failed.seq, failed.run_attempt)
        )?;
        ensure!(backup.step != failed.step)?;
        ensure!(backup.idempotency_key != failed.idempotency_key)?;
        backup
    };
    let (_journal, mut runtime) = open(directory.path())?;
    recover(&mut runtime, RecoveredRunBoundaryKind::PendingAction)?;
    try_assert_eq!(handler_ticket(&runtime)?, backup)?;
    Ok(())
}
