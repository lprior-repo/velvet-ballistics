use super::{RUN, TestResult, crashed_after_resume, rows, runtime};
use std::{path::Path, sync::Arc};
use vb_runtime::{RuntimeError, journal::StorageRuntimeJournal};
use vb_storage::{EventSeq, FjallJournal, JournalError, JournalEvent};
use velvet_ballistics_workspace_tests::{ensure, try_assert_eq};

#[derive(Clone, Copy)]
enum Damage {
    Missing,
    Payload,
    OutOfOrder,
}

#[test]
fn missing_issued_completion_refuses_resume_without_mutation() -> TestResult {
    refuses(Damage::Missing)
}

#[test]
fn tampered_issued_completion_refuses_resume_without_mutation() -> TestResult {
    refuses(Damage::Payload)
}

#[test]
fn out_of_order_issued_completion_and_resume_refuse_without_mutation() -> TestResult {
    refuses(Damage::OutOfOrder)
}

#[test]
fn admission_metadata_ignores_foreign_run_compatibility_evidence() -> TestResult {
    admission_compatibility_ignores(true)
}

#[test]
fn admission_metadata_ignores_non_ir_compatibility_evidence() -> TestResult {
    admission_compatibility_ignores(false)
}

fn admission_compatibility_ignores(foreign_run: bool) -> TestResult {
    let directory = tempfile::tempdir()?;
    let (journal, live) = crashed_after_resume(directory.path())?;
    let original = journal.events_for_run_full(RUN)?;
    let expected = vb_runtime::recovery::hydrate_run_admission_from_events(&original)
        .ok_or("issued admission missing")?;
    ensure!(expected.ir_compat_decision().is_some())?;
    let mut changed = original.clone();
    let event = changed
        .iter_mut()
        .find(|event| matches!(event, JournalEvent::CompatibilityDecisionEvent { .. }))
        .ok_or("issued compatibility record missing")?;
    if let JournalEvent::CompatibilityDecisionEvent { run, decision, .. } = event {
        if foreign_run {
            *run = vb_core::RunId::new(47242);
        } else {
            decision.boundary = vb_storage::compat::CompatBoundary::ActionAbi;
        }
    }
    let actual = vb_runtime::recovery::hydrate_run_admission_from_events(&changed)
        .ok_or("original bound admission must remain available")?;
    try_assert_eq!(actual.ir_compat_decision(), None)?;
    try_assert_eq!(actual.artifact_digest(), expected.artifact_digest())?;
    try_assert_eq!(actual.run_id(), expected.run_id())?;
    try_assert_eq!(actual.budget(), expected.budget())?;
    try_assert_eq!(journal.events_for_run_full(RUN)?, original)?;
    drop(live);
    drop(journal);
    Ok(())
}

fn corrupt(
    path: &Path,
    damage: Damage,
    completion: EventSeq,
    resumed: EventSeq,
) -> TestResult<JournalError> {
    let database = fjall::Database::builder(path).open()?;
    let events = database.keyspace("run_event", fjall::KeyspaceCreateOptions::default)?;
    let completed_key = vb_storage::keys::run_event_key(RUN, completion)?;
    let resumed_key = vb_storage::keys::run_event_key(RUN, resumed)?;
    let expected = match damage {
        Damage::Missing => {
            events.remove(completed_key)?;
            JournalError::SequenceGap {
                expected: completion,
                actual: resumed,
            }
        }
        Damage::Payload => {
            let mut bytes = events
                .get(completed_key)?
                .ok_or("issued completion bytes absent")?
                .to_vec();
            let last = bytes.last_mut().ok_or("issued completion bytes empty")?;
            *last ^= 1;
            events.insert(completed_key, bytes)?;
            JournalError::PayloadDigestMismatch
        }
        Damage::OutOfOrder => {
            let completed_bytes = events
                .get(completed_key)?
                .ok_or("issued completion bytes absent")?;
            let resumed_bytes = events
                .get(resumed_key)?
                .ok_or("issued resume bytes absent")?;
            events.insert(completed_key, resumed_bytes)?;
            events.insert(resumed_key, completed_bytes)?;
            JournalError::ReplayKeyMismatch {
                run: RUN,
                key_seq: completion.get(),
                payload_seq: resumed.get(),
            }
        }
    };
    database.persist(fjall::PersistMode::SyncAll)?;
    Ok(expected)
}

