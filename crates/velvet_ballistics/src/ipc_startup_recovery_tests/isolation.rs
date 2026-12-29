//! No stored run may keep the server from starting, or another run from being served.
use super::*;
use vb_core::manual_gate as mg;
use vb_storage::{EventSeq, JournalEvent, RecordKind};

fn next_seq(service: &IpcJournalService, run: RunId) -> TestResult<EventSeq> {
    let events = service.journal.events_for_run_full(run)?;
    let last = events.last().ok_or("a seeded run has rows")?.seq().get();
    Ok(EventSeq::new(
        last.checked_add(1).ok_or("event sequence overflow")?,
    ))
}

fn start(
    service: &IpcJournalService,
) -> TestResult<(vb_runtime::runtime::Runtime, startup::StartupReport)> {
    let policy = detect_admission_policy(&service.journal)?;
    let mut runtime = startup_runtime_with_policy(service, policy)?;
    let report = recover_startup(service, &mut runtime, STARTUP_HEADER_SCAN_LIMIT)?;
    Ok((runtime, report))
}

fn set_aside_ids(report: &startup::StartupReport) -> Vec<u64> {
    report.set_aside.iter().map(|left| left.run.get()).collect()
}

/// A healthy run below and above the damaged one is served, and only the
/// damaged one is named.
fn check_only_that_run_is_set_aside(
    damage: impl Fn(&IpcJournalService, RunId) -> TestResult,
) -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    let (below, damaged, above) = (RunId::new(500), RunId::new(501), RunId::new(502));
    let first = seed_startup_run(&service, below, true)?;
    seed_startup_run(&service, damaged, true)?;
    let last = seed_startup_run(&service, above, true)?;
    damage(&service, damaged)?;
    let (runtime, report) = start(&service)?;
    check_assert_eq!(set_aside_ids(&report), [501]);
    check_assert_eq!(runtime.lookup_pending_action_ticket(below, 0), first);
    check_assert_eq!(runtime.lookup_pending_action_ticket(above, 0), last);
    check_condition!(runtime.lookup_pending_action_ticket(damaged, 0).is_none());
    Ok(())
}

#[test]
fn a_damaged_event_row_sets_only_that_run_aside() -> TestResult {
    check_only_that_run_is_set_aside(|service, run| {
        service.journal.inject_raw_event(
            run,
            EventSeq::new(1),
            RecordKind::RunAdmission,
            &[0; 40],
        )?;
        Ok(())
    })
}

#[test]
fn a_damaged_input_row_sets_only_that_run_aside() -> TestResult {
    check_only_that_run_is_set_aside(|service, run| {
        service.journal.inject_damaged_run_inputs(run)?;
        Ok(())
    })
}

#[test]
fn a_sequence_gap_sets_only_that_run_aside() -> TestResult {
    check_only_that_run_is_set_aside(|service, run| {
        let gap = next_seq(service, run)?.get() + 3;
        service
            .journal
            .insert_event_unchecked(&JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(gap),
                step: StepIdx::ZERO,
                attempt: 1,
            })?;
        Ok(())
    })
}

fn gate(id: u64, run: RunId) -> TestResult<mg::ManualGate> {
    Ok(mg::ManualGate {
        id: mg::GateId::new(id),
        run,
        action: ActionId::new(9),
        risk: mg::RiskClass::Medium,
        compensatable: true,
        required_role: mg::ApproverRole::new("ops".to_string()).ok_or("role")?,
        separation_of_duties: mg::SeparationOfDuties::Disabled,
        evidence_bundle_digest: mg::GateDigest::from_bytes([1; 32]),
        prompt_digest: mg::GateDigest::from_bytes([2; 32]),
        timeout_ms: 1_000,
        escalation_policy_digest: mg::GateDigest::from_bytes([3; 32]),
        break_glass_allowed: true,
        approval_reason_required: false,
    })
}

fn approver() -> TestResult<mg::ApproverId> {
    Ok(mg::ApproverId::new("bob".to_string()).ok_or("approver")?)
}

