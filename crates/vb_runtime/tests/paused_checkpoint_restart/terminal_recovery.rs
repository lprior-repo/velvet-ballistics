use super::*;
use vb_storage::JournalEvent;

#[test]
fn cancelled_run_rejects_queued_drive_without_losing_terminal_record() -> Check {
    stale_recovery(1)
}

#[test]
fn cancelled_run_rejects_queued_timer_without_resurrection() -> Check {
    stale_recovery(3)
}

fn stale_recovery(turns: usize) -> Check {
    let dir = tempfile::tempdir()?;
    let (db, mut runtime) = open(dir.path())?;
    let plan = plan_from(include_str!("../fixtures/checkpoint/wait.hex"))?;
    vb_storage::submit_artifact_with_contracts(&db, &plan, RuntimePolicy::Strict, &[])?;
    runtime.submit_direct_with_tenant(RUN, plan, CapabilitySet::empty(), TenantId::new(1))?;
    for _ in 0..turns {
        runtime.tick_all()?;
    }
    check_assert_eq!(runtime.occupancy().runs, 1);
    // Both requests see the same persisted prefix. The queue commits cancel first.
    runtime.cancel_run(RUN)?;
    runtime.recover_and_resume(RUN)?;
    runtime.tick_all()?;
    let rows = db.events_for_run_full(RUN)?;
    check_condition!(matches!(
        rows.last(),
        Some(JournalEvent::RunCancelled { .. })
    ));
    check_assert_eq!(runtime.occupancy(), Default::default());
    check_refusal(runtime, db, dir.path(), rows)
}

fn check_refusal(
    mut runtime: Runtime,
    db: Arc<FjallJournal>,
    path: &Path,
    rows: Vec<JournalEvent>,
) -> Check {
    let rejected = runtime.tick_all();
    let cancel = runtime.cancel_run_from_ipc(RUN);
    check_assert_eq!(cancel, Ok(()), "after {rejected:?}");
    check_assert_eq!(
        runtime.occupancy(),
        Default::default(),
        "after {rejected:?}"
    );
    check_assert_eq!(rejected, Err(RuntimeError::RunAlreadyExists));
    check_assert_eq!(runtime.global_cost_usage(), 0);
    check_assert_eq!(
        runtime.recover_stored_run(RUN),
        Err(RuntimeError::RunAlreadyExists)
    );
    runtime.tick_all()?;
    check_assert_eq!(db.events_for_run_full(RUN)?, rows);
    drop(runtime);
    drop(db);
    let (db, mut restarted) = open(path)?;
    check_condition!(!restarted.recover_product(RUN)?.is_resumable());
    check_assert_eq!(
        restarted.recover_stored_run(RUN),
        Err(RuntimeError::RecoveryCannotResume {
            reason: "terminal_state".into()
        })
    );
    check_assert_eq!(restarted.occupancy(), Default::default());
    check_assert_eq!(db.events_for_run_full(RUN)?, rows);
    Ok(())
}