fn exact_storage_refusal(journal: &FjallJournal, expected: &JournalError) -> TestResult {
    let result = journal.events_for_run_full(RUN);
    let error = result.err().ok_or("damaged prefix unexpectedly replayed")?;
    match (&error, expected) {
        (JournalError::PayloadDigestMismatch, JournalError::PayloadDigestMismatch) => {}
        (
            JournalError::SequenceGap {
                expected: actual_expected,
                actual: actual_seq,
            },
            JournalError::SequenceGap { expected, actual },
        ) => try_assert_eq!((actual_expected, actual_seq), (expected, actual))?,
        (
            JournalError::ReplayKeyMismatch {
                run,
                key_seq,
                payload_seq,
            },
            JournalError::ReplayKeyMismatch {
                run: expected_run,
                key_seq: expected_key,
                payload_seq: expected_payload,
            },
        ) => {
            try_assert_eq!(
                (run, key_seq, payload_seq),
                (expected_run, expected_key, expected_payload)
            )?;
        }
        _ => {
            return Err(
                format!("unexpected storage refusal: {error:?}; expected {expected:?}").into(),
            );
        }
    }
    Ok(())
}

fn refuses(damage: Damage) -> TestResult {
    let directory = tempfile::tempdir()?;
    let (journal, live) = crashed_after_resume(directory.path())?;
    let prefix = journal.events_for_run_full(RUN)?;
    let completion = prefix
        .iter()
        .find(|event| matches!(event, JournalEvent::ActionCompletedEnvelope { .. }))
        .ok_or("issued completion absent")?
        .seq();
    let resumed = prefix
        .iter()
        .find(|event| matches!(event, JournalEvent::RunResumed { .. }))
        .ok_or("issued resume absent")?
        .seq();
    try_assert_eq!(completion.get().checked_add(1), Some(resumed.get()))?;
    let receipt = journal.run_inputs(RUN)?;
    drop(live);
    drop(journal);
    let expected = corrupt(directory.path(), damage, completion, resumed)?;
    let before = rows(directory.path())?;
    let journal = Arc::new(FjallJournal::open(directory.path(), None)?);
    exact_storage_refusal(&journal, &expected)?;
    let recovered = runtime(StorageRuntimeJournal::shared_strict(journal.clone()))?;
    let counters = recovered.counters_snapshot();
    let pending = recovered.pending_boundary_snapshot(8);
    let state = recovered.inspect_run_state(RUN).cloned();
    try_assert_eq!(state, Err(RuntimeError::RunNotFound))?;
    let expected_runtime = RuntimeError::Recovery {
        error: expected.to_string(),
    };
    let product_error = recovered
        .recover_product(RUN)
        .err()
        .ok_or("damaged prefix produced recovery product")?;
    try_assert_eq!(product_error, expected_runtime)?;
    try_assert_eq!(recovered.recover_and_resume(RUN), Err(expected_runtime))?;
    try_assert_eq!(recovered.inspect_run_state(RUN).cloned(), state)?;
    try_assert_eq!(recovered.counters_snapshot(), counters)?;
    try_assert_eq!(recovered.pending_boundary_snapshot(8), pending)?;
    try_assert_eq!(journal.run_inputs(RUN)?, receipt)?;
    exact_storage_refusal(&journal, &expected)?;
    drop(recovered);
    drop(journal);
    try_assert_eq!(rows(directory.path())?, before)?;
    Ok(())
}
