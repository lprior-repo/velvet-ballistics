use crate::{BlobRecord, FjallJournal, JournalError, test_assertions::TestResult};
use vb_core::WorkflowDigest;

fn blob(bytes: &[u8]) -> BlobRecord {
    BlobRecord {
        digest: blake3::hash(bytes).into(),
        bytes: bytes.to_vec(),
    }
}

#[test]
fn blob_custody_replays_tlc_edges() -> TestResult {
    let rows = include_str!("../../tests/fixtures/blob_custody.txt");
    check_assert_eq!(rows.lines().count(), 6);
    for line in rows.lines() {
        let fields = line.split('|').collect::<Vec<_>>();
        let &[before, op, result, after] = fields.as_slice() else {
            return Err(line.into());
        };
        let dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(dir.path(), None)?;
        let target = blob(b"probe");
        let other = blob(b"independent");
        journal.put_blob(&other)?;
        if before == "1" {
            journal.put_blob(&target)?;
        }
        let outcome = match op {
            "Put" => journal.put_blob(&target),
            "Forged" => journal.put_blob(&BlobRecord {
                digest: target.digest,
                bytes: other.bytes.clone(),
            }),
            "Trim" => journal.trim_blob(target.digest),
            _ => return Err(line.into()),
        };
        let actual = match outcome {
            Ok(()) => "Ok",
            Err(JournalError::PayloadDigestMismatch) => "Mismatch",
            Err(JournalError::ArtifactNotFound { digest })
                if digest == WorkflowDigest::from_bytes(target.digest) =>
            {
                "Missing"
            }
            Err(error) => return Err(error.into()),
        };
        check_assert_eq!(actual, result, "{line}");
        check_assert_eq!(
            journal.blob(target.digest)?,
            (after == "1").then_some(target),
            "{line}"
        );
        check_assert_eq!(journal.blob(other.digest)?, Some(other), "{line}");
    }
    Ok(())
}
