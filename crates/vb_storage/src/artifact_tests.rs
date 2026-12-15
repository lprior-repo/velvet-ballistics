#![forbid(unsafe_code)]
#[cfg(test)]
mod cases {
    use crate::{CompiledIrRecord, DIGEST_BYTES, FjallJournal, JournalError};
    use vb_core::WorkflowDigest;

    fn temp_journal() -> crate::test_assertions::TestResult<(tempfile::TempDir, FjallJournal)> {
        let temp = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp.path(), None)?;
        Ok((temp, journal))
    }

    fn put_test_artifact(
        journal: &FjallJournal,
        ir: &[u8],
    ) -> crate::test_assertions::TestResult<WorkflowDigest> {
        let digest = WorkflowDigest::from_bytes(blake3::hash(ir).into());
        let record = CompiledIrRecord {
            digest,
            ir: ir.to_vec(),
        };
        journal.put_compiled_ir(&record)?;
        Ok(digest)
    }

    #[test]
    fn list_artifacts_returns_empty_for_empty_journal() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let artifacts = journal.list_artifacts()?;
        check_condition!(
            artifacts.is_empty(),
            "should return empty list for empty journal"
        );
        Ok(())
    }

    #[test]
    fn list_artifacts_returns_all_stored_digests() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let d1 = put_test_artifact(&journal, b"test-artifact-ir-bytes-1")?;
        let d2 = put_test_artifact(&journal, b"test-artifact-ir-bytes-2")?;
        let d3 = put_test_artifact(&journal, b"test-artifact-ir-bytes-3")?;

        let artifacts = journal.list_artifacts()?;
        check_assert_eq!(artifacts.len(), 3, "should list 3 artifacts");
        check_condition!(artifacts.contains(&d1));
        check_condition!(artifacts.contains(&d2));
        check_condition!(artifacts.contains(&d3));
        Ok(())
    }

    #[test]
    fn artifact_exists_returns_true_for_stored_digest() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let digest = put_test_artifact(&journal, b"test-artifact-exists")?;

        let exists = journal.artifact_exists(digest)?;
        check_condition!(exists, "artifact should exist after put");
        Ok(())
    }

    #[test]
    fn artifact_exists_returns_false_for_missing_digest() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let missing = WorkflowDigest::from_bytes([0xFF; DIGEST_BYTES]);
        let exists = journal.artifact_exists(missing)?;
        check_condition!(!exists, "artifact should not exist for unknown digest");
        Ok(())
    }

    #[test]
    fn remove_artifact_deletes_existing_artifact() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let digest = put_test_artifact(&journal, b"test-artifact-remove")?;

        check_condition!(journal.artifact_exists(digest)?);
        journal.remove_artifact(digest)?;
        check_condition!(
            !journal.artifact_exists(digest)?,
            "artifact should not exist after removal"
        );
        Ok(())
    }

    #[test]
    fn remove_artifact_returns_error_for_missing_digest() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let missing = WorkflowDigest::from_bytes([0xEE; DIGEST_BYTES]);
        let result = journal.remove_artifact(missing);
        check_condition!(
            matches!(result, Err(JournalError::ArtifactNotFound { digest }) if digest == missing),
            "must return ArtifactNotFound for missing digest, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn list_artifacts_reflects_removal() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let d1 = put_test_artifact(&journal, b"test-artifact-list-remove-1")?;
        let d2 = put_test_artifact(&journal, b"test-artifact-list-remove-2")?;

        journal.remove_artifact(d1)?;

        let artifacts = journal.list_artifacts()?;
        check_assert_eq!(artifacts.len(), 1);
        check_condition!(artifacts.contains(&d2));
        check_condition!(!artifacts.contains(&d1));
        Ok(())
    }

    #[test]
    fn artifact_exists_idempotent_after_removal() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let digest = put_test_artifact(&journal, b"test-artifact-idempotent-remove")?;
        journal.remove_artifact(digest)?;

        let result = journal.remove_artifact(digest);
        check_condition!(
            matches!(result, Err(JournalError::ArtifactNotFound { .. })),
            "second remove should return ArtifactNotFound, got {:?}",
            result
        );
        Ok(())
    }
}
