use super::*;
use vb_core::CompiledWorkflow;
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

fn retry_history() -> TestResult<(CompiledWorkflow, Vec<JournalEvent>)> {
    let directory = tempfile::tempdir()?;
    let (journal, mut runtime) = open(directory.path())?;
    let workflow = compile(3, "10ms", false)?;
    vb_storage::submit_artifact_with_contracts(
        &journal,
        &workflow,
        RuntimePolicy::Journaled,
        &[contract()?],
    )?;
    submit(&mut runtime, workflow.clone())?;
    fail(&mut runtime, ActionFailureCode::Timeout)?;
    let timer = last_timer(&journal.events_for_run_full(RUN)?)?;
    wait_for_action(&mut runtime, &timer)?;
    Ok((workflow, journal.events_for_run_full(RUN)?))
}

#[test]
fn delayed_retry_requires_advancing_fence_in_summary_and_owned_replay() -> TestResult {
    let (plan, mut rows) = retry_history()?;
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
        recover_checkpoint_prefix_summary(&rows, &plan).err(),
        Some(RecoveryError::ReplayDivergence {
            step,
            detail: "invalid durable retry authority".into(),
        })
    )?;
    Ok(())
}
