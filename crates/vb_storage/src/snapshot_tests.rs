#![forbid(unsafe_code)]
#[cfg(test)]
mod cases {
    use crate::{DIGEST_BYTES, EventSeq, FjallJournal, RunSnapshot};
    use vb_core::{RunId, WorkflowDigest};

    fn temp_journal() -> crate::test_assertions::TestResult<(tempfile::TempDir, FjallJournal)> {
        let temp = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp.path(), None)?;
        Ok((temp, journal))
    }

    fn make_snapshot(run: RunId, seq: u64, digest: WorkflowDigest) -> RunSnapshot {
        RunSnapshot {
            run,
            seq: EventSeq::new(seq),
            workflow: digest,
            slots: vec![0x01, 0x02, 0x03],
            taint: vec![0x00],
        }
    }

    #[test]
    fn put_snapshot_stores_and_retrieves_compact_snapshot() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(1);
        let digest = WorkflowDigest::from_bytes([0x11; DIGEST_BYTES]);
        let snapshot = make_snapshot(run, 5, digest);

        journal.put_snapshot(&snapshot)?;

        let loaded = journal
            .snapshot(run, EventSeq::new(5))?
            .ok_or("snapshot should exist")?;
        check_assert_eq!(loaded.run, run);
        check_assert_eq!(loaded.seq, EventSeq::new(5));
        check_assert_eq!(loaded.workflow, digest);
        check_assert_eq!(loaded.slots, vec![0x01, 0x02, 0x03]);
        check_assert_eq!(loaded.taint, vec![0x00]);
        Ok(())
    }

    #[test]
    fn snapshot_returns_none_for_missing_run() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let missing_run = RunId::new(999);
        let result = journal.snapshot(missing_run, EventSeq::new(0));
        let found = result?;
        check_condition!(found.is_none(), "should return None for missing snapshot");
        Ok(())
    }

    #[test]
    fn snapshot_returns_none_for_missing_sequence() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(2);
        let digest = WorkflowDigest::from_bytes([0x22; DIGEST_BYTES]);
        let snapshot = make_snapshot(run, 3, digest);
        journal.put_snapshot(&snapshot)?;

        let result = journal.snapshot(run, EventSeq::new(7));
        let found = result?;
        check_condition!(
            found.is_none(),
            "should return None for non-existent sequence"
        );
        Ok(())
    }

    #[test]
    fn multiple_snapshots_for_same_run_are_stored_independently()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(3);
        let d1 = WorkflowDigest::from_bytes([0x33; DIGEST_BYTES]);
        let d2 = WorkflowDigest::from_bytes([0x44; DIGEST_BYTES]);

        let s1 = RunSnapshot {
            run,
            seq: EventSeq::new(1),
            workflow: d1,
            slots: vec![1],
            taint: vec![],
        };
        let s2 = RunSnapshot {
            run,
            seq: EventSeq::new(3),
            workflow: d2,
            slots: vec![2],
            taint: vec![10],
        };

        journal.put_snapshot(&s1)?;
        journal.put_snapshot(&s2)?;

        let loaded1 = journal
            .snapshot(run, EventSeq::new(1))?
            .ok_or("s1 should exist")?;
        check_assert_eq!(loaded1.workflow, d1);
        check_assert_eq!(loaded1.slots, vec![1]);

        let loaded2 = journal
            .snapshot(run, EventSeq::new(3))?
            .ok_or("s2 should exist")?;
        check_assert_eq!(loaded2.workflow, d2);
        check_assert_eq!(loaded2.slots, vec![2]);
        Ok(())
    }

    #[test]
    fn write_snapshot_convenience_wrapper_works() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(4);
        let digest = WorkflowDigest::from_bytes([0x55; DIGEST_BYTES]);
        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(10),
            workflow: digest,
            slots: vec![0xAA],
            taint: vec![],
        };

        crate::write_snapshot(&journal, &snapshot)?;

        let loaded = journal
            .snapshot(run, EventSeq::new(10))?
            .ok_or("snapshot should exist")?;
        check_assert_eq!(loaded.slots, vec![0xAA]);
        Ok(())
    }

    #[test]
    fn snapshot_with_empty_slots_and_taint_is_stored_and_retrieved()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(5);
        let digest = WorkflowDigest::from_bytes([0x66; DIGEST_BYTES]);
        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::new(0),
            workflow: digest,
            slots: vec![],
            taint: vec![],
        };

        journal.put_snapshot(&snapshot)?;
        let loaded = journal
            .snapshot(run, EventSeq::new(0))?
            .ok_or("should exist")?;
        check_condition!(loaded.slots.is_empty());
        check_condition!(loaded.taint.is_empty());
        Ok(())
    }

    #[test]
    fn put_snapshot_rejects_event_seq_max_sentinel() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(6);
        let digest = WorkflowDigest::from_bytes([0x77; DIGEST_BYTES]);
        let snapshot = make_snapshot(run, u64::MAX, digest);

        let result = journal.put_snapshot(&snapshot);
        check_condition!(
            matches!(result, Err(crate::JournalError::SequenceOverflow)),
            "put_snapshot must reject EventSeq::MAX sentinel (SC-002), got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn snapshot_run_mismatch_still_stores_and_retrieves_correctly()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run_a = RunId::new(7);
        let run_b = RunId::new(8);
        let digest = WorkflowDigest::from_bytes([0x88; DIGEST_BYTES]);

        let sa = make_snapshot(run_a, 1, digest);
        let sb = make_snapshot(run_b, 1, digest);

        journal.put_snapshot(&sa)?;
        journal.put_snapshot(&sb)?;

        let la = journal
            .snapshot(run_a, EventSeq::new(1))?
            .ok_or("run_a should exist")?;
        let lb = journal
            .snapshot(run_b, EventSeq::new(1))?
            .ok_or("run_b should exist")?;
        check_assert_eq!(la.run, run_a);
        check_assert_eq!(lb.run, run_b);
        Ok(())
    }

    #[test]
    fn latest_durable_snapshot_seq_rejects_malformed_overlong_key()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(1);
        let digest = WorkflowDigest::from_bytes([0x33; DIGEST_BYTES]);
        let valid = make_snapshot(run, 5, digest);
        journal.put_snapshot(&valid)?;

        let mut overlong: Vec<u8> = vec![0x12, 0, 0, 0, 0, 0, 0, 0, 1];
        overlong.extend_from_slice(b"XYZ0");
        journal.run_snapshot.insert(overlong, vec![0u8; 8])?;

        let result = journal.latest_durable_snapshot_seq(run);
        match result {
            Err(crate::trimming::TrimError::IncompleteTrim { deleted_count: 0 }) => {}
            other => {
                return Err(format!(
                    "overlong key must yield IncompleteTrim {{ deleted_count: 0 }}, got {:?}",
                    other
                )
                .into());
            }
        }

        let loaded = journal
            .snapshot(run, EventSeq::new(5))?
            .ok_or("snapshot should exist")?;
        check_assert_eq!(loaded.seq, EventSeq::new(5));
        Ok(())
    }

    #[test]
    fn put_snapshot_persists_strictly() -> crate::test_assertions::TestResult {
        let temp = tempfile::tempdir()?;
        let run = RunId::new(42);
        let digest = WorkflowDigest::from_bytes([0x55; DIGEST_BYTES]);
        let snapshot = make_snapshot(run, 10, digest);

        {
            let journal = FjallJournal::open(temp.path(), None)?;
            journal.put_snapshot(&snapshot)?;
        }

        let reopened = FjallJournal::open(temp.path(), None)?;
        let loaded = reopened
            .snapshot(run, EventSeq::new(10))?
            .ok_or("snapshot must survive reopen")?;
        check_assert_eq!(loaded.run, run);
        check_assert_eq!(loaded.seq, EventSeq::new(10));
        check_assert_eq!(loaded.workflow, digest);
        check_assert_eq!(loaded.slots, vec![0x01, 0x02, 0x03]);
        Ok(())
    }

    fn forged_version_snapshot_value(
        run: RunId,
        seq: u64,
        digest: WorkflowDigest,
        version: u16,
    ) -> crate::test_assertions::TestResult<Vec<u8>> {
        use crate::constants::{MAGIC_SNAPSHOT, MAX_SNAPSHOT_BYTES};
        let snapshot = make_snapshot(run, seq, digest);
        let mut value = crate::codec::encode_record(
            MAGIC_SNAPSHOT,
            crate::RecordKind::Snapshot,
            seq,
            &snapshot,
            MAX_SNAPSHOT_BYTES,
        )?;
        let slot = value
            .get_mut(4..6)
            .ok_or("snapshot header must carry the version field")?;
        slot.copy_from_slice(&version.to_le_bytes());
        Ok(value)
    }

    fn insert_raw_snapshot(
        journal: &FjallJournal,
        run: RunId,
        seq: u64,
        value: Vec<u8>,
    ) -> crate::test_assertions::TestResult {
        let key = crate::keys::run_snapshot_key(run, EventSeq::new(seq))?;
        journal.run_snapshot.insert(key.to_vec(), value)?;
        Ok(())
    }

    #[test]
    fn snapshot_load_fails_closed_on_unknown_schema_version() -> crate::test_assertions::TestResult
    {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(91);
        let digest = WorkflowDigest::from_bytes([0x91; DIGEST_BYTES]);
        for (seq, version) in [10u64, 11, 12, 13].into_iter().zip([2u16, 3, 99, u16::MAX]) {
            insert_raw_snapshot(
                &journal,
                run,
                seq,
                forged_version_snapshot_value(run, seq, digest, version)?,
            )?;
            let result = journal.snapshot(run, EventSeq::new(seq));
            check_condition!(
                matches!(
                    result,
                    Err(crate::error::JournalError::UnsupportedSchemaVersion {
                        version: found
                    }) if found == version
                ),
                "snapshot with forged schema version {version} must fail closed, got {result:?}"
            );
        }
        Ok(())
    }

    #[test]
    fn snapshot_load_requires_explicit_migration_for_older_schema()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let run = RunId::new(92);
        let digest = WorkflowDigest::from_bytes([0x92; DIGEST_BYTES]);
        let seq = 7u64;
        insert_raw_snapshot(
            &journal,
            run,
            seq,
            forged_version_snapshot_value(run, seq, digest, 0)?,
        )?;
        let result = journal.snapshot(run, EventSeq::new(seq));
        check_condition!(
            matches!(
                result,
                Err(crate::error::JournalError::MigrationRequired { from: 0, to: 1 })
            ),
            "snapshot with older schema version must require explicit migration, got {result:?}"
        );
        Ok(())
    }
}
