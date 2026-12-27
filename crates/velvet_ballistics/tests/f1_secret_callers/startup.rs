use super::support::*;
use std::{num::NonZeroUsize, path::Path, sync::Arc};
use vb_core::{CompiledNodeKind, CompiledWorkflow, RunId};
use vb_runtime::{journal::StorageRuntimeJournal, runtime::Runtime, shard::ShardConfig};

fn pending(db: &Path, workflow: &CompiledWorkflow, run: RunId) -> TestResult {
    let journal = Arc::new(vb_storage::FjallJournal::open(db, None)?);
    vb_storage::submit_artifact_with_contracts(
        &journal,
        workflow,
        vb_core::RuntimePolicy::Strict,
        &[],
    )?;
    let mut runtime = Runtime::new(
        NonZeroUsize::MIN,
        ShardConfig::default(),
        StorageRuntimeJournal::shared_strict(journal.clone()),
    )?;
    runtime.set_available_secret_names(Box::new([KEY_A.into(), KEY_B.into()]));
    runtime.submit_compiled(run, workflow.clone())?;
    runtime.tick_all()?;
    let step = workflow
        .to_parts()
        .nodes
        .iter()
        .find(|node| matches!(node.kind, CompiledNodeKind::Ask { .. }))
        .ok_or("ask")?
        .id;
    let ticket = runtime
        .lookup_pending_ask_ticket(run, step)
        .ok_or("pending Ask ticket")?;
    let (resume_step, answer_slot) = workflow
        .to_parts()
        .nodes
        .iter()
        .find_map(|node| match node.kind {
            CompiledNodeKind::AskResume { answer } => Some((node.id, answer)),
            _ => None,
        })
        .ok_or("AskResume")?;
    check_assert_eq!(
        (
            ticket.run(),
            ticket.ask_step(),
            ticket.resume_step(),
            ticket.answer_slot()
        ),
        (run, step, resume_step, answer_slot)
    );
    journal.put_run_header(&vb_storage::RunHeaderRecord {
        run,
        workflow_id: vb_core::WorkflowId::new(0),
        compiled_digest: workflow.digest(),
        status: 0,
        accepted_at_ms: 123,
    })?;
    Ok(())
}

#[test]
fn actual_startup_checks_present_names_and_retains_them_for_dynamic_workflow() -> TestResult {
    let _guard = crate::journal_guard::acquire()?;
    let directory = tempfile::tempdir()?;
    let first = workflow(KEY_A, true)?;
    let second = workflow(KEY_B, true)?;
    check_assert_ne!(first.digest(), second.digest());
    let run = RunId::new(85);
    pending(directory.path(), &first, run)?;
    pending(directory.path(), &second, RunId::new(86))?;
    let before = journal_events(directory.path(), run)?;
    let before_second = journal_events(directory.path(), RunId::new(86))?;
    let (server, mut stream) = Server::start(directory.path(), &[KEY_A, KEY_B])?;
    check_assert_eq!(
        submit(&mut stream, &first, RunId::new(95), true)?,
        vb_ipc::server::IpcResponse::AcceptedRun { run_id: 95 }
    );
    answer(&mut stream, &first, run, 85)?;
    answer(&mut stream, &second, RunId::new(86), 86)?;
    answer(&mut stream, &first, RunId::new(95), 95)?;
    server.stop()?;
    let after = journal_events(directory.path(), run)?;
    check_assert_eq!(after.get(..before.len()), Some(before.as_slice()));
    let after_second = journal_events(directory.path(), RunId::new(86))?;
    check_assert_eq!(
        after_second.get(..before_second.len()),
        Some(before_second.as_slice())
    );
    for run in [85, 86, 95] {
        let events = journal_events(directory.path(), RunId::new(run))?;
        assert_answer_result(&events, i64::try_from(run)?)?;
        check_assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, vb_storage::JournalEvent::RunFinished { .. }))
                .count(),
            1
        );
        check_assert_eq!(
            events
                .iter()
                .filter(|event| matches!(event, vb_storage::JournalEvent::RunFailedEvent { .. }))
                .count(),
            0
        );
    }
    assert_artifact(directory.path(), &first)?;
    assert_artifact(directory.path(), &second)?;
    Ok(())
}

#[test]
fn actual_startup_skips_completed_secret_run_without_secret_name() -> TestResult {
    let _guard = crate::journal_guard::acquire()?;
    let directory = tempfile::tempdir()?;
    let workflow = workflow(KEY_A, true)?;
    let run = RunId::new(88);
    store(directory.path(), &[&workflow])?;
    let (first, mut stream) = Server::start(directory.path(), &[KEY_A])?;
    check_assert_eq!(
        submit(&mut stream, &workflow, run, false)?,
        vb_ipc::server::IpcResponse::AcceptedRun { run_id: run.get() }
    );
    answer(&mut stream, &workflow, run, 88)?;
    first.stop()?;
    let before = journal_events(directory.path(), run)?;
    assert_answer_result(&before, 88)?;
    check_condition!(matches!(
        before.last(),
        Some(vb_storage::JournalEvent::RunFinished { .. })
    ));
    let (reopened, mut stream) = Server::start(directory.path(), &[])?;
    check_assert_eq!(
        request(
            &mut stream,
            vb_ipc::IpcCommand::Health,
            vb_ipc::IpcPayload::Health
        )?,
        vb_ipc::server::IpcResponse::Healthy
    );
    reopened.stop()?;
    check_assert_eq!(journal_events(directory.path(), run)?, before);
    Ok(())
}

/// A run whose secret is missing waits, untouched, until a start that has the secret.
/// It does not keep the server from serving.
#[test]
fn actual_startup_sets_a_run_without_its_secret_aside_until_the_name_is_there() -> TestResult {
    let _guard = crate::journal_guard::acquire()?;
    let directory = tempfile::tempdir()?;
    let workflow = workflow(KEY_A, true)?;
    let run = RunId::new(87);
    pending(directory.path(), &workflow, run)?;
    let before = journal_events(directory.path(), run)?;
    let (without, mut stream) = Server::start(directory.path(), &[])?;
    check_assert_eq!(
        request(
            &mut stream,
            vb_ipc::IpcCommand::Health,
            vb_ipc::IpcPayload::Health
        )?,
        vb_ipc::server::IpcResponse::Healthy
    );
    without.stop_after_warning("run 87 was not resumed and stays as it is in the journal: SECRET_UNAVAILABLE: secret requirement unavailable\n")?;
    check_assert_eq!(journal_events(directory.path(), run)?, before);

    let (with, mut stream) = Server::start(directory.path(), &[KEY_A])?;
    answer(&mut stream, &workflow, run, 87)?;
    with.stop()?;
    let after = journal_events(directory.path(), run)?;
    check_assert_eq!(after.get(..before.len()), Some(before.as_slice()));
    assert_answer_result(&after, 87)
}