#[test]
fn a_gate_history_the_current_rule_refuses_sets_only_that_run_aside() -> TestResult {
    check_only_that_run_is_set_aside(|service, run| {
        let bob = approver()?;
        let mut gate = gate(7, run)?;
        let decision = mg::GateDecisionInput {
            gate: gate.id,
            decision: mg::GateDecision::BreakGlass,
            approver: bob.clone(),
            approver_role: mg::ApproverRole::new("ops".to_string()).ok_or("role")?,
            requester: bob.clone(),
            reason: None,
            evidence_shown: true,
            evidence_bundle_digest: gate.evidence_bundle_digest,
            delegated_to: None,
            break_glass_justification: Some("prod down".to_string()),
            decided_at_ms: 500,
        };
        let record = vb_runtime::manual_gate::evaluate_decision(&gate, 0, &bob, &decision)?;
        gate.separation_of_duties = mg::SeparationOfDuties::DistinctFromRequester;
        let seq = next_seq(service, run)?;
        let opened = vb_runtime::manual_gate::gate_opened_event(gate, 0, bob, seq);
        let decided =
            vb_runtime::manual_gate::gate_decision_event(run, EventSeq::new(seq.get() + 1), record);
        service.journal.append_strict_batch(&[opened, decided])?;
        Ok(())
    })
}

/// A run that was admitted but not driven yet, waiting at an open gate.
fn seed_gated_run(service: &IpcJournalService, run: RunId, id: u64) -> TestResult {
    let workflow = startup_workflow(false)?;
    let digest = workflow.digest();
    vb_storage::submit_artifact_with_contracts(
        &service.journal,
        &workflow,
        RuntimePolicy::Strict,
        &[],
    )?;
    let journal =
        vb_runtime::journal::StorageRuntimeJournal::shared_journaled(Arc::clone(&service.journal));
    let mut producer = vb_runtime::runtime::Runtime::new(
        NonZeroUsize::MIN,
        vb_runtime::shard::ShardConfig::default(),
        journal,
    )
    .map_err(|error| format!("valid test configuration: {error:?}"))?;
    producer.admit_compiled_submission(run, workflow, &[], CapabilitySet::empty(), &[])?;
    service
        .journal
        .put_run_header(&startup_header(run, digest))?;
    service.journal.persist_strict()?;
    let seq = next_seq(service, run)?;
    let opened = vb_runtime::manual_gate::gate_opened_event(gate(id, run)?, 0, approver()?, seq);
    service.journal.append_strict(&opened)?;
    Ok(())
}

#[test]
fn a_repeated_gate_id_sets_only_the_later_run_aside() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    let healthy = RunId::new(63);
    seed_gated_run(&service, RunId::new(61), 7)?;
    seed_gated_run(&service, RunId::new(62), 7)?;
    let ticket = seed_startup_run(&service, healthy, true)?;
    let (runtime, report) = start(&service)?;
    check_assert_eq!(set_aside_ids(&report), [62]);
    check_assert_eq!(runtime.lookup_pending_action_ticket(healthy, 0), ticket);
    check_assert_eq!(runtime.list_active_runs(9, None).len(), 2);
    Ok(())
}

#[test]
fn runs_of_both_durability_modes_are_served_together() -> TestResult {
    for order in [
        [RuntimePolicy::Strict, RuntimePolicy::Journaled],
        [RuntimePolicy::Journaled, RuntimePolicy::Strict],
    ] {
        let dir = tempfile::tempdir()?;
        let service = startup_service(dir.path())?;
        let [first, second] = order;
        let one = seed_startup_run_with_policy(&service, RunId::new(71), true, first)?;
        let two = seed_startup_run_with_policy(&service, RunId::new(72), true, second)?;
        seed_startup_run_with_policy(&service, RunId::new(73), false, first)?;
        let (runtime, report) = start(&service)?;
        check_assert_eq!(set_aside_ids(&report), [0_u64; 0]);
        check_assert_eq!(runtime.lookup_pending_action_ticket(RunId::new(71), 0), one);
        check_assert_eq!(runtime.lookup_pending_action_ticket(RunId::new(72), 0), two);
    }
    Ok(())
}

