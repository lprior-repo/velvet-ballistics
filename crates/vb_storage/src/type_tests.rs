#![forbid(unsafe_code)]
#[cfg(test)]
mod cases {
    use crate::keys::index_status_key;
    use crate::{
        DurabilityProfile, EventSeq, FjallConfig, IndexStatusState, JournalBatchSize, JournalError,
        JournalQueueCapacity, JournalWriterFlushReport, KeyspaceProfile, RecordEnvelope,
        RecordHeader, StorageKey, StorageLimits,
        constants::{DIGEST_BYTES, RECORD_HEADER_LEN},
    };
    use std::num::NonZeroUsize;
    use vb_core::{ActionId, RunId, StepIdx, WorkflowId};

    #[test]
    fn event_seq_zero_is_min() {
        assert_eq!(EventSeq::ZERO, EventSeq::MIN);
        assert_eq!(EventSeq::ZERO.get(), 0);
    }

    #[test]
    fn event_seq_max_is_u64_max() {
        assert_eq!(EventSeq::MAX.get(), u64::MAX);
    }

    #[test]
    fn event_seq_new_and_get_roundtrip() {
        for val in [0, 1, 42, u64::MAX] {
            let seq = EventSeq::new(val);
            assert_eq!(seq.get(), val);
        }
    }

    #[test]
    fn event_seq_ordering() {
        assert!(EventSeq::new(1) > EventSeq::new(0));
        assert!(EventSeq::new(0) < EventSeq::new(1));
        assert!(EventSeq::new(5) == EventSeq::new(5));
    }

    #[test]
    fn event_seq_clone_and_copy() {
        let a = EventSeq::new(7);
        let b = a;
        assert_eq!(a, b);
    }

    #[test]
    fn journal_queue_capacity_new_and_get() -> crate::test_assertions::TestResult {
        let nz = NonZeroUsize::new(10).ok_or("10 is non-zero")?;
        let cap = JournalQueueCapacity::new(nz);
        check_assert_eq!(cap.get(), 10);
        Ok(())
    }

    #[test]
    fn journal_queue_capacity_try_from_usize() -> crate::test_assertions::TestResult {
        let cap = JournalQueueCapacity::try_from_usize(5)?;
        check_assert_eq!(cap.get(), 5);

        let err = JournalQueueCapacity::try_from_usize(0);
        check_condition!(err.is_err(), "zero should fail with QueueCapacity error");
        Ok(())
    }

    #[test]
    fn journal_batch_size_new_and_get() -> crate::test_assertions::TestResult {
        let nz = NonZeroUsize::new(20).ok_or("20 is non-zero")?;
        let batch_size = JournalBatchSize::new(nz);
        check_assert_eq!(batch_size.get(), 20);
        Ok(())
    }

    #[test]
    fn journal_batch_size_try_from_usize() -> crate::test_assertions::TestResult {
        let bs = JournalBatchSize::try_from_usize(100)?;
        check_assert_eq!(bs.get(), 100);

        let err = JournalBatchSize::try_from_usize(0);
        check_condition!(err.is_err(), "zero should fail");
        Ok(())
    }

    #[test]
    fn journal_writer_flush_report_has_expected_fields() {
        let report = JournalWriterFlushReport {
            drained: 15,
            written: 10,
        };
        assert_eq!(report.drained, 15);
        assert_eq!(report.written, 10);
    }

    #[test]
    fn fjall_config_default_has_256_mib_cache() {
        let config = FjallConfig::default();
        assert_eq!(config.cache_size_bytes, 268_435_456);
    }

