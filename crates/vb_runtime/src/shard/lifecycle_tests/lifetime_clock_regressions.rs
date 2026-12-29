#[test]
fn run_lifetime_with_missing_clock_fails_closed() -> proptest::test_runner::TestCaseResult {
    let workflow = two_slot_workflow()
        .ok_or_else(|| String::from("two-slot workflow"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    let run = RunId::new(79_001);
    let digest = workflow.digest();
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| String::from("run state"))
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    state.admission = Some(RunAdmission::with_budget(
        digest,
        run,
        CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
        run_time_budget(10),
    ));
    state.run_started_millis = Some(20_000);
    crate::shard::helpers::timer::install_wall_clock_unavailable_for_test();
    let mut evidence = EvidenceCollector::new();
    let result = Shard::drive_state_with_manual_gates(&mut state, 100, 0, &mut evidence);
    crate::shard::helpers::timer::restore_wall_clock_for_test();
    proptest::prop_assert!(
        matches!(result,
            Err(RuntimeEngineError::Core(EngineError::InternalInvariantViolation { ref reason }))
                if reason.as_str() == "wall clock unavailable"
        ),
        "assertion failed: {}",
        stringify!(matches!(result,
            Err(RuntimeEngineError::Core(EngineError::InternalInvariantViolation { ref reason }))
                if reason.as_str() == "wall clock unavailable"
        ))
    );
    Ok(())
}

#[cfg(not(kani))]
#[test]
fn lifetime_terminal_preflight_preserves_missing_run_precedence()
-> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    shard.max_active_runs = 0;
    proptest::prop_assert_eq!(
        shard.apply_lifetime_expiry(RunId::new(79_031), 10),
        Err(RuntimeError::RunNotFound)
    );
    proptest::prop_assert_eq!(shard.last_lifetime_expiry(), None);
    Ok(())
}

#[cfg(not(kani))]
#[test]
fn lifetime_terminal_capacity_refusal_preserves_live_state() -> proptest::test_runner::TestCaseResult
{
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let shared: SharedRuntimeJournal = journal.clone();
    let mut shard = Shard::new_with_journal(small_config(), shared)?;
    let run = RunId::new(79_032);
    let workflow = require_workflow("lifetime-terminal-preflight", suspended_workflow())
        .map_err(proptest::test_runner::TestCaseError::fail)?;
    submit_run(
        &mut shard,
        run,
        workflow,
        &[(SlotIdx::ZERO, SlotValue::I64(0))],
    );
    let before = shard
        .run_state_get(run)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("missing live state"))?
        .clone();
    let pending = shard.pending_action_clone();
    let runtime = shard.runtime_state_get(run);
    let seq = shard.journal_seq_get(run);
    let quota = shard.charged_quotas.clone();
    let usage = shard.usage_snapshot();
    let global = shard.global_cost_usage();
    let counters = shard.counters().snapshot();
    let trace = shard
        .trace_ring()
        .snapshot_for_run(run, shard.trace_ring().capacity());
    let accepted = journal.snapshot()?;
    shard.max_active_runs = 0;
    proptest::prop_assert_eq!(
        shard.apply_lifetime_expiry(run, 10),
        Err(RuntimeError::ActiveRunCapacityExceeded { capacity: 0 })
    );
    proptest::prop_assert_eq!(shard.run_state_get(run), Some(&before));
    proptest::prop_assert_eq!(shard.pending_action_clone(), pending);
    proptest::prop_assert_eq!(shard.runtime_state_get(run), runtime);
    proptest::prop_assert_eq!(shard.journal_seq_get(run), seq);
    proptest::prop_assert_eq!(&shard.charged_quotas, &quota);
    proptest::prop_assert_eq!(shard.usage_snapshot(), usage);
    proptest::prop_assert_eq!(shard.global_cost_usage(), global);
    proptest::prop_assert_eq!(shard.counters().snapshot(), counters);
    proptest::prop_assert_eq!(
        shard
            .trace_ring()
            .snapshot_for_run(run, shard.trace_ring().capacity()),
        trace
    );
    proptest::prop_assert_eq!(journal.snapshot()?, accepted);
    proptest::prop_assert!(!shard.checked_out_run_contains(run));
    proptest::prop_assert!(!shard.terminal_runs_contains(run));
    proptest::prop_assert_eq!(shard.last_lifetime_expiry(), None);
    Ok(())
}

#[test]
fn idle_tick_does_not_require_submission_clock() -> proptest::test_runner::TestCaseResult {
    let mut shard = Shard::new(small_config())?;
    crate::shard::helpers::timer::install_wall_clock_unavailable_for_test();
    let tick = shard.tick();
    let submission = crate::shard::helpers::submission_time();
    crate::shard::helpers::timer::restore_wall_clock_for_test();
    proptest::prop_assert_eq!(tick, Ok(true));
    proptest::prop_assert!(submission.is_err());
    prop_assert_eq!(shard.deferred_lifetime_scans(), 0);
    proptest::prop_assert_eq!(shard.last_lifetime_expiry(), None);
    Ok(())
}

fn waiting_with_lifetime(shard: &mut Shard, run: RunId) -> TestCaseResult {
    let workflow = suspended_workflow().ok_or_else(|| TestCaseError::fail("suspended workflow"))?;
    let digest = workflow.digest();
    let mut state = crate::shard::helpers::make_run_state(workflow, run)
        .ok_or_else(|| TestCaseError::fail("run state"))?;
    state.admission = Some(RunAdmission::with_budget(
        digest,
        run,
        CapabilitySet::empty(),
        vb_core::policy::RuntimePolicy::Relaxed,
        run_time_budget(10),
    ));
    state.run_started_millis = Some(10_000);
    state.frame.mark_running(StepIdx::ZERO)?;
    state.frame.mark_waiting(StepIdx::ZERO)?;
    shard.admit_run_state(run, state, super::super::RuntimeState::Resumable)?;
    Ok(())
}

#[test]
fn missing_clock_defers_expiry_but_serves_inspection() -> TestCaseResult {
    use crate::shard::helpers::timer;
    let journal = std::sync::Arc::new(crate::journal::VolatileRuntimeJournal::new());
    let mut shard = Shard::new_with_journal(small_config(), journal.clone())?;
    let run = RunId::new(79_033);
    waiting_with_lifetime(&mut shard, run)?;
    let before = journal.snapshot()?;
    let other = RunId::new(79_034);
    shard.enqueue(ShardCommand::Inspect {
        run: other,
        correlation: 1,
    })?;
    timer::install_wall_clock_unavailable_for_test();
    let tick = shard.tick();
    timer::restore_wall_clock_for_test();
    prop_assert_eq!(tick, Ok(true));
    prop_assert_eq!(
        shard.take_inspect_response(),
        Some(InspectResponse::NotFound {
            run: other,
            correlation: 1
        })
    );
    prop_assert_eq!(journal.snapshot()?, before);
    prop_assert_eq!(shard.deferred_lifetime_scans(), 1);
    prop_assert_eq!(shard.last_lifetime_expiry(), None);
    prop_assert!(shard.run_state_contains(run));
    timer::install_wall_clock_millis_for_test(20_001);
    let retry = shard.tick();
    timer::restore_wall_clock_for_test();
    prop_assert_eq!(retry, Ok(true));
    prop_assert_eq!(shard.deferred_lifetime_scans(), 1);
    prop_assert_eq!(shard.last_lifetime_expiry(), Some((run, 10)));
    prop_assert!(shard.terminal_runs_contains(run));
    Ok(())
}
