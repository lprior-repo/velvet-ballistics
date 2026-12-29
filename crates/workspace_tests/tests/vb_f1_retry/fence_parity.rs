use super::*;
use vb_core::{ActionTicket, CompiledWorkflow};
use vb_storage::recovery::replay::summary::apply::summarize_with_workflow;
use vb_storage::recovery::{
    RecoveryError, RecoveryResult, complete_scalar::RunReplay,
    replay::summary::derive::recover_checkpoint_prefix_summary,
};
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

fn owned(plan: &CompiledWorkflow, rows: &[JournalEvent]) -> RecoveryResult<()> {
    let mut replay = RunReplay::new(plan, &[], None, RUN)?;
    for row in rows {
        replay.push(row)?;
    }
    replay.finish()?;
    Ok(())
}

fn retry_history(delay: &str, failures: u16) -> TestResult<(CompiledWorkflow, Vec<JournalEvent>)> {
    let directory = tempfile::tempdir()?;
    let (journal, mut runtime) = open(directory.path())?;
    let workflow = compile(3, delay, false)?;
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &workflow,
        RuntimePolicy::Journaled,
        &[contract()?],
    )?;
    submit(&mut runtime, workflow.clone())?;
    for attempt in 1..=failures {
        fail(&mut runtime, ActionFailureCode::Timeout)?;
        if delay != "0ms" {
            let timer = last_timer(&journal.events_for_run_full(RUN)?)?;
            wait_for_action(&mut runtime, &timer)?;
        }
        try_assert_eq!(
            ticket(&runtime)?.attempt,
            attempt.checked_add(1).ok_or("retry attempt overflow")?
        )?;
    }
    Ok((workflow, journal.events_for_run_full(RUN)?))
}

#[test]
fn delayed_retry_requires_advancing_fence_in_summary_and_owned_replay() -> TestResult {
    let (plan, mut rows) = retry_history("10ms", 1)?;
    let old = last_timer(&rows)?.failed_ticket;
    owned(&plan, &rows)?;
    try_assert_eq!(
        recover_checkpoint_prefix_summary(&rows, &plan)?.actions_scheduled,
        2
    )?;
    ensure!(old.fencing_token > 0)?;
    for stale in [old.fencing_token, 0] {
        let Some(JournalEvent::ActionScheduledTicket { ticket, .. }) = rows.last_mut() else {
            return Err("missing retry schedule".into());
        };
        try_assert_eq!(ticket.attempt, 2)?;
        ticket.fencing_token = stale;
        reject_stale(&plan, &rows, old.step)?;
    }
    // Other runs may mint between these attempts. A gap is not a stale fence.
    let Some(JournalEvent::ActionScheduledTicket { ticket, .. }) = rows.last_mut() else {
        return Err("missing retry schedule".into());
    };
    ticket.fencing_token = u64::MAX;
    owned(&plan, &rows)?;
    try_assert_eq!(
        recover_checkpoint_prefix_summary(&rows, &plan)?.actions_scheduled,
        2
    )?;
    Ok(())
}

fn reject_stale(
    plan: &CompiledWorkflow,
    rows: &[JournalEvent],
    step: vb_core::StepIdx,
) -> TestResult {
    try_assert_eq!(
        owned(plan, rows).err(),
        Some(RecoveryError::ReplayDivergence {
            step,
            detail: "invalid selected immediate retry authority".into(),
        })
    )?;
    try_assert_eq!(
        recover_checkpoint_prefix_summary(rows, plan).err(),
        Some(RecoveryError::ReplayDivergence {
            step,
            detail: "invalid durable retry authority".into(),
        })
    )?;
    Ok(())
}

#[test]
fn immediate_and_timer_replay_compare_against_the_last_failed_fence() -> TestResult {
    for delay in ["0ms", "10ms"] {
        let (plan, rows) = retry_history(delay, 2)?;
        let (first, second) = predecessors(&rows)?;
        accept_three(&plan, &rows)?;
        for stale in [0, first.fencing_token, second.fencing_token] {
            let mut altered = rows.clone();
            let Some(JournalEvent::ActionScheduledTicket { ticket, .. }) = altered.last_mut()
            else {
                return Err("missing third schedule".into());
            };
            ticket.fencing_token = stale;
            refuse_three(&plan, &altered, second, delay)?;
        }
    }
    Ok(())
}

fn predecessors(rows: &[JournalEvent]) -> TestResult<(ActionTicket, ActionTicket)> {
    let tickets: Vec<_> = rows
        .iter()
        .filter_map(|row| match row {
            JournalEvent::ActionScheduledTicket { ticket, .. } => Some(*ticket),
            _ => None,
        })
        .collect();
    let [first, second, third] = tickets.as_slice() else {
        return Err("expected three published attempts".into());
    };
    ensure!(0 < first.fencing_token && first.fencing_token < second.fencing_token)?;
    ensure!(second.fencing_token < third.fencing_token)?;
    Ok((*first, *second))
}

fn accept_three(plan: &CompiledWorkflow, rows: &[JournalEvent]) -> TestResult {
    owned(plan, rows)?;
    let prefix = recover_checkpoint_prefix_summary(rows, plan)?;
    let complete = summarize_with_workflow(rows, plan)?.summary();
    for summary in [prefix, complete] {
        try_assert_eq!(
            (summary.actions_scheduled, summary.actions_resolved),
            (3, 2)
        )?;
    }
    Ok(())
}

fn refuse_three(
    plan: &CompiledWorkflow,
    rows: &[JournalEvent],
    old: ActionTicket,
    delay: &str,
) -> TestResult {
    let step = old.step;
    try_assert_eq!(
        owned(plan, rows).err(),
        Some(RecoveryError::ReplayDivergence {
            step,
            detail: "invalid selected immediate retry authority".into(),
        })
    )?;
    let expected = summary_refusal(old, delay);
    try_assert_eq!(
        recover_checkpoint_prefix_summary(rows, plan).err().as_ref(),
        Some(&expected)
    )?;
    try_assert_eq!(summarize_with_workflow(rows, plan).err(), Some(expected))?;
    Ok(())
}

fn summary_refusal(old: ActionTicket, delay: &str) -> RecoveryError {
    let step = old.step;
    if delay == "0ms" {
        RecoveryError::NonIdempotentActionBlocked {
            action: old.action,
            step,
        }
    } else {
        RecoveryError::ReplayDivergence {
            step,
            detail: "invalid durable retry authority".into(),
        }
    }
}
