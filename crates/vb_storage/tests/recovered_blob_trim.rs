#![forbid(unsafe_code)]

use vb_core::WorkflowDigest;
use vb_storage::{BlobRecord, FjallJournal, JournalError};

fn check_blob(actual: Option<&BlobRecord>, expected: &BlobRecord) {
    assert_eq!(actual, Some(expected));
    assert_eq!(actual.map(|record| record.digest), Some(expected.digest));
    assert_eq!(
        actual.map(|record| *blake3::hash(&record.bytes).as_bytes()),
        Some(expected.digest)
    );
    assert_eq!(
        actual.map(|record| record.bytes.as_slice()),
        Some(expected.bytes.as_slice())
    );
}

fn check_absent(actual: Option<BlobRecord>) {
    assert_eq!(actual, None);
}

fn check_missing(result: Result<(), JournalError>, digest: [u8; 32]) {
    assert!(
        matches!(result, Err(JournalError::ArtifactNotFound { digest: actual }) if actual == WorkflowDigest::from_bytes(digest))
    );
}

#[test]
fn blob_point_reads_and_trim_preserve_other_digest_payloads()
-> Result<(), Box<dyn std::error::Error>> {
    let directory = tempfile::tempdir()?;
    let journal = FjallJournal::open(directory.path(), None)?;
    let records: Vec<_> = [
        b"first payload".as_slice(),
        b"second payload",
        b"third payload",
    ]
    .into_iter()
    .map(|bytes| BlobRecord {
        digest: blake3::hash(bytes).into(),
        bytes: bytes.to_vec(),
    })
    .collect();
    for record in &records {
        journal.put_blob(record)?;
    }
    for record in &records {
        check_blob(journal.blob(record.digest)?.as_ref(), record);
    }
    let target = records.get(1).ok_or("missing target fixture")?;
    journal.trim_blob(target.digest)?;
    check_absent(journal.blob(target.digest)?);
    let missing = *blake3::hash(b"never inserted").as_bytes();
    for digest in [target.digest, missing] {
        check_missing(journal.trim_blob(digest), digest);
        check_absent(journal.blob(digest)?);
        for record in records
            .iter()
            .filter(|record| record.digest != target.digest)
        {
            check_blob(journal.blob(record.digest)?.as_ref(), record);
        }
    }
    Ok(())
}
