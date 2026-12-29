use super::*;
use vb_core::action::{ActionContract, ActionName, Idempotency, RetrySafety, SideEffect};
use vb_core::{
    ActionId, CapabilitySet, CompiledNodeKind, ConstIdx, ConstValue, RunId, RuntimePolicy, SlotIdx,
    SlotValue, StepIdx, WorkflowDigest, WorkflowId, WorkflowParts,
};

use vb_storage::journal::startup_discovery::StartupRunState;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// The policy that a start on this store would serve new submissions with.
fn detect_admission_policy(
    journal: &vb_storage::FjallJournal,
) -> Result<RuntimePolicy, vb_storage::JournalError> {
    Ok(startup::find_stored_runs(journal, STARTUP_HEADER_SCAN_LIMIT)?.policy)
}

fn startup_service(path: &std::path::Path) -> TestResult<IpcJournalService> {
    Ok(IpcJournalService {
        journal: Arc::new(vb_storage::FjallJournal::open(path, None)?),
        queue: Arc::new(vb_storage::JournalWriterQueue::new(
            1024,
            64,
            vb_storage::StorageLimits::DEFAULT,
        )?),
    })
}

fn startup_runtime(service: &IpcJournalService) -> TestResult<vb_runtime::runtime::Runtime> {
    let journal =
        vb_runtime::journal::RuntimeJournalConfig::new(vb_storage::DurabilityProfile::Journaled)
            .shared_journal(Arc::clone(&service.journal), Arc::clone(&service.queue))?;
    Ok(vb_runtime::runtime::Runtime::new(
        NonZeroUsize::MIN,
        vb_runtime::shard::ShardConfig::default(),
        journal,
    )
    .map_err(|error| format!("valid test configuration: {error:?}"))?)
}

fn startup_header(run: RunId, digest: WorkflowDigest) -> vb_storage::RunHeaderRecord {
    vb_storage::RunHeaderRecord {
        run,
        workflow_id: WorkflowId::new(1),
        compiled_digest: digest,
        status: 0,
        accepted_at_ms: 0,
    }
}

fn startup_workflow(pending: bool) -> TestResult<vb_core::CompiledWorkflow> {
    let first = if pending {
        CompiledNodeKind::Do {
            action: ActionId::new(0),
            input: SlotIdx::ZERO,
        }
    } else {
        CompiledNodeKind::SetConst {
            value: ConstIdx::new(0),
        }
    };
    let result = if pending {
        SlotIdx::new(1)
    } else {
        SlotIdx::ZERO
    };
    let mut parts = WorkflowParts {
        semantic_source_identity: None,
        source_metadata: None,
        name: Box::from("ipc-startup-retained"),
        digest: WorkflowDigest::from_bytes([0; 32]),
        nodes: Box::from([
            vb_core::workflow::node(StepIdx::ZERO, first, Some(result), Some(StepIdx::new(1))),
            vb_core::workflow::node(
                StepIdx::new(1),
                CompiledNodeKind::Finish { result },
                None,
                None,
            ),
        ]),
        expressions: Box::from([]),
        accessors: Box::from([]),
        constants: Box::from([ConstValue::I64(7)]),
        slot_count: 2,
        symbols_count: 0,
        entry: StepIdx::ZERO,
        step_names: Box::from([]),
        resource_contract: vb_core::ResourceContract::DEFAULT,
        input_slots: if pending {
            Box::from([vb_core::CompiledInputSlot {
                slot: SlotIdx::ZERO,
                kind: vb_core::InputSlotKind::I64,
                constraint: vb_core::CompiledInputConstraint::required(),
            }])
        } else {
            Box::from([])
        },
    };
    parts.digest =
        WorkflowDigest::from_bytes(*blake3::hash(&postcard::to_allocvec(&parts)?).as_bytes());
    Ok(vb_core::CompiledWorkflow::try_from_parts(parts)?)
}

