//! VB-026: the live product and the complete journal must agree on retry authority.
use super::*;
use crate::test_assertions::TestResult as ResultOf;
use vb_runtime::recovery::RuntimeRecoveryProduct as Product;
use vb_storage::JournalEvent as E;
use vb_storage::recovery::{
    ActionReplayTracker, load_run_plan, recover_run_for_plan,
    replay::summary::apply::summarize_with_workflow, replay_events_for_plan,
};
const RUN: RunId = RunId::new(92004);
fn open(j: &Arc<FjallJournal>) -> ResultOf<Runtime> {
    Ok(Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig::default(),
        StorageRuntimeJournal::shared_journaled(j.clone()),
    )?)
}
fn initial(j: &Arc<FjallJournal>) -> ResultOf<Runtime> {
    initial_with_plan(j, zero_delay_retry_action_workflow()?)
}

fn initial_with_plan(j: &Arc<FjallJournal>, plan: CompiledWorkflow) -> ResultOf<Runtime> {
    let abi = contracts()?;
    vb_storage::submit_artifact_with_contracts(j, &plan, RuntimePolicy::Strict, &abi)?;
    let mut live = open(j)?;
    live.submit_direct_with_inputs_grants_and_contracts(
        RUN,
        plan,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
        CapabilitySet::empty(),
        abi,
    )?;
    live.tick_all()?;
    Ok(live)
}

fn issue(j: &Arc<FjallJournal>) -> ResultOf<(Runtime, ActionTicket)> {
    let mut live = initial(j)?;
    let first = pending_ticket(&live, RUN)?;
    live.fail_action(first, ActionFailureCode::Timeout.into())?;
    live.tick_all()?;
    let second = pending_ticket(&live, RUN)?;
    check_assert_eq!((first.attempt, second.attempt), (1, 2));
    check_assert_eq!(first.idempotency_key, second.idempotency_key);
    Ok((live, second))
}
#[test]
fn finished_history_agrees_with_full_replay() -> ResultOf {
    let dir = tempfile::tempdir()?;
    let j = Arc::new(FjallJournal::open(dir.path(), None)?);
    let (mut live, ticket) = issue(&j)?;
    live.complete_action_with_output(ticket, action_output(SlotValue::I64(42))?)?;
    live.tick_all()?;
    check_assert_eq!(live.counters_snapshot().runs_completed, 1);
    drop(live);
    drop(j);
    let j = Arc::new(FjallJournal::open(dir.path(), None)?);
    let events = j.events_for_run_full(RUN)?;
    check_condition!(matches!(events.last(), Some(E::RunFinished { .. })));
    check_condition!(matches!(
        open(&j)?.recover_product(RUN)?,
        Product::CannotResume(result) if result.reason() == "terminal_state"
    ));
    let (plan, _) = load_run_plan(&j, RUN)?;
    summarize_with_workflow(&events, &plan)?;
    let mut tracker = ActionReplayTracker::new();
    check_assert_eq!(recover_run_for_plan(&j, RUN, &mut tracker)?, events);
    check_condition!(tracker.has_completed(ticket.action, ticket.step));
    Ok(())
}
#[test]
fn only_ordered_restart_authorizes_next_attempt() -> ResultOf {
    let dir = tempfile::tempdir()?;
    let j = Arc::new(FjallJournal::open(dir.path(), None)?);
    let (live, ticket) = issue(&j)?;
    drop(live);
    let mut reader = open(&j)?;
    reader.recover_and_resume(RUN)?;
    reader.tick_all()?;
    check_assert_eq!(pending_ticket(&reader, RUN)?, ticket);
    let events = j.events_for_run_full(RUN)?;
    let (plan, abi) = load_run_plan(&j, RUN)?;
    let [
        prefix @ ..,
        fail @ E::ActionFailedEvent {
            attempt: 1, seq: a, ..
        },
        start @ E::StepStarted { seq: b, .. },
        schedule @ E::ActionScheduledTicket { ticket: issued, .. },
    ] = events.as_slice()
    else {
        return Err(format!("unexpected retry tail {events:?}").into());
    };
    check_assert_eq!(*issued, ticket);
    let mut swapped = prefix.to_vec();
    let mut early = start.clone();
    let mut late = fail.clone();
    if let E::StepStarted { seq, .. } = &mut early {
        *seq = *a;
    }
    if let E::ActionFailedEvent { seq, .. } = &mut late {
        *seq = *b;
    }
    swapped.extend([early, late, schedule.clone()]);
    let mut missing = prefix.to_vec();
    let mut next = schedule.clone();
    if let E::ActionScheduledTicket { seq, .. } = &mut next {
        *seq = *b;
    }
    missing.extend([fail.clone(), next]);
    let mut stale = events.clone();
    let Some(E::ActionScheduledTicket { ticket: first, .. }) = prefix.last() else {
        return Err("missing first ticket".into());
    };
    if let Some(E::ActionScheduledTicket { ticket, .. }) = stale.last_mut() {
        ticket.fencing_token = first.fencing_token;
    }
    let mut wrong_epoch = prefix.to_vec();
    let mut restart = start.clone();
    if let E::StepStarted { attempt, .. } = &mut restart {
        *attempt = 2;
    }
    wrong_epoch.extend([fail.clone(), restart, schedule.clone()]);
    for bad in [swapped, missing, stale, wrong_epoch] {
        check_condition!(summarize_with_workflow(&bad, &plan).is_err());
        check_condition!(
            replay_events_for_plan(&bad, &mut ActionReplayTracker::new(), &plan, &abi).is_err()
        );
        check_durable_tail(bad.get(prefix.len()..).ok_or("bad tail")?, false)?;
    }
    check_durable_tail(events.get(prefix.len()..).ok_or("good tail")?, true)?;
    let delayed = delayed_plan(&plan)?;
    check_condition!(summarize_with_workflow(&events, &delayed).is_err());
    check_condition!(
        replay_events_for_plan(&events, &mut ActionReplayTracker::new(), &delayed, &abi).is_err()
    );
    check_assert_eq!(
        recover_run_for_plan(&j, RUN, &mut ActionReplayTracker::new())?,
        events
    );
    summarize_with_workflow(&events, &plan)?;
    Ok(())
}

