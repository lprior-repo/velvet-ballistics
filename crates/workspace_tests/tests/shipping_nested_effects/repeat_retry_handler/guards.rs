#![forbid(unsafe_code)]
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};

use super::super::support::TestResult;
use super::case::{
    OTHER_RUN, OwnedCase, RETRY_ONLY_SOURCE, RUN, action_output, action_step, count, output_for,
    pending_action, retry_timer, wait_for_retry,
};
use vb_core::{SlotValue, Taint};
use vb_runtime::RuntimeError;
use vb_storage::JournalEvent;

#[path = "handler_cuts.rs"]
mod handler_cuts;

#[test]
fn nested_repeat_retry_without_local_handler_reaches_public_action_ticket() -> TestResult {
    let case = OwnedCase::new_from_source(OTHER_RUN, RETRY_ONLY_SOURCE)?;
    let step = action_step(&case)?;
    let bound = usize::from(case.workflow.node_count())
        .checked_mul(64)
        .ok_or("drive bound")?;
    let (journal, mut runtime) = case.activate()?;
    let ticket = pending_action(&mut runtime, &journal, &case, step, bound)?;
    try_assert_eq!(ticket.run, OTHER_RUN)?;
    try_assert_eq!(ticket.step, step)?;
    try_assert_eq!(ticket.attempt, 1)?;
    try_assert_eq!(
        count(&journal.events_for_run_full(OTHER_RUN)?, |event| matches!(
            event,
            JournalEvent::ActionScheduledTicket { .. }
        )),
        1
    )?;
    Ok(())
}

#[test]
fn nested_retry_rejects_foreign_ticket_retargeted_to_live_run_without_mutation() -> TestResult {
    let case = OwnedCase::new(RUN)?;
    let foreign = OwnedCase::new_from_source(OTHER_RUN, RETRY_ONLY_SOURCE)?;
    let step = action_step(&case)?;
    let foreign_step = action_step(&foreign)?;
    let bound = usize::from(case.workflow.node_count())
        .checked_mul(64)
        .ok_or("drive bound")?;
    let (journal, mut runtime) = case.activate()?;
    let (foreign_journal, mut foreign_runtime) = foreign.activate()?;
    let ticket = pending_action(&mut runtime, &journal, &case, step, bound)?;
    let foreign_ticket = pending_action(
        &mut foreign_runtime,
        &foreign_journal,
        &foreign,
        foreign_step,
        bound,
    )?;
    try_assert_eq!(ticket.run, RUN)?;
    try_assert_eq!(foreign_ticket.run, OTHER_RUN)?;
    try_assert_ne!(ticket, foreign_ticket)?;
    let before_foreign_frame = runtime.inspect_run_state(RUN)?.frame.checkpoint_v1();
    let before_foreign_store = runtime.inspect_run_state(RUN)?.store.checkpoint_v1();
    let before_foreign_events = journal.events_for_run_full(RUN)?;
    let retargeted = vb_core::ActionTicket {
        run: RUN,
        ..foreign_ticket
    };
    try_assert_eq!(
        runtime.complete_action_with_output(retargeted, output_for(action_output(&case)?, 7)?),
        Err(RuntimeError::InvalidActionCompletion)
    )?;
    try_assert_eq!(
        runtime.inspect_run_state(RUN)?.frame.checkpoint_v1(),
        before_foreign_frame
    )?;
    try_assert_eq!(
        runtime.inspect_run_state(RUN)?.store.checkpoint_v1(),
        before_foreign_store
    )?;
    try_assert_eq!(journal.events_for_run_full(RUN)?, before_foreign_events)?;
    Ok(())
}

#[test]
fn nested_retry_rejects_duplicate_action_ticket_without_mutation() -> TestResult {
    let case = OwnedCase::new(RUN)?;
    let step = action_step(&case)?;
    let bound = usize::from(case.workflow.node_count())
        .checked_mul(64)
        .ok_or("drive bound")?;
    let (journal, mut runtime) = case.activate()?;
    let ticket = pending_action(&mut runtime, &journal, &case, step, bound)?;
    runtime.complete_action_with_output(ticket, output_for(action_output(&case)?, 41)?)?;
    runtime.tick_all()?;
    let second = pending_action(&mut runtime, &journal, &case, step, bound)?;
    try_assert_ne!(second, ticket)?;
    // This is a new loop invocation, not another attempt of the same call.
    try_assert_eq!(ticket.attempt, second.attempt)?;
    try_assert_eq!(ticket.run_attempt, second.run_attempt)?;
    ensure!(ticket.seq < second.seq && ticket.fencing_token < second.fencing_token)?;
    let expected = RuntimeError::InvalidActionCompletion;
    refuse_old_ticket(&case, &journal, &mut runtime, ticket, second, expected)
}