pub(super) fn startup_contract() -> TestResult<ActionContract> {
    Ok(ActionContract {
        id: ActionId::new(0),
        name: ActionName::new("startup-test")?,
        input_slot_count: 1,
        output_slot_count: 1,
        max_input_bytes: 1024,
        max_output_bytes: 1024,
        timeout_ms: 5000,
        idempotency: Idempotency::DeterministicPure,
        side_effect: SideEffect::None,
        retry_safety: RetrySafety::Safe,
        required_capabilities: Box::from([]),
    })
}

pub(super) fn seed_startup_run(
    service: &IpcJournalService,
    run: RunId,
    pending: bool,
) -> TestResult<Option<vb_core::ActionTicket>> {
    seed_startup_run_with_policy(service, run, pending, RuntimePolicy::Strict)
}

fn seed_startup_run_with_policy(
    service: &IpcJournalService,
    run: RunId,
    pending: bool,
    policy: RuntimePolicy,
) -> TestResult<Option<vb_core::ActionTicket>> {
    let workflow = startup_workflow(pending)?;
    let digest = workflow.digest();
    let contracts: Box<[ActionContract]> = if pending {
        Box::from([startup_contract()?])
    } else {
        Box::from([])
    };
    vb_storage::submit_artifact_with_contracts(&service.journal, &workflow, policy, &contracts)?;
    let journal =
        vb_runtime::journal::StorageRuntimeJournal::shared_journaled(Arc::clone(&service.journal));
    let mut producer = vb_runtime::runtime::Runtime::new(
        NonZeroUsize::MIN,
        vb_runtime::shard::ShardConfig {
            policy,
            ..vb_runtime::shard::ShardConfig::default()
        },
        journal,
    )
    .map_err(|error| format!("valid test configuration: {error:?}"))?;
    producer.submit_direct_with_inputs_grants_and_contracts(
        run,
        workflow,
        if pending {
            Box::from([(SlotIdx::ZERO, SlotValue::I64(7))])
        } else {
            Box::from([])
        },
        CapabilitySet::empty(),
        contracts,
    )?;
    check_condition!(producer.tick_all()?);
    let ticket = producer.lookup_pending_action_ticket(run, 0);
    check_assert_eq!(ticket.is_some(), pending);
    service
        .journal
        .put_run_header(&startup_header(run, digest))?;
    service.journal.persist_strict()?;
    Ok(ticket)
}

fn stored_bytes(service: &IpcJournalService, run: RunId) -> TestResult<usize> {
    let mut bytes = None;
    service.journal.try_for_each_startup_run_bounded(
        NonZeroUsize::MIN,
        NonZeroUsize::MIN,
        |found| {
            if let (true, StartupRunState::TooLarge { encoded_bytes, .. }) =
                (found.run == run, found.state)
            {
                bytes = Some(encoded_bytes);
            }
            Ok::<(), vb_storage::JournalError>(())
        },
    )?;
    Ok(bytes.ok_or("the run has rows")?)
}

#[test]
fn startup_sets_each_run_over_the_row_limit_aside_without_journal_changes() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    let digest = WorkflowDigest::from_bytes([7; 32]);
    for id in 1..=3 {
        let run = RunId::new(id);
        service
            .journal
            .put_run_header(&startup_header(run, digest))?;
        service
            .journal
            .append_strict(&vb_storage::JournalEvent::RunAccepted {
                run,
                seq: vb_storage::EventSeq::ZERO,
                workflow: digest,
            })?;
        service
            .journal
            .append_strict(&vb_storage::JournalEvent::RunAdmission {
                run,
                seq: vb_storage::EventSeq::new(1),
                artifact_digest: digest,
                input_digest: vb_storage::RunInputBinding::Digest(digest),
                policy_pin: vb_storage::RunPolicyPin::Pinned(digest),
                granted_capabilities: CapabilitySet::empty(),
                policy: RuntimePolicy::Strict,
            })?;
    }
    let before = service.journal.events_for_run_full(RunId::new(1))?;
    let mut runtime = startup_runtime(&service)?;
    let report = recover_startup(&service, &mut runtime, 2)?;
    let reasons: Vec<_> = report
        .set_aside
        .iter()
        .map(|left| (left.run.get(), left.reason.to_string()))
        .collect();
    let bytes = stored_bytes(&service, RunId::new(1))?;
    let reason = format!(
        "durable recovery failed: 3 rows with {bytes} bytes are more than one run may have"
    );
    check_assert_eq!(
        reasons,
        [(1, reason.clone()), (2, reason.clone()), (3, reason)]
    );
    check_assert_eq!(service.journal.events_for_run_full(RunId::new(1))?, before);
    check_assert_eq!(service.queue.pending_profile_counts()?.journaled, 0);
    check_assert_eq!(STARTUP_HEADER_SCAN_LIMIT, 65_532);
    Ok(())
}