/// Copies a run's history with another start time.
fn restamp(
    source: &IpcJournalService,
    target: &IpcJournalService,
    run: RunId,
    started: u64,
) -> TestResult {
    let mut history = source.journal.events_for_run_full(run)?;
    let mut origin = None;
    for (index, event) in history.iter_mut().enumerate() {
        if let JournalEvent::RunBudgetOriginEvent { started_millis, .. } = event {
            *started_millis = started;
            origin = Some(index.checked_add(1).ok_or("budget origin overflow")?);
        }
    }
    let (admission, tail) = history.split_at(origin.ok_or("a run has a budget origin")?);
    let inputs = source.journal.run_inputs(run)?.ok_or("missing inputs")?;
    target
        .queue
        .enqueue_journaled_admission_batch(admission.to_vec(), inputs)?;
    target.flush_startup_journal()?;
    target.journal.append_strict_batch(tail)?;
    target
        .journal
        .put_run_header(&source.journal.run_header(run)?.ok_or("missing header")?)?;
    Ok(())
}

#[test]
fn a_clock_that_is_behind_strands_no_run() -> TestResult {
    let run = RunId::new(75);
    let (from, to) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let (source, service) = (startup_service(from.path())?, startup_service(to.path())?);
    let ticket = seed_startup_run(&source, run, true)?;
    seed_startup_run(&service, RunId::new(76), true)?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_millis();
    restamp(&source, &service, run, u64::try_from(now)? + 3_600_000)?;
    let (runtime, report) = start(&service)?;
    check_assert_eq!(set_aside_ids(&report), [0_u64; 0]);
    check_assert_eq!(runtime.lookup_pending_action_ticket(run, 0), ticket);
    Ok(())
}

fn retrying_workflow() -> TestResult<vb_core::CompiledWorkflow> {
    let mut parts = startup_workflow(true)?.to_parts();
    let node = parts.nodes.first_mut().ok_or("the action node")?;
    node.retry = Some(vb_core::workflow::CompiledRetryPolicy {
        max_attempts: 3,
        delay_ms: 0,
    });
    parts.digest = WorkflowDigest::from_bytes([0; 32]);
    parts.digest =
        WorkflowDigest::from_bytes(*blake3::hash(&postcard::to_allocvec(&parts)?).as_bytes());
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

/// A run in its first attempt whose action already failed twice.
fn seed_twice_failed_action(service: &IpcJournalService, run: RunId) -> TestResult {
    let workflow = retrying_workflow()?;
    let digest = workflow.digest();
    let contracts: Box<[ActionContract]> = Box::from([startup_contract()?]);
    let journal =
        vb_runtime::journal::StorageRuntimeJournal::shared_journaled(Arc::clone(&service.journal));
    vb_storage::submit_artifact_with_contracts(
        &service.journal,
        &workflow,
        RuntimePolicy::Strict,
        &contracts,
    )?;
    let mut producer = vb_runtime::runtime::Runtime::new(
        NonZeroUsize::MIN,
        vb_runtime::shard::ShardConfig::default(),
        journal,
    )
    .map_err(|error| format!("valid test configuration: {error:?}"))?;
    producer.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        Box::from([(SlotIdx::ZERO, SlotValue::I64(7))]),
        CapabilitySet::empty(),
        contracts,
    )?;
    producer.tick_all()?;
    for _ in 0..2 {
        let ticket = producer
            .lookup_pending_action_ticket(run, 0)
            .ok_or("the action must be pending")?;
        producer.fail_action(ticket, vb_core::action::ActionFailureCode::Timeout.into())?;
        for _ in 0..3 {
            producer.tick_all()?;
        }
    }
    service
        .journal
        .put_run_header(&startup_header(run, digest))?;
    Ok(())
}

#[test]
fn an_overdue_run_fails_in_its_run_attempt_not_its_action_attempt() -> TestResult {
    let run = RunId::new(81);
    let (from, to) = (tempfile::tempdir()?, tempfile::tempdir()?);
    let (source, service) = (startup_service(from.path())?, startup_service(to.path())?);
    seed_twice_failed_action(&source, run)?;
    vb_storage::submit_artifact_with_contracts(
        &service.journal,
        &retrying_workflow()?,
        RuntimePolicy::Strict,
        &[startup_contract()?],
    )?;
    restamp(&source, &service, run, 1)?;
    let (_, report) = start(&service)?;
    check_assert_eq!(report.expired, [run]);
    let events = service.journal.events_for_run_full(run)?;
    let last = events.last().ok_or("history")?;
    check_condition!(matches!(
        last,
        JournalEvent::RunFailedEvent { attempt: 1, .. }
    ));
    let (_, again) = start(&service)?;
    check_assert_eq!((again.expired.len(), again.set_aside.len()), (0, 0));
    check_assert_eq!(service.journal.events_for_run_full(run)?, events);
    Ok(())
}

