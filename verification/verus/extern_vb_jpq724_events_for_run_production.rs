//       * events_for_run          (crates/vb_storage/src/journal/replay.rs:40-42)
//       * events_for_run_full     (crates/vb_storage/src/journal/replay.rs:44-49)
//       * events_for_run_bounded  (crates/vb_storage/src/journal/replay.rs:61-77)
//       * events_for_run_full_bounded (crates/vb_storage/src/journal/replay.rs:79-86)
//       * events_for_run_from     (crates/vb_storage/src/journal/replay.rs:88-118)
//       * validate_replay_sequence (crates/vb_storage/src/journal/replay.rs:137-149)
//       * next_seq                (crates/vb_storage/src/codec/mod.rs:146-151)
//       * validate_replayed_event (crates/vb_storage/src/codec/mod.rs:153-171)
//       * latest_durable_snapshot_seq (crates/vb_storage/src/trimming/logic.rs:13-20)
//       * the FjallJournal struct itself (crates/vb_storage/src/journal/core.rs:36-51)
//   1. `crates/vb_storage/src/journal/replay.rs:1-10` has `use crate::{codec::decode_journal_event,
//   2. `codec/mod.rs:126-134` is reachable via `#[path]` only after
//   3. `trimming/logic.rs:1-9` references `fjall::Readable` and the
//   4. `crates/vb_storage/src/events/event.rs:2-8` imports `vb_core::UtcTimestamp` and `vb_core::ActionId`.
//   - `RunId`                            <- crates/vb_core/src/ids/mod.rs
//   - `EventSeq`                         <- crates/vb_storage/src/types.rs:56
//   - `EventReplayLimit`                 <- crates/vb_storage/src/journal/core.rs:15-17
//   - `MirrorJournalError`               <- crates/vb_storage/src/error/mod.rs:19-204
//   - `MirrorJournalEvent`               <- crates/vb_storage/src/events/event.rs:19-217
//                                          `FjallJournal` (crates/vb_storage/src/journal/core.rs:36-51)
//   - `next_seq`                         <- crates/vb_storage/src/codec/mod.rs:146-151
//   - `production_validate_replayed_event`
//                                       <- crates/vb_storage/src/codec/mod.rs:153-171
//   - `production_latest_durable_snapshot_seq`
//                                       <- crates/vb_storage/src/trimming/logic.rs:13-20
//   - `production_events_for_run`        <- crates/vb_storage/src/journal/replay.rs:40-42,61-77
//   - `production_events_for_run_from`   <- crates/vb_storage/src/journal/replay.rs:88-118
//   - `production_validate_replay_sequence`
//                                       <- crates/vb_storage/src/journal/replay.rs:137-149
//   - `production_classify_replay_push_len`
//                                       <- crates/vb_storage/src/journal/replay.rs:18-37
//                       limit guard at crates/vb_storage/src/journal/replay.rs:151-175)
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

// `crates/vb_storage/src/types.rs:54`. Production stores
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

// `crates/vb_storage/src/journal/core.rs:18-20`. The replay limit
// gates the per-call event collection bound at crates/vb_storage/src/journal/replay.rs:112.
#[derive(Clone, Copy)]
pub struct EventReplayLimit {
    pub max_events: usize,
}

impl EventReplayLimit {
    // Mirror of `EventReplayLimit::DEFAULT` (crates/vb_storage/src/journal/core.rs:13 = 65_536).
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


// `crates/vb_storage/src/error/mod.rs:19-204`. Only the variants
// `WrongRun` <- crates/vb_storage/src/error/mod.rs:45
// `SequenceGap` <- crates/vb_storage/src/error/mod.rs:47-50
// `BadMagic` <- crates/vb_storage/src/error/mod.rs:70
//       <- crates/vb_storage/src/error/mod.rs:161-165
//       <- crates/vb_storage/src/error/mod.rs:167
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


// `crates/vb_storage/src/events/event.rs:19-217`. Production's enum has
#[derive(Clone, Copy)]
pub struct MirrorJournalEvent {
    pub run_id: RunId,
    pub seq: EventSeq,
    pub kind: u8,
}


// `FjallJournal` `crates/vb_storage/src/journal/core.rs:27-50`. Only the storage
//      trimming/logic.rs:13-20)
pub struct MirrorJournal {
    // Fjall `events` keyspace queried at crates/vb_storage/src/journal/replay.rs:101 via
    pub events_per_run: Vec<Vec<MirrorJournalEvent>>,
    // `latest_durable_snapshot_seq` (trimming/logic.rs:13-20).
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
    // `trimming/logic.rs:13-20`. Returns `None` when no snapshot
    pub fn latest_snapshot_seq(&self, run: RunId) -> Option<u64> {
        let idx = run.get() as usize;
        if idx < self.latest_snapshot_seq_for_run.len() {
            self.latest_snapshot_seq_for_run[idx]
        } else {
            None
        }
    }

    // production range-scan at crates/vb_storage/src/journal/replay.rs:101. Returns an empty
    pub fn events(&self, run: RunId) -> &[MirrorJournalEvent] {
        let idx = run.get() as usize;
        if idx < self.events_per_run.len() {
            &self.events_per_run[idx]
        } else {
            &[]
        }
    }
}


// `decode_journal_event` `crates/vb_storage/src/codec/mod.rs:126-128`.
#[verifier::external]
pub fn production_codec_next_seq(seq: EventSeq) -> Result<EventSeq, MirrorJournalError> {
    match seq.get().checked_add(1) {
        Some(value) => Ok(EventSeq::new(value)),
        None => Err(MirrorJournalError::SequenceOverflow),
    }
}

// `crates/vb_storage/src/codec/mod.rs:126-134`.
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

// at `crates/vb_storage/src/trimming/logic.rs:13-20`. Returns the
#[verifier::external]
pub fn production_latest_durable_snapshot_seq(journal: &MirrorJournal, run: RunId) -> Option<u64> {
    journal.latest_snapshot_seq(run)
}

// `crates/vb_storage/src/journal/replay.rs:137-149`.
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

// `crates/vb_storage/src/journal/replay.rs:88-118`. Pure range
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

// `crates/vb_storage/src/journal/replay.rs:40-42, 61-77`. The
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

// `crates/vb_storage/src/journal/replay.rs:18-37`. Returns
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

// `crates/vb_storage/src/journal/replay.rs:13-16`. Field shapes
#[derive(Clone, Copy)]
pub enum ReplayPushLimitDecision {
    Accept { observed: usize },
    TooMany { limit: usize, observed: usize },
}
