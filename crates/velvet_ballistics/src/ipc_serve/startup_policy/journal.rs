//! StartupIsolation: Recover(Unfit), Recover(Live), Recover(Live), Serve,
//! EndRun, FillPlace. Each live run needs the only open-gate slot.
use super::{RunOutcome, StartupStep};
use crate::ipc_serve::{
    IpcJournalService, IpcReporter, STARTUP_HEADER_SCAN_LIMIT, StorageWorkflowResolver, startup,
};
use std::{num::NonZeroUsize, sync::Arc};
use vb_core::{RunId, manual_gate as mg};
use vb_runtime::{runtime::Runtime, shard::ShardConfig};
use vb_storage::{EventSeq, JournalEvent};

type Check<T = ()> = Result<T, Box<dyn std::error::Error>>;
type Row = (RunOutcome, bool, StartupStep);
const UNFIT: RunId = RunId::new(41);
const FIRST: RunId = RunId::new(42);
const SECOND: RunId = RunId::new(43);
const SOURCE: &[u8] = b"version: velvet-ballistics/v1
name: isolation
when: {manual: {}}
steps:
  - id: first
    set: {output: answer, value: '42'}
  - id: done
    finish: {result: answer}
";

fn opened(run: RunId, seq: EventSeq) -> Check<JournalEvent> {
    let gate = mg::ManualGate {
        id: mg::GateId::new(run.get()),
        run,
        action: vb_core::ActionId::new(9),
        risk: mg::RiskClass::Medium,
        compensatable: true,
        required_role: mg::ApproverRole::new("ops".to_owned()).ok_or("role")?,
        separation_of_duties: mg::SeparationOfDuties::Disabled,
        evidence_bundle_digest: mg::GateDigest::from_bytes([1; 32]),
        prompt_digest: mg::GateDigest::from_bytes([2; 32]),
        timeout_ms: 60_000,
        escalation_policy_digest: mg::GateDigest::from_bytes([3; 32]),
        break_glass_allowed: false,
        approval_reason_required: false,
    };
    let requester = mg::ApproverId::new("owner".to_owned()).ok_or("requester")?;
    Ok(vb_runtime::manual_gate::gate_opened_event(
        gate, 0, requester, seq,
    ))
}

fn seed(service: &IpcJournalService) -> Check {
    let db = &service.journal;
    db.append_strict(&JournalEvent::RunAccepted {
        run: UNFIT,
        seq: EventSeq::ZERO,
        workflow: vb_core::WorkflowDigest::from_bytes([8; 32]),
    })?;
    let plan = vb_compile::compile_workflow(SOURCE).map_err(|e| format!("{e:?}"))?;
    vb_storage::submit_artifact(db, &plan, vb_core::RuntimePolicy::Strict)?;
    let journal = vb_runtime::journal::StorageRuntimeJournal::shared_strict(Arc::clone(db));
    let mut producer = Runtime::new(NonZeroUsize::MIN, ShardConfig::default(), journal)?;
    for run in [FIRST, SECOND] {
        producer.admit_compiled_submission(
            run,
            plan.clone(),
            &[],
            vb_core::CapabilitySet::empty(),
            &[],
        )?;
        producer.persist_admitted_run(run)?;
        let rows = db.events_for_run_full(run)?;
        let seq = EventSeq::new(u64::try_from(rows.len())?);
        db.append_strict(&opened(run, seq)?)?;
    }
    Ok(())
}

fn start(service: &IpcJournalService) -> Check<(Runtime, startup::StartupReport)> {
    let journal =
        vb_runtime::journal::RuntimeJournalConfig::new(vb_storage::DurabilityProfile::Journaled)
            .shared_journal(Arc::clone(&service.journal), Arc::clone(&service.queue))?;
    let config = ShardConfig {
        max_open_gates: 1,
        ..ShardConfig::default()
    };
    let mut runtime = Runtime::new(NonZeroUsize::MIN, config, journal)?;
    let report = startup::recover_startup(service, &mut runtime, STARTUP_HEADER_SCAN_LIMIT)?;
    Ok((runtime, report))
}