#[test]
fn nested_retry_rejects_previous_attempt_without_mutation() -> TestResult {
    use vb_core::action::{ActionFailure, ActionFailureCode};
    let case = OwnedCase::new(RUN)?;
    let step = action_step(&case)?;
    let bound = usize::from(case.workflow.node_count())
        .checked_mul(64)
        .ok_or("drive bound")?;
    let (journal, mut runtime) = case.activate()?;
    let first = pending_action(&mut runtime, &journal, &case, step, bound)?;
    runtime.fail_action(first, ActionFailure::from(ActionFailureCode::Timeout))?;
    runtime.tick_all()?;
    let timer = retry_timer(&journal.events_for_run_full(RUN)?, first)?;
    let retry = wait_for_retry(&mut runtime, &journal, &case, step, &timer)?;
    try_assert_eq!((first.attempt, retry.attempt), (1, 2))?;
    let expected = RuntimeError::StaleAttempt {
        incoming: 1,
        current: 2,
    };
    refuse_old_ticket(&case, &journal, &mut runtime, first, retry, expected)
}

fn refuse_old_ticket(
    case: &OwnedCase,
    journal: &vb_storage::FjallJournal,
    runtime: &mut vb_runtime::runtime::Runtime,
    old: vb_core::ActionTicket,
    live: vb_core::ActionTicket,
    expected: RuntimeError,
) -> TestResult {
    let frame = runtime.inspect_run_state(RUN)?.frame.checkpoint_v1();
    let store = runtime.inspect_run_state(RUN)?.store.checkpoint_v1();
    let events = journal.events_for_run_full(RUN)?;
    let output = output_for(action_output(case)?, 99)?;
    // VB-254 checks ownership before enqueue. Nothing may be deferred to the tick.
    let result = runtime.complete_action_with_output(old, output);
    try_assert_eq!(result, Err(expected))?;
    for after_tick in [false, true] {
        if after_tick {
            try_assert_eq!(runtime.tick_all(), Ok(true))?;
        }
        ensure!(runtime.is_pending_action_ticket(live))?;
        try_assert_eq!(runtime.inspect_run_state(RUN)?.frame.checkpoint_v1(), frame)?;
        try_assert_eq!(runtime.inspect_run_state(RUN)?.store.checkpoint_v1(), store)?;
        try_assert_eq!(journal.events_for_run_full(RUN)?, events)?;
    }
    Ok(())
}

