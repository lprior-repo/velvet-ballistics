//! Capture the actual server diagnostics without redirecting the parent test process.
use super::*;
use vb_runtime::runtime::Runtime;
use vb_storage::EventSeq;

const FIRST: RunId = RunId::new(814201);
const SECOND: RunId = RunId::new(814202);
const MARKER: &str = "private-checkpoint-payload-4eb91c";
const CHILD: &str = "VB_TEST_WAITING_CHECKPOINT_RETRY_MODE";

#[test]
fn waiting_checkpoint_retry_preserves_policy_and_reports_once() -> TestResult {
    if let Ok(mode) = std::env::var(CHILD) {
        return exercise_retry(&mode);
    }
    let (_, module) = module_path!()
        .split_once("::")
        .ok_or("missing test module")?;
    let test = format!("{module}::waiting_checkpoint_retry_preserves_policy_and_reports_once");
    for mode in ["shadow", "on"] {
        let output = std::process::Command::new(std::env::current_exe()?)
            .args(["--exact", &test, "--nocapture"])
            .env(CHILD, mode)
            .output()?;
        check_condition!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout)?;
        check_condition!(stdout.contains("1 passed"));
        for sensitive in [MARKER, "814201", "814202"] {
            check_condition!(!stdout.contains(sensitive));
        }
        check_diagnostics(mode, &String::from_utf8(output.stderr)?)?;
    }
    Ok(())
}

fn check_diagnostics(mode: &str, stderr: &str) -> TestResult {
    let matched = u8::from(mode == "shadow");
    let resumed = format!(
        "checkpoint startup: attempts=1 selected=1 shadow_matches={matched} shadow_mismatches=0"
    );
    for sensitive in [MARKER, "814201", "814202"] {
        check_condition!(!stderr.contains(sensitive));
    }
    let lines: Vec<_> = stderr.lines().collect();
    check_assert_eq!(
        lines,
        [
            "checkpoint startup: attempts=1 selected=0 shadow_matches=0 shadow_mismatches=0",
            "checkpoint rejected: reason=Missing count=1",
            resumed.as_str(),
            "checkpoint rejected: reason=Image.Foreign count=1",
        ]
    );
    Ok(())
}

fn seed(service: &IpcJournalService) -> TestResult<Runtime> {
    seed_startup_run(service, FIRST, true)?;
    seed_startup_run(service, SECOND, true)?;
    let journal =
        vb_runtime::journal::RuntimeJournalConfig::new(vb_storage::DurabilityProfile::Journaled)
            .shared_journal(Arc::clone(&service.journal), Arc::clone(&service.queue))?;
    let config = vb_runtime::shard::ShardConfig {
        policy: RuntimePolicy::Strict,
        max_active_runs: 1,
        ..vb_runtime::shard::ShardConfig::default()
    };
    let runtime = Runtime::new(NonZeroUsize::MIN, config, journal)?;
    let rows = service.journal.events_for_run_full(SECOND)?;
    let image = runtime
        .image_of_rows(SECOND, &rows)?
        .ok_or("expected a pending action pause")?;
    let cut = image.covers().last;
    service
        .journal
        .put_checkpoint(SECOND, cut, &image.store()?)?;
    let newer = EventSeq::new(cut.get().checked_add(1).ok_or("sequence overflow")?);
    service
        .journal
        .put_checkpoint(SECOND, newer, MARKER.as_bytes())?;
    Ok(runtime)
}

fn exercise_retry(mode: &str) -> TestResult {
    let dir = tempfile::tempdir()?;
    let service = startup_service(dir.path())?;
    let mut runtime = seed(&service)?;
    let before = service.journal.events_for_run_full(SECOND)?;
    let stored = startup::find_stored_runs(&service.journal, STARTUP_HEADER_SCAN_LIMIT)?;
    let config = crate::checkpoint_config::CheckpointConfig::parse(None, None, Some(mode))?;
    let mut report = startup::recover_configured(&service, &mut runtime, stored, config)?;
    let reporter = IpcReporter::new()?;
    report_startup(&mut report, &reporter);
    let mut resolver = StorageWorkflowResolver {
        journal: Arc::clone(&service.journal),
        available_names: std::mem::take(&mut report.available_names),
    };
    service.serve_waiting(&mut runtime, &mut resolver, &mut report, &reporter)?;
    check_assert_eq!(report.waiting.first(), Some(SECOND));
    check_assert_eq!(runtime.waiting_count(), 1);
    check_condition!(runtime.lookup_pending_action_ticket(FIRST, 0).is_some());
    check_condition!(runtime.lookup_pending_action_ticket(SECOND, 0).is_none());
    runtime.cancel_run(FIRST)?;
    runtime.tick_all()?;
    service.serve_waiting(&mut runtime, &mut resolver, &mut report, &reporter)?;
    service.serve_waiting(&mut runtime, &mut resolver, &mut report, &reporter)?;
    check_assert_eq!(runtime.waiting_count(), 0);
    check_assert_eq!(report.waiting.len(), 0);
    check_condition!(runtime.lookup_pending_action_ticket(SECOND, 0).is_some());
    check_assert_eq!(service.journal.events_for_run_full(SECOND)?, before);
    Ok(())
}
