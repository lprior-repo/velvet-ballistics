//! `specs/tla/WriteBatch.tla`, path by path. All paths share one database.

use super::JournalWriteBatch;
use crate::{BlobRecord, EventSeq, FjallJournal, JournalError, JournalEvent, RunHeaderRecord};
use vb_core::{ActionId, RunId, StepIdx, WorkflowDigest, WorkflowId};

#[path = "../../../vb_runtime/src/runtime_tests/tlc_paths.rs"]
mod tlc_paths;
use tlc_paths::{Check, replay};

const ACTION: ActionId = ActionId::new(3);

struct Store<'a> {
    journal: &'a FjallJournal,
    batch: JournalWriteBatch<'a>,
    run: RunId,
}

fn blob(run: RunId) -> BlobRecord {
    let bytes = run.get().to_be_bytes().to_vec();
    BlobRecord {
        digest: blake3::hash(&bytes).into(),
        bytes,
    }
}

fn event(run: RunId) -> JournalEvent {
    JournalEvent::StepStarted {
        run,
        seq: EventSeq::ZERO,
        step: StepIdx::ZERO,
        attempt: 1,
    }
}

fn serve(store: &mut Store<'_>, op: &str) -> Result<(), JournalError> {
    let Store {
        journal,
        batch,
        run,
    } = store;
    let (run, nobody) = (*run, RunId::new(0));
    match op {
        "empty" => Ok(()),
        "indexed" => journal.put_action_index(ACTION, run, StepIdx::ZERO),
        "blob" => batch.put_blob(&blob(run)),
        "index" => batch.put_action_index(ACTION, run, StepIdx::ZERO),
        "unindex" => batch.delete_action_index(ACTION, run, StepIdx::ZERO),
        "event" => batch.append_event(&event(run)),
        "other" => journal.append_journaled(&event(run)),
        "bad-blob" => batch.put_blob(&BlobRecord {
            digest: [0; 32],
            ..blob(run)
        }),
        "bad-index" => batch.put_action_index(ACTION, nobody, StepIdx::ZERO),
        "bad-unindex" => batch.delete_action_index(ACTION, nobody, StepIdx::ZERO),
        "bad-header" => batch.put_run_header(&RunHeaderRecord {
            run: nobody,
            workflow_id: WorkflowId::new(1),
            compiled_digest: WorkflowDigest::from_bytes([1; 32]),
            status: 0,
            accepted_at_ms: 0,
        }),
        _ => {
            if op == "refuse" {
                journal.fail_next_batch_commit_for_test();
            }
            std::mem::replace(batch, journal.batch()).commit()
        }
    }
}

fn step<'a>(mut store: Store<'a>, op: &str) -> Check<(Store<'a>, String)> {
    let reply = match serve(&mut store, op) {
        Ok(()) => "Ok",
        Err(JournalError::DuplicateEvent { .. }) => "Duplicate",
        Err(JournalError::BatchAborted) => "Aborted",
        Err(JournalError::Fjall(_)) => "Failed",
        Err(JournalError::InvalidRunId { .. } | JournalError::PayloadDigestMismatch) => "Invalid",
        Err(error) => return Err(error.into()),
    };
    let Store { journal, run, .. } = store;
    let key = crate::keys::index_action_key(ACTION, run, StepIdx::ZERO)?;
    let events = journal.events_for_run_full(run)?;
    check_condition!(events.iter().all(|stored| *stored == event(run)));
    let stored = journal.blob(blob(run).digest)?;
    check_condition!(stored.as_ref().is_none_or(|stored| *stored == blob(run)));
    let flag = |seen: bool, code| if seen { code } else { '-' };
    let seen = format!(
        "{reply}|{}{}{}",
        flag(stored.is_some(), 'B'),
        flag(journal.has_action_index_entry(key)?, 'A'),
        flag(!events.is_empty(), 'E')
    );
    Ok((store, seen))
}

#[test]
fn write_batch_replays_every_tlc_path() -> Check {
    let paths = include_str!("../../tests/fixtures/write_batch.txt");
    // The model has no observation for the state that a path starts from.
    let begun: std::collections::BTreeSet<String> = paths
        .lines()
        .filter_map(|row| row.split_once(','))
        .map(|(first, _)| {
            let index = if first == "indexed" { 'A' } else { '-' };
            format!("{first}|Ok|-{index}-\n")
        })
        .collect();
    let rows: String = begun.into_iter().chain([paths.to_owned()]).collect();
    let dir = tempfile::tempdir()?;
    let journal = FjallJournal::open(dir.path(), None)?;
    let run = std::cell::Cell::new(0);
    let start = || {
        run.set(run.get() + 1);
        Ok(Store {
            journal: &journal,
            batch: journal.batch(),
            run: RunId::new(run.get()),
        })
    };
    check_assert_eq!(replay(&rows, start, step)?, 1882);
    Ok(())
}