#[test]
fn startup_skips_current_terminal_history_without_using_stale_header_status() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    let run = RunId::new(41);
    check_condition!(seed_startup_run(&service, run, false)?.is_none());
    let before = service.journal.events_for_run_full(run)?;
    let mut runtime = startup_runtime(&service)?;
    recover_startup(&service, &mut runtime, STARTUP_HEADER_SCAN_LIMIT)?;
    check_assert_eq!(service.journal.events_for_run_full(run)?, before);
    check_condition!(!matches!(
        runtime.snapshot_run(run, 1)?,
        vb_runtime::shard::InspectResponse::Found(_)
    ));
    Ok(())
}

#[test]
fn startup_skips_expired_completed_run_and_restores_unrelated_pending_action() -> TestResult {
    let completed = RunId::new(39);
    let pending = RunId::new(40);
    let source_dir = tempfile::tempdir()?;
    let source = startup_service(source_dir.path())?;
    check_condition!(seed_startup_run(&source, completed, false)?.is_none());
    let mut history = source.journal.events_for_run_full(completed)?;
    let origin = history
        .iter_mut()
        .enumerate()
        .find_map(|(index, event)| match event {
            vb_storage::JournalEvent::RunBudgetOriginEvent { started_millis, .. } => {
                *started_millis = 1;
                Some(index)
            }
            _ => None,
        })
        .ok_or("completed run must have a budget origin")?;
    let (admission, tail) = history.split_at(origin + 1);
    check_condition!(matches!(
        history.last(),
        Some(vb_storage::JournalEvent::RunFinished { .. })
    ));
    let inputs = source
        .journal
        .run_inputs(completed)?
        .ok_or("missing admitted inputs")?;
    let header = source
        .journal
        .run_header(completed)?
        .ok_or("missing run header")?;

    let dir = tempfile::tempdir()?;
    {
        let service = startup_service(dir.path())?;
        vb_storage::submit_artifact(
            &service.journal,
            &startup_workflow(false)?,
            RuntimePolicy::Strict,
        )?;
        service
            .queue
            .enqueue_journaled_admission_batch(admission.to_vec(), inputs)?;
        service.flush_startup_journal()?;
        service.journal.append_strict_batch(tail)?;
        service.journal.put_run_header(&header)?;
        let ticket = seed_startup_run(&service, pending, true)?.ok_or("missing pending ticket")?;
        drop(service);
        let reopened = startup_service(dir.path())?;
        let before = reopened.journal.events_for_run_full(pending)?;
        let mut runtime = startup_runtime(&reopened)?;
        recover_startup(&reopened, &mut runtime, STARTUP_HEADER_SCAN_LIMIT)?;
        check_assert_eq!(
            runtime.lookup_pending_action_ticket(pending, 0),
            Some(ticket)
        );
        check_assert_eq!(reopened.journal.events_for_run_full(pending)?, before);
        check_assert_eq!(reopened.journal.events_for_run_full(completed)?, history);
        check_assert_eq!(runtime.list_active_runs(3, None).len(), 1);
    }
    Ok(())
}

