use crate::{FjallJournal, JournalError, RunHeaderRecord, test_assertions::TestResult};
use vb_core::{RunId, WorkflowDigest, WorkflowId};

fn header(version: u8) -> RunHeaderRecord {
    RunHeaderRecord {
        run: RunId::new(u64::from(version != 0)),
        workflow_id: WorkflowId::new(1),
        compiled_digest: WorkflowDigest::from_bytes([7; 32]),
        status: version,
        accepted_at_ms: u64::from(version),
    }
}

#[test]
fn commit_run_header_replays_tlc_edges() -> TestResult {
    let rows = include_str!("../../tests/fixtures/header_commit.txt");
    check_assert_eq!(rows.lines().count(), 9);
    for line in rows.lines() {
        let fields = line.split('|').collect::<Vec<_>>();
        let &[before, request, result, after] = fields.as_slice() else {
            return Err(line.into());
        };
        let dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(dir.path(), None)?;
        if before != "0" {
            journal.put_run_header(&header(before.parse()?))?;
        }
        let actual = match journal.put_run_header(&header(request.parse()?)) {
            Ok(()) => "Ok",
            Err(JournalError::InvalidRunId { run }) if run.get() == 0 => "Invalid",
            Err(error) => return Err(error.into()),
        };
        check_assert_eq!(actual, result, "{line}");
        let version = after.parse()?;
        let expected = (version != 0).then(|| header(version));
        check_assert_eq!(journal.run_header(RunId::new(1))?, expected, "{line}");
        drop(journal);
        let reopened = FjallJournal::open(dir.path(), None)?;
        check_assert_eq!(
            reopened.run_headers()?,
            expected.into_iter().collect::<Vec<_>>(),
            "{line}"
        );
    }
    Ok(())
}