// Keep admission, input and artifact records real. Append only the three-row
// retry decision (or its damaged replacement), not a fabricated run header.
fn check_durable_tail(tail: &[E], healthy: bool) -> ResultOf {
    let dir = tempfile::tempdir()?;
    let journal = Arc::new(FjallJournal::open(dir.path(), None)?);
    drop(initial(&journal)?);
    journal.append_strict_batch(tail)?;
    let before = journal.events_for_run_full(RUN)?;
    let runtime = open(&journal)?;
    let result = runtime.recover_product(RUN);
    if healthy {
        check_condition!(result?.is_resumable());
    } else {
        check_condition!(result.is_err(), "accepted {tail:?}");
    }
    check_assert_eq!(journal.events_for_run_full(RUN)?, before);
    Ok(())
}

fn delayed_plan(plan: &CompiledWorkflow) -> ResultOf<CompiledWorkflow> {
    let mut delayed = plan.to_parts();
    delayed
        .nodes
        .first_mut()
        .ok_or("action")?
        .retry
        .as_mut()
        .ok_or("retry")?
        .delay_ms = 100;
    delayed.digest = canonical_workflow_digest(&delayed)?;
    let delayed = CompiledWorkflow::try_from_parts(delayed)?;
    Ok(delayed)
}

// The removed terminal exception also mentioned timers. The normal timer
// grant must still carry a delayed attempt all the way to terminal recovery.
#[test]
fn terminal_timer_retry_retains_explicit_authority() -> ResultOf {
    let dir = tempfile::tempdir()?;
    let j = Arc::new(FjallJournal::open(dir.path(), None)?);
    let mut live = initial_with_plan(&j, delayed_plan(&zero_delay_retry_action_workflow()?)?)?;
    let first = pending_ticket(&live, RUN)?;
    live.fail_action(first, ActionFailureCode::Timeout.into())?;
    live.tick_all()?;
    let timer = live.capture_timer_entry(RUN)?;
    std::thread::sleep(
        timer
            .deadline
            .saturating_duration_since(std::time::Instant::now()),
    );
    live.tick_all()?;
    let next = pending_ticket(&live, RUN)?;
    check_assert_eq!(next.attempt, 2);
    live.complete_action_with_output(next, action_output(SlotValue::I64(42))?)?;
    live.tick_all()?;
    check_assert_eq!(live.counters_snapshot().runs_completed, 1);
    drop(live);
    let events = j.events_for_run_full(RUN)?;
    check_condition!(
        events
            .iter()
            .any(|e| matches!(e, E::RetryTimerScheduled { .. }))
    );
    let (plan, _) = load_run_plan(&j, RUN)?;
    summarize_with_workflow(&events, &plan)?;
    check_condition!(
        matches!(open(&j)?.recover_product(RUN)?,Product::CannotResume(result) if result.reason()=="terminal_state")
    );
    Ok(())
}