fn small_runtime(
    service: &IpcJournalService,
    config: vb_runtime::shard::ShardConfig,
) -> TestResult<vb_runtime::runtime::Runtime> {
    let journal =
        vb_runtime::journal::RuntimeJournalConfig::new(vb_storage::DurabilityProfile::Journaled)
            .shared_journal(Arc::clone(&service.journal), Arc::clone(&service.queue))?;
    Ok(
        vb_runtime::runtime::Runtime::new(NonZeroUsize::MIN, config, journal)
            .map_err(|error| format!("valid test configuration: {error:?}"))?,
    )
}

/// The first run fills the engine and the second waits. When the first one ends,
/// the second is recovered without a restart.
fn check_the_second_run_waits_for_a_place(
    service: &IpcJournalService,
    config: vb_runtime::shard::ShardConfig,
    [first, second]: [RunId; 2],
) -> TestResult {
    let reporter = IpcReporter::new()?;
    let mut runtime = small_runtime(service, config)?;
    let mut report = recover_startup(service, &mut runtime, STARTUP_HEADER_SCAN_LIMIT)?;
    let mut resolver = StorageWorkflowResolver {
        journal: Arc::clone(&service.journal),
        available_names: Default::default(),
    };
    check_assert_eq!(set_aside_ids(&report), [0_u64; 0]);
    check_assert_eq!(report.waiting.first(), Some(second));
    let before = service.journal.events_for_run_full(second)?;
    let held = |runtime: &vb_runtime::runtime::Runtime| -> Vec<RunId> {
        let active = runtime.list_active_runs(9, None);
        active.iter().map(|summary| summary.run_id).collect()
    };
    for _ in 0..3 {
        service.serve_waiting(&mut runtime, &mut resolver, &mut report, &reporter)?;
    }
    check_assert_eq!(held(&runtime), [first]);
    runtime.cancel_run(first)?;
    runtime.tick_all()?;
    for _ in 0..3 {
        service.serve_waiting(&mut runtime, &mut resolver, &mut report, &reporter)?;
    }
    check_assert_eq!(held(&runtime), [second]);
    check_assert_eq!(report.waiting.len(), 0);
    check_assert_eq!(service.journal.events_for_run_full(second)?, before);
    Ok(())
}

#[test]
fn a_run_over_the_active_cap_gets_the_place_that_frees() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    let runs = [RunId::new(520), RunId::new(521)];
    for run in runs {
        seed_startup_run(&service, run, true)?;
    }
    let config = vb_runtime::shard::ShardConfig {
        max_active_runs: 1,
        ..vb_runtime::shard::ShardConfig::default()
    };
    check_the_second_run_waits_for_a_place(&service, config, runs)
}

#[test]
fn a_run_over_the_gate_cap_gets_the_place_that_frees() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    let runs = [RunId::new(530), RunId::new(531)];
    for (run, gate) in runs.into_iter().zip([7, 8]) {
        seed_gated_run(&service, run, gate)?;
    }
    let config = vb_runtime::shard::ShardConfig {
        max_open_gates: 1,
        ..vb_runtime::shard::ShardConfig::default()
    };
    check_the_second_run_waits_for_a_place(&service, config, runs)
}

#[test]
fn one_oversized_run_is_named_and_the_others_are_served() -> TestResult {
    check_only_that_run_is_set_aside(|service, run| {
        let first = next_seq(service, run)?.get();
        let rows: Vec<_> = (first..vb_storage::MAX_RUN_EVENTS)
            .map(|seq| JournalEvent::StepStarted {
                run,
                seq: EventSeq::new(seq),
                step: StepIdx::ZERO,
                attempt: 1,
            })
            .collect();
        for part in rows.chunks(4_096) {
            service.journal.append_strict_batch(part)?;
        }
        Ok(())
    })
}

#[path = "earlier_error.rs"]
mod earlier_error;
