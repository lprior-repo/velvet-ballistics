use super::*;
use crate::inputs::submission_tests::{assert_empty, submission};
use crate::test_checks::{compare, require};
use vb_core::RunId;
use vb_core::RuntimePolicy;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn counter(journal: &FjallJournal) -> Result<Option<Vec<u8>>, JournalError> {
    Ok(journal
        .artifact_acceptance
        .get(b"last_issued")?
        .map(|v| v.to_vec()))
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
        compare(prepared.artifact.accepted_at_seq.get(), 0)?;
        journal.commit_run_submission(&prepared, policy)?;
        let retained = journal.run_inputs(RunId::new(7))?.ok_or("inputs")?;
        let record = journal
            .compiled_ir(retained.artifact_digest())?
            .ok_or("artifact")?;
        let artifact: crate::AcceptedArtifact = postcard::from_bytes(&record.ir)?;
        compare(artifact.accepted_at_seq.get(), 1)?;
        compare(counter(&journal)?, Some(1u64.to_be_bytes().to_vec()))?;
        compare(artifact.digest, artifact.verification.digest)?;
        compare(artifact.digest, retained.artifact_digest())?;
        require(
            artifact.digest != prepared.artifact.digest,
            "issuance did not rebind artifact digest",
        )?;
        compare(
            journal
                .run_header(retained.run())?
                .ok_or("header")?
                .compiled_digest,
            prepared.header.compiled_digest,
        )?;
        crate::admission::verify_accepted_artifact_for_policy(&artifact, policy)?;
        let events = journal.events_for_run(retained.run())?;
        if policy == RuntimePolicy::Relaxed {
            require(events.is_empty(), "relaxed policy persisted events")?;
        } else {
            require(
                matches!(events.first(), Some(crate::JournalEvent::RunAccepted { seq, .. }) if seq.get() == 0),
                "missing acceptance at sequence zero",
            )?;
            let admission = events.get(1).ok_or("admission")?;
            compare(admission.seq().get(), 1)?;
            retained.validate_admission(admission)?;
        }
        compare(prepared.artifact.accepted_at_seq.get(), 0)?;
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
                len => require(
                    matches!(error, JournalError::MalformedKeyspaceRow { prefix: 0, expected_len: 8, actual_len } if actual_len == len),
                    "expected malformed counter row",
                )?,
            }
            compare(counter(&journal)?, Some(bytes))?;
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
        compare(counter(&journal)?, None)?;
        assert_empty(&journal)?;
        journal.commit_run_submission(&prepared, policy)?;
        compare(counter(&journal)?, Some(1u64.to_be_bytes().to_vec()))?;
        require(
            matches!(
                journal.commit_run_submission(&prepared, policy),
                Err(JournalError::RunAlreadyExists)
            ),
            "expected JournalError::RunAlreadyExists",
        )?;
        compare(counter(&journal)?, Some(1u64.to_be_bytes().to_vec()))?;
    }
    Ok(())
}
