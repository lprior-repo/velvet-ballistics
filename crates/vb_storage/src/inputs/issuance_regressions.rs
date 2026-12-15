use super::*;
use crate::inputs::submission_tests::{assert_empty, submission};
use crate::test_checks::require;
use vb_core::RunId;
use vb_core::RuntimePolicy;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn counter(journal: &FjallJournal) -> Result<Option<Vec<u8>>, JournalError> {
    Ok(journal
        .artifact_acceptance
        .get(b"last_issued")?
        .map(|v| v.to_vec()))
}

#[track_caller]
fn assert_unissued(prepared: &RunSubmission) {
    assert_eq!(prepared.artifact.accepted_at_seq.get(), 0);
}

fn assert_issued(
    prepared: &RunSubmission,
    artifact: &AcceptedArtifact,
    retained: &RunInputsRecord,
    header: &RunHeaderRecord,
) {
    assert_eq!(artifact.accepted_at_seq.get(), 1);
    assert_eq!(artifact.digest, artifact.verification.digest);
    assert_eq!(artifact.digest, retained.artifact_digest());
    assert_ne!(
        artifact.digest, prepared.artifact.digest,
        "issuance did not rebind artifact digest"
    );
    assert_eq!(header.compiled_digest, prepared.header.compiled_digest);
    assert_eq!(header.run, retained.run());
}

fn assert_admission_order(events: &[JournalEvent], admission: &JournalEvent) {
    assert_eq!(
        events.first().map(JournalEvent::seq),
        Some(EventSeq::new(0))
    );
    assert_eq!(admission.seq(), EventSeq::new(1));
}

#[track_caller]
fn assert_counter(bytes: Option<&[u8]>, expected: Option<&[u8]>, policy: RuntimePolicy) {
    assert_eq!(bytes, expected, "last issued sequence for {policy:?}");
}

fn assert_malformed_counter(prefix: u8, expected_len: usize, actual_len: usize, len: usize) {
    assert_eq!(prefix, 0);
    assert_eq!(expected_len, 8);
    assert_eq!(actual_len, len);
}

#[test]
fn atomic_submission_issues_sequence_and_rebinds_all_policies() -> TestResult {
    for policy in [
        RuntimePolicy::Relaxed,
        RuntimePolicy::Journaled,
        RuntimePolicy::Strict,
    ] {
        let directory = tempfile::tempdir()?;
        let journal = FjallJournal::open(directory.path(), None)?;
        let prepared = submission(policy, 73)?;
        assert_unissued(&prepared);
        journal.commit_run_submission(&prepared, policy)?;
        let retained = journal.run_inputs(RunId::new(7))?.ok_or("inputs")?;
        let record = journal
            .compiled_ir(retained.artifact_digest())?
            .ok_or("artifact")?;
        let artifact: crate::AcceptedArtifact = postcard::from_bytes(&record.ir)?;
        let header = journal.run_header(retained.run())?.ok_or("header")?;
        assert_issued(&prepared, &artifact, &retained, &header);
        assert_counter(
            counter(&journal)?.as_deref(),
            Some(&1u64.to_be_bytes()),
            policy,
        );
        crate::admission::verify_accepted_artifact_for_policy(&artifact, policy)?;
        let events = journal.events_for_run(retained.run())?;
        if policy == RuntimePolicy::Relaxed {
            require(events.is_empty(), "relaxed policy persisted events")?;
        } else {
            require(
                matches!(
                    events.first(),
                    Some(crate::JournalEvent::RunAccepted { .. })
                ),
                "missing acceptance at sequence zero",
            )?;
            let admission = events.get(1).ok_or("admission")?;
            assert_admission_order(&events, admission);
            retained.validate_admission(admission)?;
        }
        assert_unissued(&prepared);
    }
    Ok(())
}

#[test]
fn atomic_submission_precommit_refusals_preserve_counter_and_records() -> TestResult {
    for policy in [
        RuntimePolicy::Relaxed,
        RuntimePolicy::Journaled,
        RuntimePolicy::Strict,
    ] {
        for bytes in [vec![0; 7], vec![0; 9], u64::MAX.to_be_bytes().to_vec()] {
            let directory = tempfile::tempdir()?;
            let journal = FjallJournal::open(directory.path(), None)?;
            journal.artifact_acceptance.insert(b"last_issued", &bytes)?;
            let prepared = submission(policy, 73)?;
            let Err(error) = journal.commit_run_submission(&prepared, policy) else {
                return Err("invalid counter accepted".into());
            };
            match bytes.len() {
                8 => require(
                    matches!(error, JournalError::SequenceOverflow),
                    "expected sequence overflow",
                )?,
                len => {
                    let JournalError::MalformedKeyspaceRow {
                        prefix,
                        expected_len,
                        actual_len,
                    } = error
                    else {
                        return Err(format!("expected malformed counter row, got {error:?}").into());
                    };
                    assert_malformed_counter(prefix, expected_len, actual_len, len);
                }
            }
            assert_counter(counter(&journal)?.as_deref(), Some(&bytes), policy);
            assert_empty(&journal)?;
        }
        let directory = tempfile::tempdir()?;
        let journal = FjallJournal::open(directory.path(), None)?;
        let prepared = submission(policy, 73)?;
        journal.fail_next_batch_commit_for_test();
        require(
            matches!(
                journal.commit_run_submission(&prepared, policy),
                Err(JournalError::Fjall(_))
            ),
            "expected JournalError::Fjall",
        )?;
        assert_counter(counter(&journal)?.as_deref(), None, policy);
        assert_empty(&journal)?;
        journal.commit_run_submission(&prepared, policy)?;
        assert_counter(
            counter(&journal)?.as_deref(),
            Some(&1u64.to_be_bytes()),
            policy,
        );
        require(
            matches!(
                journal.commit_run_submission(&prepared, policy),
                Err(JournalError::RunAlreadyExists)
            ),
            "expected JournalError::RunAlreadyExists",
        )?;
        assert_counter(
            counter(&journal)?.as_deref(),
            Some(&1u64.to_be_bytes()),
            policy,
        );
    }
    Ok(())
}