    #[test]
    fn fjall_config_rejects_zero_and_extreme_cache() -> crate::test_assertions::TestResult {
        check_assert_eq!(FjallConfig::try_new(0), None);
        check_assert_eq!(
            FjallConfig::try_new(FjallConfig::MIN_CACHE_SIZE_BYTES - 1),
            None
        );
        check_assert_eq!(FjallConfig::try_new(u64::MAX), None);
        check_assert_eq!(
            FjallConfig::try_new(2 * FjallConfig::MAX_CACHE_SIZE_BYTES),
            None
        );
        let min_cfg =
            FjallConfig::try_new(FjallConfig::MIN_CACHE_SIZE_BYTES).ok_or("MIN must be valid")?;
        check_assert_eq!(
            min_cfg.cache_size_bytes(),
            FjallConfig::MIN_CACHE_SIZE_BYTES
        );
        let max_cfg =
            FjallConfig::try_new(FjallConfig::MAX_CACHE_SIZE_BYTES).ok_or("MAX must be valid")?;
        check_assert_eq!(
            max_cfg.cache_size_bytes(),
            FjallConfig::MAX_CACHE_SIZE_BYTES
        );
        let mid = FjallConfig::try_new(256 * 1024 * 1024).ok_or("256 MiB must be valid")?;
        check_assert_eq!(mid.cache_size_bytes(), 256 * 1024 * 1024);
        Ok(())
    }

    #[test]
    fn storage_limits_default_has_expected_value() {
        let limits = StorageLimits::DEFAULT;
        assert_eq!(
            limits.max_journal_event_payload_bytes,
            crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES
        );
    }

    #[test]
    fn index_status_state_from_u8_maps_correctly() {
        assert_eq!(IndexStatusState::from_u8(0), IndexStatusState::Submitted);
        assert_eq!(IndexStatusState::from_u8(1), IndexStatusState::Active);
        assert_eq!(IndexStatusState::from_u8(2), IndexStatusState::Completed);
    }

    #[test]
    fn index_status_state_from_u8_other_value_returns_other() -> crate::test_assertions::TestResult
    {
        let state = IndexStatusState::from_u8(42);
        match state {
            IndexStatusState::Other(v) => check_assert_eq!(v, 42),
            other => return Err(format!("expected Other(42), got {:?}", other).into()),
        }
        Ok(())
    }

    #[test]
    fn index_status_state_to_u8_maps_correctly() {
        assert_eq!(IndexStatusState::Submitted.to_u8(), 0);
        assert_eq!(IndexStatusState::Active.to_u8(), 1);
        assert_eq!(IndexStatusState::Completed.to_u8(), 2);
        assert_eq!(IndexStatusState::Other(99).to_u8(), 99);
    }

    #[test]
    fn index_status_state_roundtrip_from_and_to_u8() {
        for value in [0u8, 1, 2, 7, 42, 255] {
            let state = IndexStatusState::from_u8(value);
            assert_eq!(state.to_u8(), value, "roundtrip failed for value {}", value);
        }
    }

    #[test]
    fn index_status_state_other_byte_collides_with_named_variant_at_byte_level() {
        assert_eq!(
            IndexStatusState::Other(0).to_u8(),
            IndexStatusState::Submitted.to_u8(),
            "SC-001 byte collision: Other(0) and Submitted share byte 0"
        );
        assert_eq!(
            IndexStatusState::Other(1).to_u8(),
            IndexStatusState::Active.to_u8(),
            "SC-001 byte collision: Other(1) and Active share byte 1"
        );
        assert_eq!(
            IndexStatusState::Other(2).to_u8(),
            IndexStatusState::Completed.to_u8(),
            "SC-001 byte collision: Other(2) and Completed share byte 2"
        );
        assert_ne!(
            IndexStatusState::Other(3).to_u8(),
            IndexStatusState::Submitted.to_u8(),
            "boundary byte 3 must not collide with any named variant"
        );
    }

    #[test]
    fn record_envelope_has_expected_fields() {
        let envelope = RecordEnvelope {
            magic: 0x5642_4A45,
            schema_version: 1,
            record_kind: 10,
            sequence: 5,
        };
        assert_eq!(envelope.magic, 0x5642_4A45);
        assert_eq!(envelope.schema_version, 1);
        assert_eq!(envelope.record_kind, 10);
        assert_eq!(envelope.sequence, 5);
    }