#[test]
fn startup_processes_enqueued_recover_before_returning_pending_ticket() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    let run = RunId::new(42);
    let ticket = seed_startup_run(&service, run, true)?.ok_or("pending ticket required")?;
    let before = service.journal.events_for_run_full(run)?;
    let mut runtime = startup_runtime(&service)?;
    check_condition!(runtime.lookup_pending_action_ticket(run, 0).is_none());
    recover_startup(&service, &mut runtime, STARTUP_HEADER_SCAN_LIMIT)?;
    check_assert_eq!(runtime.lookup_pending_action_ticket(run, 0), Some(ticket));
    check_assert_eq!(service.journal.events_for_run_full(run)?, before);
    check_assert_eq!(service.queue.pending_profile_counts()?.journaled, 0);
    Ok(())
}

fn check_set_aside(report: &startup::StartupReport, run: RunId, expected: &str) -> TestResult {
    check_assert_eq!(report.expired.len(), 0);
    check_assert_eq!(report.set_aside.len(), 1);
    let skipped = report.set_aside.first().ok_or("run must be set aside")?;
    check_assert_eq!(skipped.run, run);
    check_condition!(matches!(&skipped.reason,
        vb_runtime::RuntimeError::RecoveryCannotResume { reason } if reason == expected
    ));
    Ok(())
}

#[test]
fn startup_preserves_admission_refusal_and_leaves_history_unchanged() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    let run = RunId::new(43);
    let digest = WorkflowDigest::from_bytes([8; 32]);
    service
        .journal
        .put_run_header(&startup_header(run, digest))?;
    service
        .journal
        .append_strict(&vb_storage::JournalEvent::RunAccepted {
            run,
            seq: vb_storage::EventSeq::ZERO,
            workflow: digest,
        })?;
    let before = service.journal.events_for_run_full(run)?;
    let mut runtime = startup_runtime(&service)?;
    let report = recover_startup(&service, &mut runtime, STARTUP_HEADER_SCAN_LIMIT)?;
    check_set_aside(&report, run, "admission_missing")?;
    check_assert_eq!(service.journal.events_for_run_full(run)?, before);
    check_condition!(!matches!(
        runtime.snapshot_run(run, 1)?,
        vb_runtime::shard::InspectResponse::Found(_)
    ));
    Ok(())
}

#[test]
fn startup_discovers_acceptance_only_without_header_and_preserves_refusal() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    let run = RunId::new(44);
    service
        .journal
        .append_strict(&vb_storage::JournalEvent::RunAccepted {
            run,
            seq: vb_storage::EventSeq::ZERO,
            workflow: WorkflowDigest::from_bytes([8; 32]),
        })?;
    check_condition!(service.journal.run_header(run)?.is_none());
    let before = service.journal.events_for_run_full(run)?;
    let mut runtime = startup_runtime(&service)?;
    let report = recover_startup(&service, &mut runtime, STARTUP_HEADER_SCAN_LIMIT)?;
    check_set_aside(&report, run, "admission_missing")?;
    check_assert_eq!(service.journal.events_for_run_full(run)?, before);
    check_assert_eq!(service.queue.pending_profile_counts()?.journaled, 0);
    check_condition!(!matches!(
        runtime.snapshot_run(run, 1)?,
        vb_runtime::shard::InspectResponse::Found(_)
    ));
    Ok(())
}

fn startup_runtime_with_policy(
    service: &IpcJournalService,
    policy: RuntimePolicy,
) -> TestResult<vb_runtime::runtime::Runtime> {
    let journal =
        vb_runtime::journal::RuntimeJournalConfig::new(vb_storage::DurabilityProfile::Journaled)
            .shared_journal(Arc::clone(&service.journal), Arc::clone(&service.queue))?;
    Ok(vb_runtime::runtime::Runtime::new(
        NonZeroUsize::MIN,
        vb_runtime::shard::ShardConfig {
            policy,
            ..vb_runtime::shard::ShardConfig::default()
        },
        journal,
    )
    .map_err(|error| format!("valid test configuration: {error:?}"))?)
}

