use crate::{
    codec::decode_journal_event,
    constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES},
    error::JournalError,
    events::JournalEvent,
    journal::{EventReplayLimit, FjallJournal},
    keys::{decode_run_event_key, run_event_key, run_prefix_key},
    types::EventSeq,
};
use fjall::Readable;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReplayPushLimitDecision {
    Accept { observed: usize },
    TooMany { limit: usize, observed: usize },
}

pub(crate) fn classify_replay_push_len(
    current_len: usize,
    limit: EventReplayLimit,
) -> ReplayPushLimitDecision {
    let max_events = limit.max_events();
    let Some(observed) = current_len.checked_add(1) else {
        return ReplayPushLimitDecision::TooMany {
            limit: max_events,
            observed: usize::MAX,
        };
    };
    if observed > max_events {
        ReplayPushLimitDecision::TooMany {
            limit: max_events,
            observed,
        }
    } else {
        ReplayPushLimitDecision::Accept { observed }
    }
}

impl FjallJournal {
    pub fn events_for_run(&self, run: vb_core::RunId) -> Result<Vec<JournalEvent>, JournalError> {
        self.events_for_run_bounded(run, EventReplayLimit::DEFAULT)
    }

    pub fn events_for_run_full(
        &self,
        run: vb_core::RunId,
    ) -> Result<Vec<JournalEvent>, JournalError> {
        self.events_for_run_full_bounded(run, EventReplayLimit::DEFAULT)
    }

    pub fn lifecycle_events(&self, run: vb_core::RunId) -> Result<Vec<JournalEvent>, JournalError> {
        let view = self.database.snapshot();
        let snapshot = self.latest_snapshot_in(&view, run)?;
        let events =
            self.events_for_run_from(&view, run, EventSeq::ZERO, EventReplayLimit::DEFAULT)?;
        if let Some(snapshot) = snapshot {
            let expected =
                u64::try_from(events.len()).map_err(|_| JournalError::SequenceOverflow)?;
            if snapshot.seq.get() >= expected {
                return Err(JournalError::SequenceGap {
                    expected: EventSeq::new(expected),
                    actual: crate::codec::next_seq(snapshot.seq)?,
                });
            }
        }
        Ok(events)
    }

    pub fn get_event_bytes(
        &self,
        run: vb_core::RunId,
        seq: EventSeq,
    ) -> Result<Option<Vec<u8>>, JournalError> {
        let key = run_event_key(run, seq)?;
        let result: Result<Option<fjall::Slice>, fjall::Error> = self.events.get(key);
        Ok(result?.map(|s| s.to_vec()))
    }

    pub fn events_for_run_bounded(
        &self,
        run: vb_core::RunId,
        limit: EventReplayLimit,
    ) -> Result<Vec<JournalEvent>, JournalError> {
        let view = self.database.snapshot();
        self.replay_tail_in(&view, run, limit)
    }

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

    pub fn events_for_run_full_bounded(
        &self,
        run: vb_core::RunId,
        limit: EventReplayLimit,
    ) -> Result<Vec<JournalEvent>, JournalError> {
        let view = self.database.snapshot();
        self.events_for_run_from(&view, run, EventSeq::ZERO, limit)
    }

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
    if key_seq.get() == envelope_seq && key_seq == event.seq() {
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

fn push_replay_event(
    replay: &mut Vec<JournalEvent>,
    run: vb_core::RunId,
    limit: EventReplayLimit,
    event: JournalEvent,
) -> Result<(), JournalError> {
    let observed = match classify_replay_push_len(replay.len(), limit) {
        ReplayPushLimitDecision::Accept { observed } => observed,
        ReplayPushLimitDecision::TooMany { limit, observed } => {
            return Err(JournalError::TooManyEvents {
                run,
                limit,
                observed,
            });
        }
    };
    replay
        .try_reserve(1)
        .map_err(|_| JournalError::ReplayAllocationFailed {
            run,
            requested: observed,
        })?;
    replay.push(event);
    Ok(())
}

#[cfg(test)]
#[path = "replay/push_limit_tests.rs"]
mod push_limit_tests;

#[cfg(test)]
mod view_tests {
    use super::*;
    use crate::RunSnapshot;
    use vb_core::{RunId, StepIdx, WorkflowDigest};

    #[test]
    fn tail_replay_uses_pinned_snapshot_key_value_and_events() -> crate::test_assertions::TestResult
    {
        let dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(&dir, None)?;
        let run = RunId::new(71);
        let snapshot = RunSnapshot {
            run,
            seq: EventSeq::ZERO,
            workflow: WorkflowDigest::from_bytes([0x11; 32]),
            slots: vec![],
            taint: vec![],
        };
        let first = JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(1),
            step: StepIdx::new(0),
            attempt: 1,
        };
        journal.put_snapshot(&snapshot)?;
        journal.append_strict(&first)?;
        let view = journal.database.snapshot();

        // All three independently read pieces have changed in the live view.
        journal
            .run_snapshot
            .insert(crate::keys::run_snapshot_key(run, snapshot.seq)?, [0u8])?;
        let next_snapshot = RunSnapshot {
            seq: first.seq(),
            ..snapshot
        };
        journal.put_snapshot(&next_snapshot)?;
        let second = JournalEvent::StepStarted {
            run,
            seq: EventSeq::new(2),
            step: StepIdx::new(1),
            attempt: 1,
        };
        journal.append_strict(&second)?;

        check_assert_eq!(
            journal.replay_tail_in(&view, run, EventReplayLimit::DEFAULT)?,
            vec![first]
        );
        check_assert_eq!(journal.events_for_run(run)?, vec![second]);
        Ok(())
    }

    #[test]
    fn tail_replay_propagates_malformed_latest_snapshot_key() -> crate::test_assertions::TestResult
    {
        let dir = tempfile::tempdir()?;
        let journal = FjallJournal::open(&dir, None)?;
        let run = RunId::new(72);
        journal
            .run_snapshot
            .insert(crate::trimming::helpers::snapshot_prefix_key(run), [0u8])?;
        check_condition!(matches!(journal.events_for_run(run),
            Err(JournalError::Trim(inner)) if matches!(*inner, crate::TrimError::IncompleteTrim { deleted_count: 0 })
        ));
        Ok(())
    }
}
