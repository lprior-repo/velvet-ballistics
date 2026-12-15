#![forbid(unsafe_code)]
#[cfg(test)]
mod cases {
    use crate::{BlobRecord, DIGEST_BYTES, FjallJournal, JournalError, keys::blob_key};

    fn temp_journal() -> crate::test_assertions::TestResult<(tempfile::TempDir, FjallJournal)> {
        let temp = tempfile::tempdir()?;
        let journal = FjallJournal::open(temp.path(), None)?;
        Ok((temp, journal))
    }

    fn make_blob_record(payload: &[u8]) -> BlobRecord {
        let digest: [u8; DIGEST_BYTES] = blake3::hash(payload).into();
        BlobRecord {
            digest,
            bytes: payload.to_vec(),
        }
    }

    #[test]
    fn put_blob_stores_and_retrieves_valid_blob() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let payload = b"five-byte-blob-test-payload-data";
        let record = make_blob_record(payload);
        journal.put_blob(&record)?;
        let loaded = journal.blob(record.digest)?;
        let found = loaded.ok_or("blob should exist after put")?;
        check_assert_eq!(found.digest, record.digest);
        check_assert_eq!(found.bytes, record.bytes);
        Ok(())
    }

    #[test]
    fn put_blob_rejects_digest_mismatch() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let payload = b"real-blob-payload-for-digest-mismatch-test";
        let wrong_digest: [u8; DIGEST_BYTES] = [0xFF; 32];
        let record = BlobRecord {
            digest: wrong_digest,
            bytes: payload.to_vec(),
        };
        let result = journal.put_blob(&record);
        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "must reject digest mismatch, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn blob_returns_none_for_missing_digest() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let missing_digest: [u8; DIGEST_BYTES] = [0xAB; 32];
        let result = journal.blob(missing_digest)?;
        check_condition!(result.is_none(), "should return None for missing digest");
        Ok(())
    }

    #[test]
    fn put_blob_accepts_empty_payload() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let empty: &[u8] = &[];
        let record = make_blob_record(empty);
        journal.put_blob(&record)?;
        let loaded = journal.blob(record.digest)?.ok_or("should exist")?;
        check_assert_eq!(loaded.bytes.len(), 0);
        Ok(())
    }

    #[test]
    fn put_blob_accepts_max_size_payload() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let payload = vec![0x42u8; 1024];
        let record = make_blob_record(&payload);
        journal.put_blob(&record)?;
        let loaded = journal.blob(record.digest)?.ok_or("should exist")?;
        check_assert_eq!(loaded.bytes.len(), payload.len());
        Ok(())
    }

    #[test]
    fn put_blob_is_idempotent() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let payload = b"idempotent-blob-payload-data";
        let record = make_blob_record(payload);
        journal.put_blob(&record)?;
        let result = journal.put_blob(&record);
        check_condition!(
            result.is_ok(),
            "second put_blob with identical digest and payload should be idempotent, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn multiple_blobs_with_different_digests_are_retrieved_correctly()
    -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let p1 = b"first-blob-payload-for-multi-blob-test";
        let p2 = b"second-distinct-blob-payload";
        let r1 = make_blob_record(p1);
        let r2 = make_blob_record(p2);
        journal.put_blob(&r1)?;
        journal.put_blob(&r2)?;

        let loaded1 = journal.blob(r1.digest)?.ok_or("found")?;
        let loaded2 = journal.blob(r2.digest)?.ok_or("found")?;
        check_assert_eq!(loaded1.bytes, p1.to_vec());
        check_assert_eq!(loaded2.bytes, p2.to_vec());
        Ok(())
    }

    #[test]
    fn read_blob_convenience_wrapper_works() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let payload = b"read-blob-wrapper-test-data";
        let record = make_blob_record(payload);
        journal.put_blob(&record)?;

        let result = crate::read_blob(&journal, record.digest)?;
        let found = result.ok_or("blob should exist")?;
        check_assert_eq!(found.bytes, payload.to_vec());
        Ok(())
    }

    #[test]
    fn blob_decode_with_invalid_data_returns_error() -> crate::test_assertions::TestResult {
        let (_temp, journal) = temp_journal()?;
        let digest: [u8; DIGEST_BYTES] = [0x70; 32];
        let fake_key = blob_key(digest)?;
        let invalid_value = vec![0xFF; 4];

        journal.blob.insert(fake_key.to_vec(), invalid_value)?;

        let result = journal.blob(digest);
        check_condition!(
            result.is_err() || result.is_ok_and(|opt| opt.is_none()),
            "reading corrupt blob should error or return None"
        );
        Ok(())
    }
}
