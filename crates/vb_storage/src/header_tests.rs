#![forbid(unsafe_code)]
#[cfg(test)]
mod cases {
    use crate::{DIGEST_BYTES, FjallJournal, RunHeaderRecord};
    use vb_core::{RunId, WorkflowDigest, WorkflowId};

    fn temp_journal() -> crate::test_assertions::TestResult<(tempfile::TempDir, FjallJournal)> {
        let temp = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp.path(), None)?;
        Ok((temp, journal))
    }

    fn make_header(run: RunId) -> RunHeaderRecord {
        RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(1),
            compiled_digest: WorkflowDigest::from_bytes([0xAB; DIGEST_BYTES]),
            status: 1,
            accepted_at_ms: 1000,
        }
    }

    #[test]
    fn put_run_header_stores_and_retrieves_by_run_id() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(100);
        let header = make_header(run);

        journal.put_run_header(&header)?;

        let loaded = journal.run_header(run)?;
        let found = loaded.ok_or("header should exist")?;
        check_assert_eq!(found.run, run);
        check_assert_eq!(found.workflow_id, header.workflow_id);
        check_assert_eq!(found.compiled_digest, header.compiled_digest);
        check_assert_eq!(found.status, header.status);
        Ok(())
    }

    #[test]
    fn run_header_returns_none_for_missing_run() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let missing = RunId::new(9999);
        let result = journal.run_header(missing)?;
        check_condition!(
            result.is_none(),
            "should return None for missing run header"
        );
        Ok(())
    }

    #[test]
    fn run_headers_returns_all_stored_headers() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        for i in 1u64..=5 {
            let run = RunId::new(i);
            let header = RunHeaderRecord {
                run,
                workflow_id: WorkflowId::new(1),
                compiled_digest: WorkflowDigest::from_bytes([0; DIGEST_BYTES]),
                status: 1,
                accepted_at_ms: i * 100,
            };
            journal.put_run_header(&header)?;
        }

        let all = journal.run_headers()?;
        check_assert_eq!(all.len(), 5, "should have 5 run headers");
        check_condition!(all.iter().any(|h| h.run == RunId::new(1)));
        check_condition!(all.iter().any(|h| h.run == RunId::new(5)));
        Ok(())
    }

    #[test]
    fn run_headers_returns_empty_for_empty_journal() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let all = journal.run_headers()?;
        check_condition!(all.is_empty(), "should return empty vec for empty journal");
        Ok(())
    }

    #[test]
    fn put_run_header_updates_existing_run_header() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(200);

        let h1 = RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(2),
            compiled_digest: WorkflowDigest::from_bytes([0x11; DIGEST_BYTES]),
            status: 0,
            accepted_at_ms: 100,
        };
        journal.put_run_header(&h1)?;

        let h2 = RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(2),
            compiled_digest: WorkflowDigest::from_bytes([0x22; DIGEST_BYTES]),
            status: 1,
            accepted_at_ms: 200,
        };
        journal.put_run_header(&h2)?;

        let loaded = journal.run_header(run)?;
        let found = loaded.ok_or("header should exist after update")?;
        check_assert_eq!(found.status, 1, "status should reflect the update");
        check_assert_eq!(found.accepted_at_ms, 200);
        Ok(())
    }

    #[test]
    fn put_run_header_with_extreme_values() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(u64::MAX);
        let header = RunHeaderRecord {
            run,
            workflow_id: WorkflowId::new(u32::MAX),
            compiled_digest: WorkflowDigest::from_bytes([0xFF; DIGEST_BYTES]),
            status: 255,
            accepted_at_ms: u64::MAX,
        };
        journal.put_run_header(&header)?;

        let loaded = journal.run_header(run)?;
        let found = loaded.ok_or("header should exist")?;
        check_assert_eq!(found.run, run);
        check_assert_eq!(found.status, 255);
        check_assert_eq!(found.accepted_at_ms, u64::MAX);
        Ok(())
    }

    #[test]
    fn put_run_header_convenience_wrapper_works() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(300);
        let header = make_header(run);
        crate::put_run_header(&journal, &header)?;

        let loaded = journal.run_header(run)?.ok_or("should exist")?;
        check_assert_eq!(loaded.run, run);
        Ok(())
    }
}
