const CALLS: [&str; 3] = [
    "sequence::judge",
    "sequence::successor",
    "sequence::one_number",
];

#[path = "crates/vb_storage/src/codec/mod.rs"]
mod root {
pub(crate) fn next_seq(seq: EventSeq) -> Result<EventSeq, JournalError> {
    sequence::successor(seq.get())
        .map(EventSeq::new)
        .ok_or(JournalError::SequenceOverflow)
}

pub(crate) fn validate_replayed_event(
    run: vb_core::RunId,
    expected: EventSeq,
    event: &JournalEvent,
) -> Result<(), JournalError> {
    match sequence::judge(event.run_id() == run, expected.get(), event.seq().get()) {
        sequence::RowOrder::InOrder => Ok(()),
        sequence::RowOrder::WrongRun => Err(JournalError::WrongRun {
            expected: run,
            actual: event.run_id(),
        }),
        sequence::RowOrder::Gap => Err(JournalError::SequenceGap {
            expected,
            actual: event.seq(),
        }),
    }
}

}

#[path = "crates/vb_storage/src/journal/replay.rs"]
mod replay {
impl FjallJournal {
    fn events_for_run_from(
        &self,
        view: &fjall::Snapshot,
        run: vb_core::RunId,
        start_seq: EventSeq,
        limit: EventReplayLimit,
    ) -> Result<Vec<JournalEvent>, JournalError> {
        let mut replay = Vec::new();
        let mut expected = Some(start_seq);
        let start_key = run_event_key(run, start_seq)?;
        let run_prefix = run_prefix_key(run)?;

        for item in view.range(&self.events, start_key..) {
            let (key, value) = item.into_inner_if(|key| key.as_ref().starts_with(&run_prefix))?;
            let Some(value) = value else {
                break;
            };
            let (_, key_seq) = decode_run_event_key(key.as_ref(), run)?;
            let (envelope, event) = decode_journal_event(
                value.as_ref(),
                MAGIC_JOURNAL_EVENT,
                MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
            )?;
            validate_replay_key_sequence(run, key_seq, envelope.sequence, &event)?;
            validate_replay_sequence(run, &mut expected, &event)?;
            push_replay_event(&mut replay, run, limit, event)?;
        }

        Ok(replay)
    }

}
fn validate_replay_key_sequence(
    run: vb_core::RunId,
    key_seq: EventSeq,
    envelope_seq: u64,
    event: &JournalEvent,
) -> Result<(), JournalError> {
    if crate::codec::sequence::one_number(key_seq.get(), envelope_seq, event.seq().get()) {
        return Ok(());
    }
    Err(JournalError::ReplayKeyMismatch {
        run,
        key_seq: key_seq.get(),
        payload_seq: event.seq().get(),
    })
}

fn validate_replay_sequence(
    run: vb_core::RunId,
    expected: &mut Option<EventSeq>,
    event: &JournalEvent,
) -> Result<(), JournalError> {
    let expected_seq = match *expected {
        Some(seq) => seq,
        None => event.seq(),
    };
    crate::codec::validate_replayed_event(run, expected_seq, event)?;
    *expected = Some(crate::codec::next_seq(expected_seq)?);
    Ok(())
}

}

#[path = "crates/vb_storage/src/recovery/replay/core.rs"]
mod core {
fn validate_contiguous_sequences(events: &[JournalEvent]) -> RecoveryResult<()> {
    let Some(first) = events.first() else {
        return Ok(());
    };
    let run = first.run_id();
    let mut expected = first.seq().get();
    for event in events {
        expected = number_behind(run, expected, event).map_err(|detail| {
            RecoveryError::ReplayDivergence {
                step: StepIdx::ZERO,
                detail,
            }
        })?;
    }
    Ok(())
}

fn number_behind(run: RunId, expected: u64, event: &JournalEvent) -> Result<u64, String> {
    let seq = event.seq().get();
    let order = sequence::judge(event.run_id() == run, expected, seq);
    if order == RowOrder::WrongRun {
        return Err(format!(
            "journal run mismatch: expected {run:?}, found {:?}",
            event.run_id()
        ));
    }
    let next = sequence::successor(seq)
        .ok_or_else(|| format!("overflow sentinel sequence {seq} is not valid"))?;
    if order == RowOrder::Gap {
        return Err(format!(
            "journal sequence violation: expected {expected}, found {seq}"
        ));
    }
    Ok(next)
}

}

#[path = "crates/vb_storage/src/snapshots.rs"]
mod snapshots {
fn validate_snapshot_read(
    envelope: &RecordEnvelope,
    run: vb_core::RunId,
    seq: EventSeq,
    snapshot: &RunSnapshot,
) -> Result<(), JournalError> {
    use crate::codec::sequence::{self, RowOrder};
    match sequence::judge(snapshot.run == run, seq.get(), snapshot.seq.get()) {
        RowOrder::WrongRun => Err(JournalError::WrongRun {
            expected: run,
            actual: snapshot.run,
        }),
        RowOrder::Gap => Err(JournalError::SequenceGap {
            expected: seq,
            actual: snapshot.seq,
        }),
        RowOrder::InOrder
            if !sequence::one_number(seq.get(), envelope.sequence, snapshot.seq.get()) =>
        {
            Err(JournalError::ReplayEnvelopeSequenceMismatch {
                run,
                envelope_seq: envelope.sequence,
                payload_seq: seq.get(),
            })
        }
        RowOrder::InOrder => Ok(()),
    }
}
}
#[path = "crates/vb_storage/src/journal/replay.rs"]
mod endpoint_replay_tail_in {
impl FjallJournal {
    fn replay_tail_in(
        &self,
        view: &fjall::Snapshot,
        run: vb_core::RunId,
        limit: EventReplayLimit,
    ) -> Result<Vec<JournalEvent>, JournalError> {
        let start = match self.latest_snapshot_in(view, run)? {
            Some(snapshot) => crate::codec::next_seq(snapshot.seq)?,
            None => EventSeq::ZERO,
        };
        self.events_for_run_from(view, run, start, limit)
    }
}
}
