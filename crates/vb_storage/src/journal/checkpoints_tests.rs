#![forbid(unsafe_code)]

use super::FjallJournal;
use crate::{
    JournalError, JournalWriteBatch,
    constants::{KEYSPACE_RUN_CHECKPOINT, MAX_CHECKPOINT_BYTES},
};
use vb_core::RunId;

use crate::types::EventSeq;

fn temp_journal() -> crate::test_assertions::TestResult<(tempfile::TempDir, FjallJournal)> {
    let temp = tempfile::tempdir()?;
    let journal = FjallJournal::open(temp.path(), None)?;
    Ok((temp, journal))
}

#[test]
fn checkpoint_put_read_keeps_payloads() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(41);

    journal.put_checkpoint(run, EventSeq::new(7), b"old")?;
    journal.put_checkpoint(run, EventSeq::new(9), b"new")?;

    check_assert_eq!(
        journal.checkpoints(run)?,
        vec![
            (EventSeq::new(7), b"old".to_vec()),
            (EventSeq::new(9), b"new".to_vec()),
        ]
    );
    check_condition!(journal.checkpoints(RunId::new(42))?.is_empty());
    Ok(())
}

#[test]
fn checkpoint_put_prunes_oldest_rows_and_keeps_newest_two_per_run()
-> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(52);

    for seq in 1..=4 {
        journal.put_checkpoint(run, EventSeq::new(seq), &[u8::try_from(seq)?])?;
    }

    check_assert_eq!(
        journal.checkpoints(run)?,
        vec![(EventSeq::new(3), vec![3]), (EventSeq::new(4), vec![4]),]
    );
    Ok(())
}

#[test]
fn replacing_either_retained_cut_keeps_both_distinct_sequences()
-> crate::test_assertions::TestResult {
    let (dir, journal) = temp_journal()?;
    let run = RunId::new(59);
    let (low, high) = (EventSeq::new(10), EventSeq::new(20));
    journal.put_checkpoint(run, low, b"old")?;
    journal.put_checkpoint(run, high, b"new")?;
    journal.put_checkpoint(run, high, b"new")?;
    check_assert_eq!(
        journal.checkpoints(run)?,
        vec![(low, b"old".to_vec()), (high, b"new".to_vec())]
    );
    journal.put_checkpoint(run, low, b"replaced")?;
    check_assert_eq!(
        journal.checkpoints(run)?,
        vec![(low, b"replaced".to_vec()), (high, b"new".to_vec())]
    );
    journal.put_checkpoint(run, high, b"latest")?;
    journal.put_checkpoint(run, low, b"replaced")?;
    journal.put_checkpoint(run, EventSeq::new(9), b"too old")?;
    drop(journal);
    let reopened = FjallJournal::open(dir.path(), None)?;
    check_assert_eq!(
        reopened.checkpoints(run)?,
        vec![(low, b"replaced".to_vec()), (high, b"latest".to_vec())]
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

    check_assert_eq!(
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
        journal.put_checkpoint(first, EventSeq::new(seq), &[u8::try_from(seq)?])?;
    }

    check_assert_eq!(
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
    let expected_len = MAX_CHECKPOINT_BYTES + 1;
    let payload = vec![0xA5; usize::try_from(expected_len)?];
    check_condition!(matches!(
        journal.put_checkpoint(run, EventSeq::new(1), &payload),
        Err(JournalError::PayloadTooLarge { len, max })
            if len == expected_len && max == MAX_CHECKPOINT_BYTES
    ));
    check_condition!(journal.checkpoints(run)?.is_empty());
    Ok(())
}

#[test]
fn checkpoint_read_rejects_torn_key_at_each_byte_boundary() -> crate::test_assertions::TestResult {
    for actual_len in [9_usize, 10, 16] {
        let temp = tempfile::tempdir()?;
        {
            let database = fjall::Database::builder(temp.path()).open()?;
            let keyspace = database.keyspace(
                KEYSPACE_RUN_CHECKPOINT,
                fjall::KeyspaceCreateOptions::default,
            )?;
            let valid = crate::keys::run_checkpoint_key(RunId::new(91), EventSeq::new(1))?;
            let key = valid
                .get(..actual_len)
                .ok_or("torn key exceeds valid key length")?
                .to_vec();
            keyspace.insert(key, [0xA5_u8])?;
            database.persist(fjall::PersistMode::SyncAll)?;
        }

        let journal = FjallJournal::open(temp.path(), None)?;
        let result = journal.checkpoints(RunId::new(91));
        check_condition!(
            matches!(
                result,
                Err(JournalError::MalformedKeyspaceRow {
                    actual_len: observed,
                    ..
                }) if observed == actual_len
            ),
            "expected malformed checkpoint key length {actual_len}, got {result:?}"
        );
    }
    Ok(())
}

#[test]
fn checkpoint_keyspace_opener_tolerates_extra_and_older_keyspaces()
-> crate::test_assertions::TestResult {
    let temp = tempfile::tempdir()?;
    {
        let database = fjall::Database::builder(temp.path()).open()?;
        database.keyspace(
            "legacy_extra_keyspace",
            fjall::KeyspaceCreateOptions::default,
        )?;
        database.keyspace(
            crate::constants::KEYSPACE_WORKFLOW_SOURCE,
            fjall::KeyspaceCreateOptions::default,
        )?;
        database.persist(fjall::PersistMode::SyncAll)?;
    }

    let journal = FjallJournal::open(temp.path(), None)?;
    journal.put_checkpoint(RunId::new(92), EventSeq::new(1), b"older-opener")?;
    check_assert_eq!(journal.checkpoints(RunId::new(92))?.len(), 1);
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

    check_condition!(journal.checkpoints(run)?.is_empty());
    Ok(())
}