fn active(runtime: &Runtime, expected: RunId) -> Check {
    let runs = runtime.list_active_runs(3, None);
    check_assert_eq!(runs.len(), 1);
    check_assert_eq!(runs.first().map(|entry| entry.run_id), Some(expected));
    check_assert_eq!(runtime.occupancy().gates, 1);
    Ok(())
}

fn settle(
    rows: &[Row],
    outcome: RunOutcome,
    run: RunId,
    runtime: &Runtime,
    report: &startup::StartupReport,
) -> Check {
    let observed = if report.set_aside.iter().any(|entry| entry.run == run) {
        StartupStep::SetAside
    } else if report.waiting.first() == Some(run) {
        StartupStep::Wait
    } else {
        active(runtime, run)?;
        StartupStep::Next
    };
    // The queue is empty before each Recover and after removing the FillPlace head.
    let row = rows
        .iter()
        .find(|(kind, room, _)| *kind == outcome && *room)
        .ok_or("missing Room transition")?;
    check_assert_eq!(row.2, observed, "{outcome:?}");
    Ok(())
}

fn initial(rows: &[Row], runtime: &Runtime, report: &startup::StartupReport) -> Check {
    check_condition!(report.expired.is_empty());
    let [skipped] = report.set_aside.as_slice() else {
        return Err("expected one refusal".into());
    };
    check_assert_eq!(skipped.run, UNFIT);
    check_condition!(
        matches!(&skipped.reason, vb_runtime::RuntimeError::RecoveryCannotResume { reason } if reason == "admission_missing")
    );
    settle(rows, RunOutcome::Refused, UNFIT, runtime, report)?;
    settle(rows, RunOutcome::Resumed, FIRST, runtime, report)?;
    check_assert_eq!(report.waiting.first(), Some(SECOND));
    check_assert_eq!(report.waiting.len(), 1);
    check_assert_eq!(runtime.waiting_count(), 1);
    settle(rows, RunOutcome::NoPlace, SECOND, runtime, report)
}

fn serve(service: &IpcJournalService, rows: &[Row]) -> Check {
    let (mut runtime, mut report) = start(service)?;
    initial(rows, &runtime, &report)?;
    let reporter = IpcReporter::new()?;
    let mut resolver = StorageWorkflowResolver {
        journal: Arc::clone(&service.journal),
        available_names: std::mem::take(&mut report.available_names),
    };
    // FillPlace is disabled before EndRun, even with a nonempty queue.
    service.serve_waiting(&mut runtime, &mut resolver, &mut report, &reporter)?;
    active(&runtime, FIRST)?;
    check_assert_eq!(report.waiting.first(), Some(SECOND));
    check_condition!(report.set_aside.is_empty());
    runtime.cancel_run(FIRST)?;
    runtime.tick_all()?;
    service.serve_waiting(&mut runtime, &mut resolver, &mut report, &reporter)?;
    check_assert_eq!(runtime.waiting_count(), 0);
    check_assert_eq!(report.waiting.len(), 0);
    settle(rows, RunOutcome::Resumed, SECOND, &runtime, &report)
}

pub(super) fn replay(rows: &[Row]) -> Check {
    let dir = tempfile::tempdir()?;
    let service = IpcJournalService {
        journal: Arc::new(vb_storage::FjallJournal::open(dir.path(), None)?),
        queue: Arc::new(vb_storage::JournalWriterQueue::new(
            1024,
            64,
            vb_storage::StorageLimits::DEFAULT,
        )?),
    };
    seed(&service)?;
    let refused = service.journal.events_for_run_full(UNFIT)?;
    let waiting = service.journal.events_for_run_full(SECOND)?;
    serve(&service, rows)?;
    check_assert_eq!(service.journal.events_for_run_full(UNFIT)?, refused);
    check_assert_eq!(service.journal.events_for_run_full(SECOND)?, waiting);
    Ok(())
}
