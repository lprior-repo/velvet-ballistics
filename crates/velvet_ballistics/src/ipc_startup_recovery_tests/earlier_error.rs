//! VB-223: recovering a neighbour must not drive an earlier run's queue.
use super::*;

#[test]
fn vb223_queued_gate_error_stays_with_the_earlier_run() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    let [earlier, refused, later] = [RunId::new(601), RunId::new(602), RunId::new(603)];
    seed_gated_run(&service, earlier, 7)?;
    let (mut runtime, mut report) = start(&service)?;
    check_condition!(report.set_aside.is_empty());
    let original = service.journal.events_for_run_full(earlier)?;
    runtime.resume_run(earlier)?;

    // The same gate is already held. Only this second run should be refused.
    seed_gated_run(&service, refused, 7)?;
    let before = service.journal.events_for_run_full(refused)?;
    let ticket = seed_startup_run(&service, later, true)?.ok_or("pending ticket")?;
    let mut names = Default::default();
    let mut recovery = startup::Recovery {
        service: &service,
        runtime: &mut runtime,
        names: &mut names,
    };
    for run in [refused, later] {
        recovery.recover_one(
            startup::StoredRun {
                run,
                artifact: None,
            },
            &mut report,
        )?;
    }
    check_assert_eq!(set_aside_ids(&report), [refused.get()]);
    check_assert_eq!(
        report.set_aside.first().map(|entry| &entry.reason),
        Some(&vb_runtime::RuntimeError::GateAlreadyOpen {
            gate: mg::GateId::new(7)
        })
    );
    check_assert_eq!(runtime.occupancy().runs, 2);
    check_assert_eq!(runtime.occupancy().gates, 1);
    check_assert_eq!(runtime.lookup_pending_action_ticket(later, 0), Some(ticket));
    check_assert_eq!(
        runtime.tick_all(),
        Err(vb_runtime::RuntimeError::GateOpenBlocksResume {
            run: earlier,
            gate: mg::GateId::new(7)
        })
    );
    check_assert_eq!(service.journal.events_for_run_full(earlier)?, original);
    check_assert_eq!(service.journal.events_for_run_full(refused)?, before);
    Ok(())
}