#[test]
fn nested_retry_exhaustion_executes_local_handler_before_next_repeat_activation() -> TestResult {
    let case = OwnedCase::new(RUN)?;
    let step = action_step(&case)?;
    let bound = usize::from(case.workflow.node_count())
        .checked_mul(64)
        .ok_or("drive bound")?;
    let (journal, mut runtime) = case.activate()?;
    let retry = handler_cuts::exhaust(&case, &journal, &mut runtime, step, bound)?;
    let handler = case
        .workflow
        .node(step)
        .and_then(|node| node.routing.error.handler())
        .ok_or("local handler missing")?;
    let third = pending_action(&mut runtime, &journal, &case, step, bound)?;
    try_assert_ne!(third.seq, retry.seq)?;
    ensure!(third.fencing_token > retry.fencing_token && third.seq > retry.seq)?;
    try_assert_eq!((retry.attempt, third.attempt), (retry.capacity, 1))?;
    let events = journal.events_for_run_full(case.run)?;
    try_assert_eq!(handler_successes(&events, handler), 1)?;
    let frame = runtime.inspect_run_state(RUN)?.frame.checkpoint_v1();
    let store = runtime.inspect_run_state(RUN)?.store.checkpoint_v1();
    drop(runtime);
    drop(journal);
    let accepted = handler_cuts::expected("owned", &case, retry, &events)?;
    let reopen = || -> TestResult<_> {
        let (journal, mut runtime) = case.open()?;
        let product = runtime.recover_product(RUN)?;
        try_assert_eq!(product.is_resumable(), accepted)?;
        let vb_runtime::recovery::RuntimeRecoveryProduct::Resumable(product) = product else {
            return Err(format!("third ticket was not resumable: {product:?}").into());
        };
        try_assert_eq!(
            product.boundary_kind(),
            vb_runtime::recovery::RecoveredRunBoundaryKind::PendingAction
        )?;
        let cold_ticket = product
            .pending_action_ticket()
            .ok_or("pending action ticket missing from recovery product")?;
        try_assert_eq!(cold_ticket, third)?;
        try_assert_eq!(
            (
                cold_ticket.seq,
                cold_ticket.fencing_token,
                cold_ticket.attempt
            ),
            (third.seq, third.fencing_token, third.attempt)
        )?;
        runtime.recover_and_resume(RUN)?;
        runtime.tick_all()?;
        let recovered_ticket = runtime
            .lookup_pending_action_ticket(RUN, u64::from(step.get()))
            .ok_or("pending action ticket missing after recovery")?;
        try_assert_eq!(recovered_ticket, third)?;
        try_assert_eq!(
            (
                recovered_ticket.seq,
                recovered_ticket.fencing_token,
                recovered_ticket.attempt
            ),
            (third.seq, third.fencing_token, third.attempt)
        )?;
        try_assert_eq!(runtime.inspect_run_state(RUN)?.frame.checkpoint_v1(), frame)?;
        try_assert_eq!(runtime.inspect_run_state(RUN)?.store.checkpoint_v1(), store)?;
        try_assert_eq!(journal.events_for_run_full(RUN)?, events)?;
        Ok((journal, runtime))
    };
    drop(reopen()?);
    let (journal, mut runtime) = reopen()?;
    let live = OwnedCase::new(RUN)?;
    let (reference, mut uninterrupted) = live.activate()?;
    try_assert_eq!(
        handler_cuts::exhaust(&live, &reference, &mut uninterrupted, step, bound)?,
        retry
    )?;
    try_assert_eq!(
        pending_action(&mut uninterrupted, &reference, &live, step, bound)?,
        third
    )?;
    let live_prefix = reference.events_for_run_full(RUN)?;
    for driver in [&mut runtime, &mut uninterrupted] {
        driver.complete_action_with_output(third, output_for(action_output(&case)?, 43)?)?;
        for _ in 0..bound {
            driver.tick_all()?;
            if driver.counters_snapshot().runs_completed == 1 {
                break;
            }
        }
        try_assert_eq!(driver.counters_snapshot().runs_completed, 1)?;
    }
    let complete = journal.events_for_run_full(case.run)?;
    let live_events = reference.events_for_run_full(RUN)?;
    try_assert_eq!(
        complete
            .strip_prefix(events.as_slice())
            .ok_or("recovered prefix changed")?,
        live_events
            .strip_prefix(live_prefix.as_slice())
            .ok_or("live prefix changed")?
    )?;
    let events = complete;
    try_assert_eq!(
        count(&events, |event| matches!(
            event,
            JournalEvent::ActionScheduledTicket { .. }
        )),
        3
    )?;
    try_assert_eq!(
        count(&events, |event| matches!(
            event,
            JournalEvent::RetryTimerScheduled { .. }
        )),
        1
    )?;
    try_assert_eq!(
        count(&events, |event| matches!(
            event,
            JournalEvent::ActionCompletedEnvelope { .. }
        )),
        1
    )?;
    try_assert_eq!(
        count(&events, |event| matches!(
            event,
            JournalEvent::RunFinished { .. }
        )),
        1
    )?;
    try_assert_eq!(
        super::super::support::run_finished(&events)?,
        (SlotValue::I64(42), Taint::Clean)
    )?;
    try_assert_eq!(runtime.counters_snapshot().runs_failed, 0)?;
    try_assert_eq!(handler_successes(&events, handler), 1)?;
    let terminal = runtime.recover_product(RUN)?;
    try_assert_eq!(terminal.cannot_resume_reason(), Some("terminal_state"))?;
    Ok(())
}

fn handler_successes(events: &[JournalEvent], handler: vb_core::StepIdx) -> usize {
    count(
        events,
        |e| matches!(e, JournalEvent::StepSucceeded {step, ..} if *step == handler),
    )
}