#[test]
fn a_stored_run_keeps_its_admission_policy_whatever_the_server_serves() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    let run = RunId::new(61);
    let ticket = seed_startup_run_with_policy(&service, run, true, RuntimePolicy::Journaled)?;
    check_assert_eq!(
        detect_admission_policy(&service.journal)?,
        RuntimePolicy::Journaled
    );
    for policy in [RuntimePolicy::Strict, RuntimePolicy::Journaled] {
        let mut runtime = startup_runtime_with_policy(&service, policy)?;
        let report = recover_startup(&service, &mut runtime, STARTUP_HEADER_SCAN_LIMIT)?;
        check_assert_eq!(report.set_aside.len(), 0);
        check_assert_eq!(runtime.lookup_pending_action_ticket(run, 0), ticket);
    }
    Ok(())
}

/// Only the rows that say under which policy a run was admitted and whether it is over.
fn admit_rows(
    service: &IpcJournalService,
    run: RunId,
    live: bool,
    policy: RuntimePolicy,
) -> TestResult {
    use vb_storage::{EventSeq, JournalEvent};
    let digest = WorkflowDigest::from_bytes([7; 32]);
    let mut rows = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::ZERO,
            workflow: digest,
        },
        JournalEvent::RunAdmission {
            run,
            seq: EventSeq::new(1),
            artifact_digest: digest,
            input_digest: vb_storage::RunInputBinding::Digest(digest),
            policy_pin: vb_storage::RunPolicyPin::Pinned(digest),
            granted_capabilities: CapabilitySet::empty(),
            policy,
        },
    ];
    if !live {
        rows.push(JournalEvent::RunFinished {
            run,
            seq: EventSeq::new(2),
            result: SlotIdx::ZERO,
            attempt: 1,
        });
    }
    Ok(service.journal.append_strict_batch(&rows)?)
}

#[test]
fn new_submissions_follow_the_live_runs_and_are_strict_when_those_differ() -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    let seed = |run, live, policy| admit_rows(&service, RunId::new(run), live, policy);
    check_assert_eq!(
        detect_admission_policy(&service.journal)?,
        RuntimePolicy::Strict
    );
    seed(71, false, RuntimePolicy::Journaled)?;
    check_assert_eq!(
        detect_admission_policy(&service.journal)?,
        RuntimePolicy::Journaled
    );
    seed(72, false, RuntimePolicy::Strict)?;
    check_assert_eq!(
        detect_admission_policy(&service.journal)?,
        RuntimePolicy::Strict
    );
    seed(73, true, RuntimePolicy::Journaled)?;
    check_assert_eq!(
        detect_admission_policy(&service.journal)?,
        RuntimePolicy::Journaled
    );
    seed(74, true, RuntimePolicy::Strict)?;
    check_assert_eq!(
        detect_admission_policy(&service.journal)?,
        RuntimePolicy::Strict
    );
    Ok(())
}

/// Rewrites a pending run's start time so that its lifetime ended long ago.
fn seed_expired_pending_run(service: &IpcJournalService, run: RunId) -> TestResult {
    let source_dir = tempfile::tempdir()?;
    let source = startup_service(source_dir.path())?;
    seed_startup_run(&source, run, true)?.ok_or("missing pending ticket")?;
    let mut history = source.journal.events_for_run_full(run)?;
    let origin = history
        .iter_mut()
        .enumerate()
        .find_map(|(index, event)| match event {
            vb_storage::JournalEvent::RunBudgetOriginEvent { started_millis, .. } => {
                *started_millis = 1;
                Some(index)
            }
            _ => None,
        })
        .ok_or("pending run must have a budget origin")?;
    let (admission, tail) =
        history.split_at(origin.checked_add(1).ok_or("budget origin overflow")?);
    let inputs = source.journal.run_inputs(run)?.ok_or("missing inputs")?;
    let header = source.journal.run_header(run)?.ok_or("missing header")?;
    service
        .queue
        .enqueue_journaled_admission_batch(admission.to_vec(), inputs)?;
    service.flush_startup_journal()?;
    service.journal.append_strict_batch(tail)?;
    service.journal.put_run_header(&header)?;
    Ok(())
}

