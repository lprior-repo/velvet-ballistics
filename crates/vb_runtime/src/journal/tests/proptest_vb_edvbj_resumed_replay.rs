const MAX_VALID_TIMESTAMP: u64 = 253_402_300_799;

fn assert_resumed_maps_to_run_resumed(timestamp: u64) -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(1);
    let seq = EventSeq::new(7);
    let mapped =
        StorageRuntimeJournal::storage_event(RuntimeJournalEvent::Resumed { run, timestamp }, seq)?;
    let seconds = i64::try_from(timestamp)?;
    let expected = vb_core::UtcTimestamp::from_timestamp(seconds, 0)
        .ok_or_else(|| proptest::test_runner::TestCaseError::fail("in-range timestamp"))?;
    proptest::prop_assert_eq!(
        mapped,
        JournalEvent::RunResumed {
            run,
            seq,
            timestamp: expected,
        }
    );
    Ok(())
}

fn assert_resumed_rejects_out_of_range(timestamp: u64) -> proptest::test_runner::TestCaseResult {
    let run = RunId::new(1);
    let seq = EventSeq::new(7);
    let error =
        StorageRuntimeJournal::storage_event(RuntimeJournalEvent::Resumed { run, timestamp }, seq)
            .err()
            .ok_or_else(|| {
                proptest::test_runner::TestCaseError::fail("out-of-range resumed fails")
            })?;
    proptest::prop_assert_eq!(
        error,
        crate::error::RuntimeError::RuntimeJournalTimestampOutOfRange {
            event_kind: "Resumed",
            timestamp,
        }
    );
    Ok(())
}

proptest! {
    #[test]
    fn resumed_replay_is_invariant(timestamp in 0u64..=MAX_VALID_TIMESTAMP) {
        assert_resumed_maps_to_run_resumed(timestamp)?;
    }

    #[test]
    fn resumed_replay_rejects_out_of_range_timestamps(
        timestamp in (i64::MAX as u64)..=u64::MAX,
    ) {
        assert_resumed_rejects_out_of_range(timestamp)?;
    }
}

#[test]
fn resumed_replay_rejects_max_timestamp() -> proptest::test_runner::TestCaseResult {
    assert_resumed_rejects_out_of_range(u64::MAX)?;
    Ok(())
}
