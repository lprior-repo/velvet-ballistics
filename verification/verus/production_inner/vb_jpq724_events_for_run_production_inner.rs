//   - `next_seq`                    <- crates/vb_storage/src/codec/mod.rs:126-128
//   - `validate_replayed_event`     <- crates/vb_storage/src/codec/mod.rs:126-134
//   - `validate_replay_sequence`    <- crates/vb_storage/src/journal/replay.rs:119-131
//   - `events_for_run`              <- crates/vb_storage/src/journal/replay.rs:40-42
//   - `events_for_run_full`         <- crates/vb_storage/src/journal/replay.rs:44-49
//   - `events_for_run_bounded`      <- crates/vb_storage/src/journal/replay.rs:61-77
//   - `events_for_run_from`         <- crates/vb_storage/src/journal/replay.rs:88-116
//   - `latest_durable_snapshot_seq` <- crates/vb_storage/src/trimming/logic.rs:13-21
//   - `classify_replay_push_len`    <- crates/vb_storage/src/journal/replay.rs:18-37
// DRIFT POLICY: `crates/vb_storage/src/journal/replay.rs:40-131`
//   - `next_seq`                    <- crates/vb_storage/src/codec/mod.rs:126-128
//   - `validate_replayed_event`     <- crates/vb_storage/src/codec/mod.rs:130-141
//   - `validate_replay_sequence`    <- crates/vb_storage/src/journal/replay.rs:119-131
//   - `events_for_run`              <- crates/vb_storage/src/journal/replay.rs:40-42
//   - `events_for_run_full`         <- crates/vb_storage/src/journal/replay.rs:44-49
//   - `events_for_run_bounded`      <- crates/vb_storage/src/journal/replay.rs:61-77
//   - `events_for_run_from`         <- crates/vb_storage/src/journal/replay.rs:88-116
//   - `latest_durable_snapshot_seq` <- crates/vb_storage/src/trimming/logic.rs:13-21
//   - `classify_replay_push_len`    <- crates/vb_storage/src/journal/replay.rs:18-37
//   - `EventSeq`                    <- crates/vb_storage/src/types.rs:56-71
//   - `EventReplayLimit`            <- crates/vb_storage/src/journal/core.rs:8-26
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

use vstd::prelude::*;

verus! {

// `crates/vb_storage/src/types.rs:56`. Production is a u64 newtype;
#[derive(Clone, Copy)]
pub struct EventSeqStub(pub u64);

impl EventSeqStub {
    // `crates/vb_storage/src/types.rs:69`.
    pub const MAX: Self = Self(u64::MAX);

    // `crates/vb_storage/src/types.rs:67`.
    pub const ZERO: Self = Self(0);
}

// `crates/vb_storage/src/journal/core.rs:8-26`. Stub carries the
#[derive(Clone, Copy)]
pub struct EventReplayLimitStub {
    // Mirror of private production field `max_events: usize` at `crates/vb_storage/src/journal/core.rs:9`.
    pub max_events: usize,
}

// `crates/vb_storage/src/codec/mod.rs:126-128`. Returns Some(seq+1)
#[verifier::external]
pub fn next_seq_stub(seq: EventSeqStub) -> Option<EventSeqStub> {
    if seq.0 == u64::MAX {
        None
    } else {
        Some(EventSeqStub(seq.0 + 1))
    }
}

}
