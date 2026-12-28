#![forbid(unsafe_code)]
#[cfg(test)]
mod cases {
    use crate::{CompiledIrRecord, FjallJournal};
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
}