/// Accepts the workflow of the pending runs as the first one, as the stores do that a run
/// is copied from. Its digest depends on that.
fn accept_pending_workflow(service: &IpcJournalService) -> TestResult {
    vb_storage::submit_artifact_with_contracts(
        &service.journal,
        &startup_workflow(true)?,
        RuntimePolicy::Strict,
        &[startup_contract()?],
    )?;
    Ok(())
}

#[test]
fn startup_fails_an_expired_run_once_and_still_recovers_the_others() -> TestResult {
    let (expired, pending) = (RunId::new(45), RunId::new(46));
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    let ticket = seed_startup_run(&service, pending, true)?.ok_or("missing pending ticket")?;
    seed_expired_pending_run(&service, expired)?;
    let before = service.journal.events_for_run_full(expired)?;

    let mut runtime = startup_runtime(&service)?;
    let report = recover_startup(&service, &mut runtime, STARTUP_HEADER_SCAN_LIMIT)?;
    check_assert_eq!(report.expired, vec![expired]);
    check_assert_eq!(report.set_aside.len(), 0);
    check_assert_eq!(
        runtime.lookup_pending_action_ticket(pending, 0),
        Some(ticket)
    );
    let after = service.journal.events_for_run_full(expired)?;
    let (last, prefix) = after.split_last().ok_or("missing history")?;
    check_assert_eq!(prefix, before.as_slice());
    check_condition!(matches!(
        last,
        vb_storage::JournalEvent::RunFailedEvent { run, attempt: 1, .. } if *run == expired
    ));

    let mut restarted = startup_runtime(&service)?;
    let report = recover_startup(&service, &mut restarted, STARTUP_HEADER_SCAN_LIMIT)?;
    check_assert_eq!(report.expired.len(), 0);
    check_assert_eq!(report.set_aside.len(), 0);
    check_assert_eq!(service.journal.events_for_run_full(expired)?, after);
    Ok(())
}

#[test]
fn startup_sets_one_unrecoverable_run_aside_and_recovers_the_others() -> TestResult {
    for refused in [RunId::new(47), RunId::new(49)] {
        let pending = RunId::new(48);
        let dir = tempfile::tempdir()?;
        let service = startup_service(dir.path())?;
        let ticket = seed_startup_run(&service, pending, true)?.ok_or("missing pending ticket")?;
        service
            .journal
            .append_strict(&vb_storage::JournalEvent::RunAccepted {
                run: refused,
                seq: vb_storage::EventSeq::ZERO,
                workflow: WorkflowDigest::from_bytes([8; 32]),
            })?;
        let before = service.journal.events_for_run_full(refused)?;
        let mut runtime = startup_runtime(&service)?;
        let report = recover_startup(&service, &mut runtime, STARTUP_HEADER_SCAN_LIMIT)?;
        check_set_aside(&report, refused, "admission_missing")?;
        check_assert_eq!(
            runtime.lookup_pending_action_ticket(pending, 0),
            Some(ticket)
        );
        check_assert_eq!(service.journal.events_for_run_full(refused)?, before);
    }
    Ok(())
}

#[path = "ipc_startup_recovery_tests/full_history.rs"]
mod full_history;
#[path = "ipc_startup_recovery_tests/isolation.rs"]
mod isolation;
#[path = "ipc_startup_recovery_tests/server_startup.rs"]
mod server_startup;
#[path = "ipc_startup_recovery_tests/settle_rows.rs"]
mod settle_rows;

#[path = "ipc_startup_recovery_tests/checkpoint_retry.rs"]
mod checkpoint_retry;

#[path = "ipc_startup_recovery_tests/loaded_completion.rs"]
mod loaded_completion;
