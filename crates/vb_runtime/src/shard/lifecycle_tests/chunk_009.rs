use super::super::types::{PendingTimer, RuntimeEvent, RuntimeState};

fn guard_test_timer(kind: PendingTimerKind) -> PendingTimer {
    PendingTimer {
        step: StepIdx::ZERO,
        kind,
        generation: 1,
        deadline: std::time::Instant::now(),
    }
}

#[test]
fn pending_boundary_maps_reject_never_admitted_run() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let run = RunId::new(9_001);
    let timer = guard_test_timer(PendingTimerKind::Wait);
    let ticket = make_ticket(run, StepIdx::ZERO, 1);

    proptest::prop_assert_eq!(
        shard.pending_timer_insert(run, timer),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(
        shard.pending_action_insert(run, ticket),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(shard.pending_timer_get(run), None);
    proptest::prop_assert_eq!(shard.pending_action_get(run), None);
    Ok(())
}

#[test]
fn runtime_state_insert_rejects_untracked_run() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let run = RunId::new(9_020);

    proptest::prop_assert_eq!(
        shard.runtime_state_insert(run, RuntimeState::Running),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(shard.runtime_state_get(run), None);
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    Ok(())
}

#[test]
fn terminal_membership_rejects_never_admitted_run() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let run = RunId::new(9_026);

    proptest::prop_assert_eq!(
        shard.terminal_runs_insert(run),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert!(!shard.terminal_runs_contains(run));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), None);
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    Ok(())
}

#[test]
fn run_state_insert_rejects_untracked_active_owner() -> proptest::test_runner::TestCaseResult {
    let mut source = Shard::new(small_config())?;
    let mut target = Shard::new(small_config())?;
    let run = RunId::new(9_021);
    let workflow = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    submit_run(
        &mut source,
        run,
        workflow,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let state = source.run_state_get(run).cloned().ok_or_else(|| {
        proptest::test_runner::TestCaseError::fail("submitted run must remain active")
    })?;

    proptest::prop_assert_eq!(
        target.run_state_insert(run, state),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(target.runtime_state_get(run), None);
    proptest::prop_assert_eq!(target.active_run_count(), 0);
    proptest::prop_assert!(source.run_state_contains(run));
    Ok(())
}

#[test]
fn pending_boundary_maps_allow_checked_out_active_run() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let workflow = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(9_002);
    submit_run(
        &mut shard,
        run,
        workflow,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let _removed_action = shard.pending_action_remove(run);
    let state = shard.take_run_state(run).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("take_run_state failed: {error:?}"))
    })?;
    let timer = guard_test_timer(PendingTimerKind::Wait);
    let ticket = make_ticket(run, StepIdx::ZERO, 1);

    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    proptest::prop_assert_eq!(shard.pending_timer_insert(run, timer), Ok(None));
    proptest::prop_assert_eq!(shard.pending_action_insert(run, ticket), Ok(None));
    proptest::prop_assert_eq!(shard.run_state_insert(run, state), Ok(None));
    Ok(())
}

#[test]
fn terminal_transition_clears_active_and_pending_boundaries()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let workflow = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(9_003);
    submit_run(
        &mut shard,
        run,
        workflow,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let ticket = pending_ticket(&shard, run, StepIdx::ZERO, 1)?;
    proptest::prop_assert_eq!(ticket.run, run);
    proptest::prop_assert_eq!(
        shard.pending_timer_insert(run, guard_test_timer(PendingTimerKind::Wait)),
        Ok(None)
    );
    let state = shard.take_run_state(run).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("take_run_state failed: {error:?}"))
    })?;

    proptest::prop_assert_eq!(shard.finish_run_after_journaled(run, state), Ok(()));
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(shard.pending_timer_get(run), None);
    proptest::prop_assert_eq!(shard.pending_action_get(run), None);
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    Ok(())
}