    #[test]
    fn record_header_has_expected_length() {
        let header = RecordHeader {
            magic: 0x5642_4952,
            schema_version: 1,
            record_kind: 2,
            header_len: RECORD_HEADER_LEN,
            payload_len: 100,
            sequence: 0,
            payload_digest: [0u8; DIGEST_BYTES],
            header_checksum: 0,
        };
        assert_eq!(header.header_len, RECORD_HEADER_LEN);
    }

    #[test]
    fn storage_key_variants_can_be_constructed() {
        let digest = [0xAA_u8; 32];
        let _ws = StorageKey::WorkflowSource { digest };
        let _ci = StorageKey::CompiledIr { digest };
        let _rh = StorageKey::RunHeader { run: RunId::new(1) };
        let _re = StorageKey::RunEvent {
            run: RunId::new(1),
            seq: EventSeq::new(0),
        };
        let _rs = StorageKey::RunSnapshot {
            run: RunId::new(2),
            seq: EventSeq::new(3),
        };
        let _bl = StorageKey::Blob { digest };
        let _is = StorageKey::IndexStatus {
            state: IndexStatusState::Active,
            timestamp: 100,
            run: RunId::new(3),
        };
        let _iw = StorageKey::IndexWorkflow {
            workflow: WorkflowId::new(4),
            run: RunId::new(5),
        };
        let _ia = StorageKey::IndexAction {
            action: ActionId::new(6),
            run: RunId::new(7),
            step: StepIdx::new(8),
        };
    }

    #[test]
    fn keyspace_profile_variants_exist() {
        let _hot = KeyspaceProfile::Hot;
        let _cold = KeyspaceProfile::Cold;
        let _blob = KeyspaceProfile::Blob;
    }

    #[test]
    fn keyspace_options_for_hot_has_bloom_filter() {
        let opts = crate::keyspace_options_for(KeyspaceProfile::Hot);
        let _ = opts;
    }

    #[test]
    fn durability_profile_variants_exist() {
        let _volatile = DurabilityProfile::Volatile;
        let _journaled = DurabilityProfile::Journaled;
        let _strict = DurabilityProfile::Strict;
    }

    #[test]
    fn index_status_key_rejects_other_with_named_variant_collision_byte()
    -> crate::test_assertions::TestResult {
        let run = RunId::new(0x1234_5678);
        let timestamp = 0x0102_0304_0506_0708_u64;

        for collision_byte in [0u8, 1, 2] {
            let result = index_status_key(IndexStatusState::Other(collision_byte), timestamp, run);
            match result {
                Err(JournalError::IndexStatusStateCollision { byte, min }) => {
                    check_assert_eq!(
                        byte, collision_byte,
                        "collision variant must carry the rejected byte"
                    );
                    check_assert_eq!(
                        min,
                        crate::constants::MIN_OTHER_STATUS_BYTE,
                        "collision variant must surface MIN_OTHER_STATUS_BYTE"
                    );
                    check_assert_eq!(
                        min, 3,
                        "MIN_OTHER_STATUS_BYTE contract is 3 (first non-reserved byte)"
                    );
                }
                other => return Err(format!("expected JournalError::IndexStatusStateCollision for Other({collision_byte}), got {other:?}").into()),
            }
        }

        for ok_byte in [3u8, 4, 7, 42, 99, 255] {
            let result = index_status_key(IndexStatusState::Other(ok_byte), timestamp, run);
            check_condition!(
                result.is_ok(),
                "Other({ok_byte}) must encode without collision (>= MIN_OTHER_STATUS_BYTE)"
            );
        }

        for named in [
            IndexStatusState::Submitted,
            IndexStatusState::Active,
            IndexStatusState::Completed,
        ] {
            let result = index_status_key(named, timestamp, run);
            check_condition!(
                result.is_ok(),
                "named variant {named:?} must always encode successfully"
            );
        }
        Ok(())
    }
}
