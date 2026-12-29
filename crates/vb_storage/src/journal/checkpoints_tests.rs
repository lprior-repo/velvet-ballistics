#![forbid(unsafe_code)]

use super::FjallJournal;
use crate::{JournalError, JournalWriteBatch, constants::MAX_CHECKPOINT_BYTES};
use vb_core::RunId;

use crate::types::EventSeq;

fn temp_journal() -> crate::test_assertions::TestResult<(tempfile::TempDir, FjallJournal)> {
    let temp = tempfile::tempdir()?;
    let journal = FjallJournal::open(temp.path(), None)?;
    Ok((temp, journal))
}

#[test]
fn checkpoint_put_read_and_newest_checkpoint_keep_payloads() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(41);

    journal.put_checkpoint(run, EventSeq::new(7), b"old")?;
    journal.put_checkpoint(run, EventSeq::new(9), b"new")?;

    assert_eq!(
        journal.checkpoints(run)?,
        vec![
            (EventSeq::new(7), b"old".to_vec()),
            (EventSeq::new(9), b"new".to_vec()),
        ]
    );
    assert_eq!(
        journal.newest_checkpoint(run)?,
        Some((EventSeq::new(9), b"new".to_vec()))
    );
    assert!(journal.checkpoints(RunId::new(42))?.is_empty());
    Ok(())
}

#[test]
fn checkpoint_put_prunes_oldest_rows_and_keeps_newest_two_per_run()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(52);

    for seq in 1..=4 {
        journal.put_checkpoint(run, EventSeq::new(seq), &[seq as u8])?;
    }

    assert_eq!(
        journal.checkpoints(run)?,
        vec![(EventSeq::new(3), vec![3]), (EventSeq::new(4), vec![4]),]
    );
    Ok(())
}

#[test]
fn checkpoint_out_of_order_put_still_keeps_newest_two_sequences()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(57);

    journal.put_checkpoint(run, EventSeq::new(10), b"ten")?;
    journal.put_checkpoint(run, EventSeq::new(20), b"twenty")?;
    journal.put_checkpoint(run, EventSeq::new(15), b"fifteen")?;

    assert_eq!(
        journal.checkpoints(run)?,
        vec![
            (EventSeq::new(15), b"fifteen".to_vec()),
            (EventSeq::new(20), b"twenty".to_vec()),
        ]
    );
    Ok(())
}

#[test]
fn checkpoint_pruning_does_not_remove_another_runs_rows() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let first = RunId::new(61);
    let second = RunId::new(62);

    journal.put_checkpoint(first, EventSeq::new(1), b"first")?;
    journal.put_checkpoint(second, EventSeq::new(1), b"second")?;
    for seq in 2..=4 {
        journal.put_checkpoint(first, EventSeq::new(seq), &[seq as u8])?;
    }

    assert_eq!(
        journal.checkpoints(second)?,
        vec![(EventSeq::new(1), b"second".to_vec())]
    );
    Ok(())
}

#[test]
fn checkpoint_put_rejects_payload_over_limit_without_storing_it()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(71);
    let payload = vec![0xA5; MAX_CHECKPOINT_BYTES as usize + 1];

    let expected_len = MAX_CHECKPOINT_BYTES + 1;
    assert!(matches!(
        journal.put_checkpoint(run, EventSeq::new(1), &payload),
        Err(JournalError::PayloadTooLarge { len, max })
            if len == expected_len && max == MAX_CHECKPOINT_BYTES
    ));
    assert!(journal.checkpoints(run)?.is_empty());
    Ok(())
}

#[test]
fn checkpoint_batch_delete_removes_all_rows_after_commit() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(81);
    journal.put_checkpoint(run, EventSeq::new(1), b"one")?;
    journal.put_checkpoint(run, EventSeq::new(2), b"two")?;

    let mut batch = JournalWriteBatch::new(&journal);
    batch.delete_checkpoints(run)?;
    batch.commit()?;

    assert!(journal.checkpoints(run)?.is_empty());
    assert_eq!(journal.newest_checkpoint(run)?, None);
    Ok(())
}