#[test]
fn failed_terminal_parity_clears_boundaries_and_runtime_state()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let workflow = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(9_016);
    submit_run(
        &mut shard,
        run,
        workflow,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let ticket = pending_ticket(&shard, run, StepIdx::ZERO, 1)?;
    proptest::prop_assert_eq!(ticket.run, run);
    proptest::prop_assert_eq!(
        shard.pending_timer_insert(run, guard_test_timer(PendingTimerKind::Wait)),
        Ok(None)
    );
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Resumable));
    let state = shard.take_run_state(run).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("take_run_state failed: {error:?}"))
    })?;
    proptest::prop_assert!(shard.checked_out_run_contains(run));

    proptest::prop_assert!(
        matches!(
            shard.fail_run_state(run, state).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!(
                    "fail_run_state failed: {error:?}"
                ))
            })?,
            crate::shard::transitions::TransitionOutcome::Applied
        ),
        "assertion failed: {}",
        stringify!(matches!(
            shard.fail_run_state(run, state).map_err(|error| {
                proptest::test_runner::TestCaseError::fail(format!(
                    "fail_run_state failed: {error:?}"
                ))
            })?,
            crate::shard::transitions::TransitionOutcome::Applied
        ))
    );
    shard.apply(run, RuntimeEvent::Fail).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("apply fail failed: {error:?}"))
    })?;

    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.pending_timer_get(run), None);
    proptest::prop_assert_eq!(shard.pending_action_len(), 0);
    proptest::prop_assert_eq!(shard.pending_action_get(run), None);
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), None);
    Ok(())
}

#[test]
fn kill_terminal_path_clears_boundaries_and_runtime_state() -> proptest::test_runner::TestCaseResult
{
    let mut shard = Shard::new(small_config())?;
    let workflow = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(9_027);
    submit_run(
        &mut shard,
        run,
        workflow,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let ticket = pending_ticket(&shard, run, StepIdx::ZERO, 1)?;
    proptest::prop_assert_eq!(ticket.run, run);
    proptest::prop_assert_eq!(
        shard.pending_timer_insert(run, guard_test_timer(PendingTimerKind::Wait)),
        Ok(None)
    );

    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::Kill { run, reason: None }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));

    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(shard.pending_timer_get(run), None);
    proptest::prop_assert_eq!(shard.pending_action_get(run), None);
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), None);
    Ok(())
}

#[test]
fn terminal_membership_clears_runtime_state_immediately() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let workflow = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(9_017);
    submit_run(
        &mut shard,
        run,
        workflow,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Resumable));
    let state = shard.take_run_state(run).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("take_run_state failed: {error:?}"))
    })?;

    proptest::prop_assert_eq!(shard.terminal_runs_insert(run), Ok(true));
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), None);
    proptest::prop_assert_eq!(
        shard.apply(run, RuntimeEvent::ResumeRollback),
        Err(RuntimeError::RunAlreadyExists)
    );
    proptest::prop_assert_eq!(shard.runtime_state_get(run), None);
    shard.release_frame(state.frame);
    Ok(())
}

fn assert_checked_out_terminal_apply_clears_runtime_state(
    event: RuntimeEvent,
    run: RunId,
) -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let workflow = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    submit_run(
        &mut shard,
        run,
        workflow,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let timer = guard_test_timer(PendingTimerKind::Wait);
    proptest::prop_assert_eq!(shard.pending_timer_insert(run, timer), Ok(None));
    let state = shard.take_run_state(run).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("take_run_state failed: {error:?}"))
    })?;

    proptest::prop_assert!(shard.checked_out_run_contains(run));
    let ticket = pending_ticket(&shard, run, StepIdx::ZERO, 1)?;
    proptest::prop_assert_eq!(ticket.run, run);
    proptest::prop_assert_eq!(shard.pending_timer_get(run), Some(timer));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Resumable));
    shard.apply(run, event).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("terminal apply failed: {error:?}"))
    })?;

    proptest::prop_assert_eq!(shard.runtime_state_get(run), None);
    proptest::prop_assert!(shard.checked_out_run_contains(run));
    proptest::prop_assert_eq!(shard.pending_action_get(run), Some(ticket));
    proptest::prop_assert_eq!(shard.pending_timer_get(run), Some(timer));
    shard.release_frame(state.frame);
    Ok(())
}

