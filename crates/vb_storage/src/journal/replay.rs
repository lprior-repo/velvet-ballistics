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
        let (start_seq, first_event) = match self.latest_durable_snapshot_seq(run)? {
            Some(seq) => {
                if self.snapshot(run, seq)?.is_none() {
                    return Err(JournalError::UnexpectedEof);
                }
                let tail_start = crate::codec::next_seq(seq)?;
                (tail_start, tail_start)
            }
            None => (EventSeq::new(0), EventSeq::new(0)),
        };
        self.events_for_run_from(run, start_seq, first_event, limit)
    }

    pub fn events_for_run_full_bounded(
        &self,
        run: vb_core::RunId,
        limit: EventReplayLimit,
    ) -> Result<Vec<JournalEvent>, JournalError> {
        let start = EventSeq::new(0);
        self.events_for_run_from(run, start, start, limit)
    }

    pub(crate) fn events_for_run_from(
        &self,
        run: vb_core::RunId,
        start_seq: EventSeq,
        first_event: EventSeq,
        limit: EventReplayLimit,
    ) -> Result<Vec<JournalEvent>, JournalError> {
        let mut replay = Vec::new();
        let mut expected = Some(first_event);
        let start_key = run_event_key(run, start_seq)?;
        let run_prefix = run_prefix_key(run)?;
        let snap = self.database.snapshot();

        for item in snap.range(&self.events, start_key..) {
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
