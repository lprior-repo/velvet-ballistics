//! A run whose history is nearly as long as one start reads, cut off by crashes.

use super::*;
use vb_storage::{EventSeq, JournalEvent, MAX_RUN_EVENTS};

const ENDLESS: &str = r#"version: velvet-ballistics/v1
name: endless
when:
  manual: {}
steps:
  - id: a
    set: {output: x, value: "1"}
  - id: r
    repeat: {max_attempts: 65535, steps: [{id: b, set: {output: "y1", value: "2"}}]}
  - id: done
    finish: {result: x}
"#;

/// Rows of the run: its history has no hole, so a binary search finds the end.
fn held_rows(service: &IpcJournalService, run: RunId) -> TestResult<u64> {
    let (mut kept, mut missing) = (0_u64, MAX_RUN_EVENTS.saturating_add(1));
    while kept < missing {
        let middle = kept.midpoint(missing);
        match service
            .journal
            .get_event_bytes(run, EventSeq::new(middle))?
        {
            Some(_) => kept = middle.saturating_add(1),
            None => missing = middle,
        }
    }
    Ok(kept)
}

/// The same store served by a new process: its journal queue is empty.
fn restarted(service: &IpcJournalService) -> TestResult<IpcJournalService> {
    Ok(IpcJournalService {
        journal: Arc::clone(&service.journal),
        queue: Arc::new(vb_storage::JournalWriterQueue::new(
            1024,
            64,
            vb_storage::StorageLimits::DEFAULT,
        )?),
    })
}

/// The run has no more room for a drive when the server dies. The first start must end it
/// and serve the other run; a start that drives it first writes past the limit, and then
/// no later start gets by.
#[test]
fn a_run_near_the_row_limit_never_stops_a_start() -> TestResult {
    let dir = tempfile::tempdir()?;
    let (long, other) = (RunId::new(5), RunId::new(6));
    let service = startup_service(dir.path())?;
    let workflow =
        vb_compile::compile_workflow(ENDLESS.as_bytes()).map_err(|error| format!("{error:?}"))?;
    let digest = workflow.digest();
    vb_storage::submit_artifact_with_contracts(
        &service.journal,
        &workflow,
        RuntimePolicy::Strict,
        &[],
    )?;
    let mut runtime = startup_runtime(&service)?;
    runtime.submit_direct_with_inputs_grants_and_contracts(
        long,
        workflow,
        Box::from([]),
        CapabilitySet::empty(),
        Box::from([]),
    )?;
    // Submission is queued. An existing discovery header would reserve the ID
    // before the shard has a chance to admit the run.
    check_condition!(runtime.tick_all()?);
    service.flush_startup_journal()?;
    service
        .journal
        .put_run_header(&startup_header(long, digest))?;
    let nearly = MAX_RUN_EVENTS.saturating_sub(1_043);
    let mut held = held_rows(&service, long)?;
    check_condition!(held > 0);
    while held < nearly {
        runtime.tick_all()?;
        service.flush_startup_journal()?;
        held = held_rows(&service, long)?;
    }
    drop(runtime);
    let ticket = seed_startup_run(&restarted(&service)?, other, true)?;
    for start in 0..3 {
        let service = restarted(&service)?;
        let mut runtime = startup_runtime(&service)?;
        let report = recover_startup(&service, &mut runtime, STARTUP_HEADER_SCAN_LIMIT)?;
        check_assert_eq!(report.set_aside.len(), 0);
        check_assert_eq!(runtime.lookup_pending_action_ticket(other, 0), ticket);
        if start == 0 {
            let payload = postcard::to_allocvec(&vb_ipc::IpcPayload::InspectRun { run_id: long })?;
            let response = vb_ipc::server::handlers::handle_inspect_run(&payload, &mut runtime);
            check_assert_eq!(
                response,
                vb_ipc::server::IpcResponse::RuntimeError {
                    message: "history full: cannot redrive, use retry --from-start".into(),
                }
            );
        }
        service.flush_startup_journal()?;
    }
    let rows = service.journal.events_for_run_full(long)?;
    let ends = rows
        .iter()
        .filter(|row| matches!(row, JournalEvent::RunFailedEvent { .. }))
        .count();
    check_assert_eq!(ends, 1);
    Ok(())
}
