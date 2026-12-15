#![forbid(unsafe_code)]
#[cfg(test)]
mod cases {
    use crate::JournalError;
    use crate::keys::KeyspaceScanPolicy;
    use crate::preview::preview_keyspace;
    use crate::types::PreviewConfig;
    #[test]
    fn empty_entries_produces_empty_preview() -> crate::test_assertions::TestResult {
        let config = PreviewConfig::new(10, 1024)?;
        let entries: Vec<(Vec<u8>, Vec<u8>)> = vec![];
        let mut scratch: Vec<u8> = Vec::new();
        let result = preview_keyspace(
            KeyspaceScanPolicy::default_doctor(),
            config,
            &entries,
            &mut scratch,
        )?;
        check_condition!(result.entries.is_empty());
        check_condition!(!result.truncated);
        check_assert_eq!(result.total_keyspace_records, 0);
        Ok(())
    }

    #[test]
    fn max_records_cap_never_exceeded() -> crate::test_assertions::TestResult {
        let config = PreviewConfig::new(3, 1024 * 1024)?;
        let entries: Vec<_> = (0..10)
            .map(|_| (vec![0x10, 0, 0, 0, 0, 0, 0, 0, 1], vec![42u8; 10]))
            .collect();
        let mut scratch: Vec<u8> = Vec::new();
        let result = preview_keyspace(
            KeyspaceScanPolicy::default_doctor(),
            config,
            &entries,
            &mut scratch,
        )?;
        check_condition!(result.entries.len() <= 3);
        check_condition!(result.truncated);
        Ok(())
    }

    #[test]
    fn max_bytes_hard_cap_never_exceeded() -> crate::test_assertions::TestResult {
        let config = PreviewConfig::new(100, 50)?;
        let entries: Vec<_> = (0..10)
            .map(|_| (vec![0x10, 0, 0, 0, 0, 0, 0, 0, 1], vec![0u8; 20]))
            .collect();
        let mut scratch: Vec<u8> = Vec::new();
        let result = preview_keyspace(
            KeyspaceScanPolicy::default_doctor(),
            config,
            &entries,
            &mut scratch,
        )?;
        check_condition!(result.entries.len() <= 5);
        let total: u32 = u32::try_from(
            result
                .entries
                .iter()
                .map(|(_, v, _)| v.len())
                .sum::<usize>(),
        )?;
        check_condition!(total <= 50);
        Ok(())
    }

    #[test]
    fn preview_keyspace_skips_malformed() -> crate::test_assertions::TestResult {
        let config = PreviewConfig::new(10, 1024)?;
        let make_valid = |run: u64| {
            crate::keys::run_header_key(vb_core::RunId::new(run)).map(|key| key.to_vec())
        };
        let short_key = vec![0x10, 0xAB, 0xCD];
        let entries = vec![
            (make_valid(1)?, vec![0xAAu8; 4]),
            (short_key, vec![0xBBu8; 4]),
            (make_valid(2)?, vec![0xCCu8; 4]),
            (make_valid(3)?, vec![0xDDu8; 4]),
        ];
        let mut scratch: Vec<u8> = Vec::new();
        let result = preview_keyspace(
            KeyspaceScanPolicy::default_doctor(),
            config,
            &entries,
            &mut scratch,
        )?;
        check_assert_eq!(result.entries.len(), 3);
        check_condition!(!result.truncated);
        check_assert_eq!(result.total_keyspace_records, 4);
        for (i, (key, _, _)) in result.entries.iter().enumerate() {
            match key {
                crate::StorageKey::RunHeader { run } => {
                    check_assert_eq!(run.get(), (u64::try_from(i)?) + 1);
                }
                other => return Err(format!("expected RunHeader, got {other:?}").into()),
            }
        }
        Ok(())
    }

    #[test]
    fn preview_keyspace_fails_closed() -> crate::test_assertions::TestResult {
        let config = PreviewConfig::new(10, 1024)?;
        let make_valid = |run: u64| {
            crate::keys::run_header_key(vb_core::RunId::new(run)).map(|key| key.to_vec())
        };
        let short_key: Vec<u8> = vec![0x10, 0x00, 0x00, 0x00];
        let entries = vec![
            (make_valid(1)?, vec![0xAAu8; 4]),
            (short_key.clone(), vec![0xBBu8; 4]),
            (make_valid(2)?, vec![0xCCu8; 4]),
        ];
        let mut scratch: Vec<u8> = Vec::new();
        let err = preview_keyspace(
            KeyspaceScanPolicy::default_production(),
            config,
            &entries,
            &mut scratch,
        )
        .err()
        .ok_or("FailClosed must abort on malformed key")?;
        match err {
            JournalError::MalformedKeyspaceRow {
                prefix,
                expected_len,
                actual_len,
            } => {
                check_assert_eq!(prefix, 0x10);
                check_assert_eq!(expected_len, 9);
                check_assert_eq!(actual_len, short_key.len());
            }
            other => return Err(format!("expected MalformedKeyspaceRow, got {other:?}").into()),
        }
        Ok(())
    }

    #[test]
    fn preview_keyspace_fail_closed_unknown_prefix() -> crate::test_assertions::TestResult {
        let config = PreviewConfig::new(10, 1024)?;
        let entries: Vec<(Vec<u8>, Vec<u8>)> = vec![(vec![0xFF, 0x01, 0x02, 0x03], vec![0u8; 4])];
        let mut scratch: Vec<u8> = Vec::new();
        let err = preview_keyspace(
            KeyspaceScanPolicy::default_production(),
            config,
            &entries,
            &mut scratch,
        )
        .err()
        .ok_or("FailClosed must abort on unknown prefix")?;
        match err {
            JournalError::MalformedKeyspaceRow {
                prefix,
                expected_len,
                actual_len,
            } => {
                check_assert_eq!(prefix, 0xFF);
                check_assert_eq!(expected_len, 0);
                check_assert_eq!(actual_len, 4);
            }
            other => return Err(format!("expected MalformedKeyspaceRow, got {other:?}").into()),
        }
        Ok(())
    }
}
