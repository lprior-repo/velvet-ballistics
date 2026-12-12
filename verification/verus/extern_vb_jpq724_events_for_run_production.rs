#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

#[path = "production_inner/vb_jpq724_events_for_run_production_inner.rs"]
pub mod prod_src;

}
#[derive(Clone, Copy)]
pub struct RunId(pub u64);

impl RunId {
    pub const ZERO: Self = Self(0);

    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy)]
pub struct EventSeq(pub u64);

impl EventSeq {
    pub const ZERO: Self = Self(0);
    pub const MIN: Self = Self(0);
    pub const MAX: Self = Self(u64::MAX);

    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn get(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy)]
pub struct EventReplayLimit {
    pub max_events: usize,
}

impl EventReplayLimit {
    pub const DEFAULT: Self = Self { max_events: 65_536 };

    pub const fn new(max_events: usize) -> Option<Self> {
        if max_events == 0 {
            None
        } else {
            Some(Self { max_events })
        }
    }

    pub const fn max_events(self) -> usize {
        self.max_events
    }
}


#[derive(Clone, Copy)]
pub enum MirrorJournalError {
    SequenceOverflow,
    WrongRun {
        expected: RunId,
        actual: RunId,
    },
    SequenceGap {
        expected: EventSeq,
        actual: EventSeq,
    },
    BadMagic {
        found: u32,
    },
    PayloadDigestMismatch,
    PostcardDecodeFailed,
    TooManyEvents {
        run: RunId,
        limit: usize,
        observed: usize,
    },
    ReplayAllocationFailed {
        run: RunId,
        requested: usize,
    },
    UnexpectedEof,
}


#[derive(Clone, Copy)]
pub struct MirrorJournalEvent {
    pub run_id: RunId,
    pub seq: EventSeq,
    pub kind: u8,
}


pub struct MirrorJournal {
    pub events_per_run: Vec<Vec<MirrorJournalEvent>>,
    pub latest_snapshot_seq_for_run: Vec<Option<u64>>,
}

impl Clone for MirrorJournal {
    fn clone(&self) -> Self {
        MirrorJournal {
            events_per_run: self.events_per_run.clone(),
            latest_snapshot_seq_for_run: self.latest_snapshot_seq_for_run.clone(),
        }
    }
}

impl MirrorJournal {
    pub fn latest_snapshot_seq(&self, run: RunId) -> Option<u64> {
        let idx = run.get() as usize;
        if idx < self.latest_snapshot_seq_for_run.len() {
            self.latest_snapshot_seq_for_run[idx]
        } else {
            None
        }
    }

    pub fn events(&self, run: RunId) -> &[MirrorJournalEvent] {
        let idx = run.get() as usize;
        if idx < self.events_per_run.len() {
            &self.events_per_run[idx]
        } else {
            &[]
        }
    }
}


#[verifier::external]
pub fn production_codec_next_seq(seq: EventSeq) -> Result<EventSeq, MirrorJournalError> {
    match seq.get().checked_add(1) {
        Some(value) => Ok(EventSeq::new(value)),
        None => Err(MirrorJournalError::SequenceOverflow),
    }
}

#[verifier::external]
pub fn production_validate_replayed_event(
    run: RunId,
    expected: EventSeq,
    event: MirrorJournalEvent,
) -> Result<(), MirrorJournalError> {
    if event.run_id.0 != run.0 {
        return Err(MirrorJournalError::WrongRun {
            expected: run,
            actual: event.run_id,
        });
    }
    if event.seq.0 != expected.0 {
        return Err(MirrorJournalError::SequenceGap {
            expected,
            actual: event.seq,
        });
    }
    Ok(())
}

#[verifier::external]
pub fn production_latest_durable_snapshot_seq(journal: &MirrorJournal, run: RunId) -> Option<u64> {
    journal.latest_snapshot_seq(run)
}

#[verifier::external]
pub fn production_validate_replay_sequence(
    run: RunId,
    expected: Option<EventSeq>,
    event: MirrorJournalEvent,
) -> Result<Option<EventSeq>, MirrorJournalError> {
    let expected_seq = match expected {
        Some(seq) => seq,
        None => event.seq,
    };
    production_validate_replayed_event(run, expected_seq, event)?;
    let next = production_codec_next_seq(expected_seq)?;
    Ok(Some(next))
}

pub fn production_next_seq_view(seq: EventSeq) -> EventSeq {
    match seq.get().checked_add(1) {
        Some(value) => EventSeq::new(value),
        None => EventSeq::new(u64::MAX),
    }
}

pub fn expected_seq_view(expected: Option<EventSeq>) -> EventSeq {
    match expected {
        Some(s) => s,
        None => EventSeq::new(0),
    }
}

#[verifier::external]
pub fn production_events_for_run_from(
    journal: &MirrorJournal,
    run: RunId,
    start_seq: EventSeq,
    first_event: EventSeq,
    limit: EventReplayLimit,
) -> Result<Vec<MirrorJournalEvent>, MirrorJournalError> {
    let events = journal.events(run);
    let mut out = Vec::new();
    let mut expected = Some(first_event);
    let mut count: usize = 0;
    let start = start_seq.get();
    for event in events.iter() {
        if event.seq.get() < start {
            continue;
        }
        let next_expected = match production_validate_replay_sequence(run, expected, *event) {
            Ok(next) => next,
            Err(e) => return Err(e),
        };
        if out.len() >= limit.max_events() {
            return Err(MirrorJournalError::TooManyEvents {
                run,
                limit: limit.max_events(),
                observed: out.len(),
            });
        }
        out.push(*event);
        expected = next_expected;
        count = count + 1;
    }
    let _ = count;
    Ok(out)
}

#[verifier::external]
pub fn production_events_for_run(
    journal: &MirrorJournal,
    run: RunId,
) -> Result<Vec<MirrorJournalEvent>, MirrorJournalError> {
    let limit = EventReplayLimit::DEFAULT;
    let (start_seq, first_event) = match journal.latest_snapshot_seq(run) {
        Some(seq) => {
            let next = match production_codec_next_seq(EventSeq::new(seq)) {
                Ok(s) => s,
                Err(e) => return Err(e),
            };
            (next, next)
        }
        None => (EventSeq::ZERO, EventSeq::ZERO),
    };
    production_events_for_run_from(journal, run, start_seq, first_event, limit)
}

#[verifier::external]
pub fn production_classify_replay_push_len(
    current_len: usize,
    limit: EventReplayLimit,
) -> ReplayPushLimitDecision {
    let max_events = limit.max_events();
    let observed = match current_len.checked_add(1) {
        Some(v) => v,
        None => {
            return ReplayPushLimitDecision::TooMany {
                limit: max_events,
                observed: usize::MAX,
            };
        }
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

#[derive(Clone, Copy)]
pub enum ReplayPushLimitDecision {
    Accept { observed: usize },
    TooMany { limit: usize, observed: usize },
}
