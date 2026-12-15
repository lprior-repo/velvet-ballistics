#![forbid(unsafe_code)]
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};

use super::super::support::TestResult;
use super::case::{
    OTHER_RUN, OwnedCase, RETRY_ONLY_SOURCE, RUN, action_output, action_step, count, output_for,
    pending_action, retry_timer, wait_for_retry,
};
use vb_core::action::{ActionFailure, ActionFailureCode};
use vb_core::{SlotValue, Taint};
use vb_runtime::RuntimeError;
use vb_storage::JournalEvent;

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
    let before_duplicate_frame = runtime.inspect_run_state(RUN)?.frame.checkpoint_v1();
    let before_duplicate_store = runtime.inspect_run_state(RUN)?.store.checkpoint_v1();
    let before_duplicate_events = journal.events_for_run_full(RUN)?;
    try_assert_eq!(
        runtime.complete_action_with_output(ticket, output_for(action_output(&case)?, 99)?),
        Ok(())
    )?;
    try_assert_eq!(
        runtime.tick_all(),
        Err(RuntimeError::InvalidActionCompletion)
    )?;
    try_assert_eq!(
        runtime.inspect_run_state(RUN)?.frame.checkpoint_v1(),
        before_duplicate_frame
    )?;
    try_assert_eq!(
        runtime.inspect_run_state(RUN)?.store.checkpoint_v1(),
        before_duplicate_store
    )?;
    try_assert_eq!(journal.events_for_run_full(RUN)?, before_duplicate_events)?;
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
    let first = pending_action(&mut runtime, &journal, &case, step, bound)?;
    runtime.fail_action(first, ActionFailure::from(ActionFailureCode::Timeout))?;
    runtime.tick_all()?;
    let events = journal.events_for_run_full(case.run)?;
    let timer = retry_timer(&events, first)?;
    let retry = wait_for_retry(&mut runtime, &journal, &case, step, &timer)?;
    runtime.fail_action(retry, ActionFailure::from(ActionFailureCode::Timeout))?;
    runtime.tick_all()?;
    let handler = match case
        .workflow
        .to_parts()
        .nodes
        .get(step.as_usize())
        .ok_or("action step missing from workflow")?
        .routing
        .error
    {
        vb_core::workflow::ErrorRouting::Handler { handler, .. } => handler,
        other => return Err(format!("local action handler missing: {other:?}").into()),
    };
    let third = pending_action(&mut runtime, &journal, &case, step, bound)?;
    try_assert_ne!(third.seq, retry.seq)?;
    let events = journal.events_for_run_full(case.run)?;
    ensure!(events.iter().any(|event| matches!(event, JournalEvent::StepSucceeded { step: succeeded, .. } if *succeeded == handler)))?;
    runtime.complete_action_with_output(third, output_for(action_output(&case)?, 43)?)?;
    for _ in 0..bound {
        runtime.tick_all()?;
        if runtime.counters_snapshot().runs_completed == 1 {
            break;
        }
    }
    let events = journal.events_for_run_full(case.run)?;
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
    Ok(())
}