#[test]
fn checked_out_fail_apply_clears_only_runtime_state() -> proptest::test_runner::TestCaseResult {
    assert_checked_out_terminal_apply_clears_runtime_state(RuntimeEvent::Fail, RunId::new(9_022))
}

#[test]
fn checked_out_terminal_remove_apply_clears_only_runtime_state()
-> proptest::test_runner::TestCaseResult {
    assert_checked_out_terminal_apply_clears_runtime_state(
        RuntimeEvent::TerminalRemove,
        RunId::new(9_023),
    )
}

#[test]
fn checked_out_drive_finished_apply_clears_only_runtime_state()
-> proptest::test_runner::TestCaseResult {
    assert_checked_out_terminal_apply_clears_runtime_state(
        RuntimeEvent::DriveFinished,
        RunId::new(9_024),
    )
}

#[test]
fn checked_out_nonterminal_apply_preserves_runtime_state() -> proptest::test_runner::TestCaseResult
{
    let mut shard = Shard::new(small_config())?;
    let workflow = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(9_025);
    submit_run(
        &mut shard,
        run,
        workflow,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let state = shard.take_run_state(run).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("take_run_state failed: {error:?}"))
    })?;

    shard
        .apply(run, RuntimeEvent::AwaitAction)
        .map_err(|error| {
            proptest::test_runner::TestCaseError::fail(format!(
                "nonterminal apply failed: {error:?}"
            ))
        })?;

    proptest::prop_assert_eq!(shard.runtime_state_get(run), Some(RuntimeState::Resumable));
    proptest::prop_assert!(shard.checked_out_run_contains(run));
    shard.release_frame(state.frame);
    Ok(())
}

#[test]
fn failed_runtime_state_insert_is_rejected_without_split_membership()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let workflow = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(9_018);
    submit_run(
        &mut shard,
        run,
        workflow,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );

    proptest::prop_assert_eq!(
        shard.runtime_state_insert(run, RuntimeState::Failed),
        Err(RuntimeError::UnsupportedOperation {
            operation: "runtime_state_failed_terminal_split",
        })
    );
    proptest::prop_assert_ne!(shard.runtime_state_get(run), Some(RuntimeState::Failed));
    proptest::prop_assert!(!shard.terminal_runs_contains(run));
    Ok(())
}

#[test]
fn terminal_failed_runtime_state_insert_is_rejected_and_cannot_coexist()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let run = RunId::new(9_019);
    submit_run(
        &mut shard,
        run,
        require_workflow("finished", finished_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &[],
    );

    proptest::prop_assert!(shard.terminal_runs_contains(run));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), None);
    proptest::prop_assert_eq!(
        shard.runtime_state_insert(run, RuntimeState::Failed),
        Err(RuntimeError::UnsupportedOperation {
            operation: "runtime_state_failed_terminal_split",
        })
    );
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    proptest::prop_assert_eq!(shard.runtime_state_get(run), None);
    Ok(())
}

