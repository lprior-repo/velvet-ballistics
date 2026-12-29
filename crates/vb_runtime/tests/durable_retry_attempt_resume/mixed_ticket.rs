use super::*;
use vb_runtime::RuntimeError;

fn two_dispatches() -> TestResult<Replayed> {
    let mut history = Replayed {
        directory: tempfile::tempdir()?,
        process: None,
        live: String::new(),
    };
    history.reopen()?.submit()?;
    history.tick(false)?;
    history.settle(true)?;
    history.tick(false)?;
    Ok(history)
}

fn mixed_history() -> TestResult<(Replayed, ActionTicket, JournalEvent)> {
    let mut history = two_dispatches()?;
    let process = history.process()?;
    let pending = process.pending().ok_or("second action not pending")?;
    let rows = process.events()?;
    let actions: Vec<_> = rows
        .into_iter()
        .filter(|row| {
            matches!(
                row,
                JournalEvent::ActionScheduledTicket { .. }
                    | JournalEvent::ActionCompletedEnvelope { .. }
            )
        })
        .collect();
    let [first, completed, last] = actions.as_slice() else {
        return Err("expected D C D".into());
    };
    let JournalEvent::ActionScheduledTicket { ticket, .. } = last else {
        return Err("missing new dispatch".into());
    };
    check_assert_eq!(*ticket, pending);
    check_assert_ne!(pending.fencing_token, 0);
    process.journal.inject_pre_fencing_ticket(first)?;
    process.journal.inject_pre_fencing_ticket(completed)?;
    process.journal.persist_strict()?;
    Ok((history, pending, completed.clone()))
}

#[test]
fn completed_legacy_dispatch_precedes_current_pending_ticket() -> TestResult {
    let (mut history, pending, _) = mixed_history()?;
    let process = history.reopen()?;
    let rows = process.events()?;
    check_assert_eq!(letters(&rows), ["D1@1", "C", "D2@1"]);
    let fences: Vec<_> = rows
        .iter()
        .filter_map(|row| match row {
            JournalEvent::ActionScheduledTicket { ticket, .. }
            | JournalEvent::ActionCompletedEnvelope { ticket, .. } => Some(ticket.fencing_token),
            _ => None,
        })
        .collect();
    check_assert_eq!(fences, [0, 0, pending.fencing_token]);
    let RuntimeRecoveryProduct::Resumable(product) = process.runtime.recover_product(RUN)? else {
        return Err("mixed history not resumable".into());
    };
    check_assert_eq!(product.pending_action_ticket(), Some(pending));
    check_assert_eq!(product.summary().actions_scheduled, 2);
    check_assert_eq!(product.summary().actions_resolved, 1);
    check_assert_eq!(process.events()?, rows);
    Ok(())
}

#[test]
fn foreign_legacy_completion_is_not_owned_by_this_run() -> TestResult {
    let (mut history, _, mut completion) = mixed_history()?;
    let JournalEvent::ActionCompletedEnvelope { ticket, .. } = &mut completion else {
        return Err("missing completion".into());
    };
    ticket.run = RunId::new(RUN.get() + 1);
    rekey(ticket);
    check_condition!(vb_core::action::action_ticket_has_valid_key(*ticket));
    let process = history.process()?;
    process.journal.inject_pre_fencing_ticket(&completion)?;
    check_condition!(matches!(
        process.journal.events_for_run_full(RUN),
        Err(vb_storage::JournalError::InvalidEvent)
    ));
    let result = process.runtime.recover_product(RUN);
    check_condition!(
        matches!(&result, Err(RuntimeError::Recovery { error }) if *error == vb_storage::JournalError::InvalidEvent.to_string()),
        "{result:?}"
    );
    Ok(())
}

fn rekey(ticket: &mut ActionTicket) {
    ticket.idempotency_key = vb_core::action::compute_action_idempotency_key(
        ticket.run,
        ticket.run_attempt,
        ticket.seq,
        ticket.action,
    );
}

#[test]
fn independently_valid_legacy_completion_must_match_issued_identity() -> TestResult {
    let (mut history, _, mut completion) = mixed_history()?;
    let JournalEvent::ActionCompletedEnvelope { ticket, .. } = &mut completion else {
        return Err("missing completion".into());
    };
    ticket.seq = vb_core::SeqNo::new(ticket.seq.get() + 1);
    rekey(ticket);
    check_condition!(vb_core::action::action_ticket_has_valid_key(*ticket));
    let process = history.process()?;
    process.journal.inject_pre_fencing_ticket(&completion)?;
    let rows = process.events()?;
    let result = process.runtime.recover_product(RUN);
    check_condition!(
        matches!(&result, Err(RuntimeError::Recovery { error }) if error == "replay divergence at step StepIdx(0): action completion envelope does not match schedule ticket"),
        "{result:?}"
    );
    check_assert_eq!(process.events()?, rows);
    Ok(())
}
