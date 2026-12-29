//! VB-026: the live product and the complete journal must agree on retry authority.
use super::*;
use vb_runtime::recovery::RuntimeRecoveryProduct as Product;
use vb_storage::JournalEvent as E;
use vb_storage::recovery::{
    ActionReplayTracker, load_run_plan, recover_run_for_plan,
    replay::summary::apply::summarize_with_workflow, replay_events_for_plan,
};
type ResultOf<T = ()> = Result<T, Box<dyn std::error::Error>>;
const RUN: RunId = RunId::new(92004);
fn open(j: &Arc<FjallJournal>) -> ResultOf<Runtime> {
    Ok(Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig::default(),
        StorageRuntimeJournal::shared_journaled(j.clone()),
    )?)
}
fn issue(j: &Arc<FjallJournal>) -> ResultOf<(Runtime, ActionTicket)> {
    let plan = zero_delay_retry_action_workflow()?;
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
    let first = pending_ticket(&live, RUN)?;
    live.fail_action(first, ActionFailureCode::Timeout.into())?;
    live.tick_all()?;
    let second = pending_ticket(&live, RUN)?;
    assert_eq!((first.attempt, second.attempt), (1, 2));
    assert_eq!(first.idempotency_key, second.idempotency_key);
    Ok((live, second))
}
#[test]
fn finished_history_agrees_with_full_replay() -> ResultOf {
    let dir = tempfile::tempdir()?;
    let j = Arc::new(FjallJournal::open(dir.path(), None)?);
    let (mut live, ticket) = issue(&j)?;
    live.complete_action_with_output(ticket, action_output(SlotValue::I64(42))?)?;
    live.tick_all()?;
    assert_eq!(live.counters_snapshot().runs_completed, 1);
    drop(live);
    drop(j);
    let j = Arc::new(FjallJournal::open(dir.path(), None)?);
    let events = j.events_for_run_full(RUN)?;
    assert!(matches!(events.last(), Some(E::RunFinished { .. })));
    assert!(matches!(
        open(&j)?.recover_product(RUN)?,
        Product::CannotResume(_)
    ));
    let (plan, _) = load_run_plan(&j, RUN)?;
    summarize_with_workflow(&events, &plan)?;
    let mut tracker = ActionReplayTracker::new();
    assert_eq!(recover_run_for_plan(&j, RUN, &mut tracker)?, events);
    assert!(tracker.has_completed(ticket.action, ticket.step));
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
    assert_eq!(pending_ticket(&reader, RUN)?, ticket);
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
    assert_eq!(*issued, ticket);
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
    for bad in [swapped, missing] {
        assert!(summarize_with_workflow(&bad, &plan).is_err());
        assert!(
            replay_events_for_plan(&bad, &mut ActionReplayTracker::new(), &plan, &abi).is_err()
        );
    }
    assert_eq!(
        recover_run_for_plan(&j, RUN, &mut ActionReplayTracker::new())?,
        events
    );
    summarize_with_workflow(&events, &plan)?;
    Ok(())
}