#[test]
fn terminal_retained_run_rejects_new_pending_boundaries() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let workflow = require_workflow("finished", finished_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(9_006);
    submit_run(&mut shard, run, workflow, &[]);
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    proptest::prop_assert_eq!(shard.active_run_count(), 0);

    proptest::prop_assert_eq!(
        shard.pending_timer_insert(run, guard_test_timer(PendingTimerKind::Wait)),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(
        shard.pending_action_insert(run, make_ticket(run, StepIdx::ZERO, 1)),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(shard.pending_timer_count(), 0);
    proptest::prop_assert_eq!(shard.pending_action_clone().len(), 0);
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    Ok(())
}

#[test]
fn pending_timer_aggregate_only_tracks_active_owner() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let terminal_run = RunId::new(9_011);
    let active_run = RunId::new(9_012);

    submit_run(
        &mut shard,
        terminal_run,
        require_workflow("finished", finished_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &[],
    );
    submit_run(
        &mut shard,
        active_run,
        require_workflow("suspended", suspended_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let active_timer = guard_test_timer(PendingTimerKind::Wait);
    let terminal_timer = guard_test_timer(PendingTimerKind::Ask);

    proptest::prop_assert_eq!(
        shard.pending_timer_insert(active_run, active_timer),
        Ok(None)
    );
    proptest::prop_assert_eq!(
        shard.pending_timer_insert(terminal_run, terminal_timer),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(shard.pending_timer_count(), 1);
    proptest::prop_assert_eq!(shard.pending_timer_get(active_run), Some(active_timer));
    proptest::prop_assert_eq!(shard.pending_timer_get(terminal_run), None);
    Ok(())
}

#[test]
fn pending_action_aggregate_only_tracks_active_owner() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let terminal_run = RunId::new(9_009);
    let active_run = RunId::new(9_010);

    submit_run(
        &mut shard,
        terminal_run,
        require_workflow("finished", finished_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &[],
    );
    submit_run(
        &mut shard,
        active_run,
        require_workflow("suspended", suspended_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    proptest::prop_assert!(shard.terminal_runs_contains(terminal_run));
    proptest::prop_assert_eq!(shard.pending_action_len(), 1);
    let ticket = pending_ticket(&shard, active_run, StepIdx::ZERO, 1)?;
    proptest::prop_assert_eq!(ticket.run, active_run);

    proptest::prop_assert_eq!(
        shard.pending_action_insert(terminal_run, make_ticket(terminal_run, StepIdx::ZERO, 1),),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(shard.pending_action_len(), 1);
    proptest::prop_assert_eq!(shard.pending_action_get(active_run), Some(ticket));
    proptest::prop_assert_eq!(shard.pending_action_get(terminal_run), None);
    Ok(())
}

#[test]
fn terminal_membership_rejects_live_run_state_owner() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let run = RunId::new(9_014);
    submit_run(
        &mut shard,
        run,
        require_workflow("suspended", suspended_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );

    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    let ticket = pending_ticket(&shard, run, StepIdx::ZERO, 1)?;
    proptest::prop_assert_eq!(ticket.run, run);
    proptest::prop_assert_eq!(
        shard.terminal_runs_insert(run),
        Err(RuntimeError::RunAlreadyExists)
    );
    proptest::prop_assert!(!shard.terminal_runs_contains(run));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    proptest::prop_assert_eq!(shard.pending_action_get(run), Some(ticket));
    Ok(())
}

#[test]
fn terminal_membership_clears_checked_out_and_pending_boundaries()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let run = RunId::new(9_015);
    submit_run(
        &mut shard,
        run,
        require_workflow("suspended", suspended_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    proptest::prop_assert_eq!(
        shard.pending_timer_insert(run, guard_test_timer(PendingTimerKind::Wait)),
        Ok(None)
    );
    let state = shard.take_run_state(run).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("take_run_state failed: {error:?}"))
    })?;

    proptest::prop_assert!(shard.checked_out_run_contains(run));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    proptest::prop_assert_eq!(shard.terminal_runs_insert(run), Ok(true));
    proptest::prop_assert!(shard.terminal_runs_contains(run));
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(shard.pending_timer_get(run), None);
    proptest::prop_assert_eq!(shard.pending_action_get(run), None);
    shard.release_frame(state.frame);
    Ok(())
}

#[test]
fn pending_boundary_snapshot_counts_checked_out_active_owner()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    let run = RunId::new(9_013);
    submit_run(
        &mut shard,
        run,
        require_workflow("suspended", suspended_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let state = shard.take_run_state(run).map_err(|error| {
        proptest::test_runner::TestCaseError::fail(format!("take_run_state failed: {error:?}"))
    })?;

    let snapshot = shard.pending_boundary_snapshot(7, 8);
    proptest::prop_assert_eq!(snapshot.active_run_count(), shard.active_run_count());
    proptest::prop_assert_eq!(snapshot.active_run_count(), 1);
    proptest::prop_assert_eq!(snapshot.active_runs(), &[run]);
    proptest::prop_assert_eq!(shard.run_state_insert(run, state), Ok(None));
    Ok(())
}

#[test]
fn terminal_retention_does_not_consume_active_capacity() -> proptest::test_runner::TestCaseResult {
    let mut config = small_config();
    config.max_active_runs = 1;
    let mut shard = Shard::new(config)?;
    let terminal_run = RunId::new(9_004);
    let active_run = RunId::new(9_005);
    let terminal_workflow = require_workflow("finished", finished_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let active_workflow = require_workflow("suspended", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;

    submit_run(&mut shard, terminal_run, terminal_workflow, &[]);
    proptest::prop_assert!(shard.terminal_runs_contains(terminal_run));
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    proptest::prop_assert_eq!(
        shard.enqueue(ShardCommand::SubmitWithInputsAndContracts {
            run: active_run,
            workflow: active_workflow,
            caps: crate::shard::tests::test_fixtures::contract_capability_for(
                vb_core::ActionId::new(0)
            ),
            inputs: Box::from([(SlotIdx::ZERO, SlotValue::I64(0))]),
            action_contracts: crate::shard::tests::test_fixtures::contracts_through(
                vb_core::ActionId::new(0)
            )
        }),
        Ok(())
    );
    proptest::prop_assert_eq!(shard.tick(), Ok(true));
    proptest::prop_assert_eq!(shard.active_run_count(), 1);
    proptest::prop_assert!(shard.terminal_runs_contains(terminal_run));
    proptest::prop_assert!(!shard.terminal_runs_contains(active_run));
    Ok(())
}

#[test]
fn terminal_retention_evicts_oldest_terminal_identity_at_capacity()
-> proptest::test_runner::TestCaseResult {
    let mut config = small_config();
    config.max_active_runs = 1;
    let mut shard = Shard::new(config)?;
    let oldest_terminal = RunId::new(9_007);
    let retained_terminal = RunId::new(9_008);

    submit_run(
        &mut shard,
        oldest_terminal,
        require_workflow("oldest", finished_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &[],
    );
    submit_run(
        &mut shard,
        retained_terminal,
        require_workflow("retained", finished_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?,
        &[],
    );

    proptest::prop_assert!(!shard.terminal_runs_contains(oldest_terminal));
    proptest::prop_assert!(shard.terminal_runs_contains(retained_terminal));
    proptest::prop_assert_eq!(shard.active_run_count(), 0);
    Ok(())
}

#[test]
fn terminal_slot_preparation_preserves_full_retention_set() -> proptest::test_runner::TestCaseResult
{
    let mut config = small_config();
    config.max_active_runs = 1;
    let mut shard = Shard::new(config)?;
    let old = RunId::new(9_101);
    let candidate = RunId::new(9_102);
    shard.checked_out_run_insert(old)?;
    shard.terminal_runs_insert(old)?;
    for _ in 0..2 {
        proptest::prop_assert_eq!(shard.reserve_terminal_run_slot(candidate), Ok(()));
        proptest::prop_assert!(shard.terminal_runs_contains(old));
        proptest::prop_assert!(!shard.terminal_runs_contains(candidate));
        proptest::prop_assert_eq!(shard.active_run_count(), 0);
    }
    shard.checked_out_run_insert(candidate)?;
    shard.terminal_runs_insert(candidate)?;
    proptest::prop_assert!(!shard.terminal_runs_contains(old));
    proptest::prop_assert!(shard.terminal_runs_contains(candidate));
    Ok(())
}

#[cfg(not(kani))]
#[test]
fn terminal_batch_refusal_preserves_retention_and_restores_owned_state()
-> proptest::test_runner::TestCaseResult {
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct RejectTerminalBatch {
        calls: AtomicUsize,
    }
    impl crate::journal::RuntimeJournal for RejectTerminalBatch {
        fn append(&self, _event: RuntimeJournalEvent) -> crate::RuntimeResult<()> {
            Err(RuntimeError::UnsupportedOperation {
                operation: "unexpected_single_terminal_append",
            })
        }
        fn append_sequenced_batch(
            &self,
            _events: &[RuntimeJournalEvent],
            _start_seq: vb_storage::EventSeq,
        ) -> crate::RuntimeResult<()> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            Err(RuntimeError::UnsupportedOperation {
                operation: "test_terminal_batch_refusal",
            })
        }
        fn probe(&self) -> crate::RuntimeResult<()> {
            Ok(())
        }
    }

    for finished in [false, true] {
        let journal = std::sync::Arc::new(RejectTerminalBatch {
            calls: AtomicUsize::new(0),
        });
        let shared: SharedRuntimeJournal = journal.clone();
        let mut config = small_config();
        config.max_active_runs = 1;
        let mut shard = Shard::new_with_journal(config, shared)?;
        let old = RunId::new(9_103);
        let run = RunId::new(9_104);
        shard.checked_out_run_insert(old)?;
        shard.terminal_runs_insert(old)?;
        let workflow = require_workflow("terminal-batch-refusal", finished_workflow())
            .map_err(proptest::test_runner::TestCaseError::fail)?;
        let state = crate::shard::helpers::make_run_state(workflow, run).ok_or_else(|| {
            proptest::test_runner::TestCaseError::fail("run state fixture must build")
        })?;
        shard.admit_run_state(run, state, super::super::RuntimeState::Initial)?;
        shard.charge_admission_quota(run, None, 7)?;
        shard.seed_journal_sequence(run, vb_storage::EventSeq::new(100))?;
        let state = shard.take_run_state(run)?;
        let rollback = state.clone();
        let quota = shard.charged_quotas.clone();
        let counters = shard.counters().snapshot();
        let trace = shard
            .trace_ring()
            .snapshot_for_run(run, shard.trace_ring().capacity());
        let failure = if finished {
            let event = RuntimeJournalEvent::RunFinished {
                run,
                result: SlotIdx::ZERO,
                attempt: 1,
            };
            shard.commit_finished_events(run, state, &[event], Vec::new())
        } else {
            shard.commit_failed_run(run, state, &[], Vec::new())
        };
        let error = match failure {
            Err(super::DriveApplyFailure::BeforeCommit(error)) => error,
            Ok(()) => {
                return Err(proptest::test_runner::TestCaseError::fail(
                    "expected BeforeCommit refusal, got success",
                ));
            }
            Err(super::DriveApplyFailure::AfterCommit(error)) => {
                return Err(proptest::test_runner::TestCaseError::fail(format!(
                    "expected BeforeCommit refusal, got AfterCommit: {error:?}"
                )));
            }
            Err(super::DriveApplyFailure::FailureWithoutRoom) => {
                return Err(proptest::test_runner::TestCaseError::fail(
                    "the batch holds no failed action",
                ));
            }
        };
        let expected = RuntimeError::UnsupportedOperation {
            operation: "test_terminal_batch_refusal",
        };
        proptest::prop_assert_eq!(&error, &expected);
        proptest::prop_assert_eq!(journal.calls.load(Ordering::Relaxed), 1);
        proptest::prop_assert!(shard.terminal_runs_contains(old));
        proptest::prop_assert!(!shard.terminal_runs_contains(run));
        proptest::prop_assert!(shard.checked_out_run_contains(run));
        proptest::prop_assert_eq!(shard.run_state_get(run), None);
        proptest::prop_assert_eq!(
            shard.restore_run_state_after_drive_failure(run, rollback.clone(), error),
            Err(expected)
        );
        proptest::prop_assert_eq!(shard.run_state_get(run), Some(&rollback));
        proptest::prop_assert!(!shard.checked_out_run_contains(run));
        proptest::prop_assert_eq!(
            shard.runtime_state_get(run),
            Some(super::super::RuntimeState::Resumable)
        );
        proptest::prop_assert_eq!(&shard.charged_quotas, &quota);
        proptest::prop_assert_eq!(shard.global_cost_usage(), 7);
        proptest::prop_assert_eq!(
            shard.journal_seq_get(run),
            Some(vb_storage::EventSeq::new(100))
        );
        proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
        proptest::prop_assert_eq!(
            shard
                .trace_ring()
                .snapshot_for_run(run, shard.trace_ring().capacity()),
            trace
        );
        proptest::prop_assert!(shard.terminal_runs_contains(old));
        proptest::prop_assert!(!shard.terminal_runs_contains(run));
        proptest::prop_assert_eq!(shard.active_run_count(), 1);
    }
    Ok(())
}
