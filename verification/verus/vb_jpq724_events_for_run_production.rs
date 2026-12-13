//       * events_for_run          (crates/vb_storage/src/journal/replay.rs:40-42, snapshot+tail
//       * events_for_run_bounded  (crates/vb_storage/src/journal/replay.rs:61-77, computes
//       * events_for_run_from     (crates/vb_storage/src/journal/replay.rs:88-118, range scan,
//       * validate_replay_sequence (crates/vb_storage/src/journal/replay.rs:137-149)
//       * push_replay_event       (crates/vb_storage/src/journal/replay.rs:151-175)
//       * classify_replay_push_len (crates/vb_storage/src/journal/replay.rs:18-37)
//       * next_seq                (codec/mod.rs:126-126)
//       * validate_replayed_event (codec/mod.rs:126-134)
//       * latest_durable_snapshot_seq (trimming/logic.rs:13-20)
use vstd::prelude::*;

verus! {

#[path = "extern_vb_jpq724_events_for_run_production.rs"]
mod production;

pub use production::{
    EventReplayLimit,
    EventSeq,
    MirrorJournal,
    MirrorJournalError,
    MirrorJournalEvent,
    ReplayPushLimitDecision,
    RunId,
};

pub struct SpecEventSeq {
    pub value: int,
}

impl SpecEventSeq {
    pub open spec fn value_valid(self) -> bool {
        self.value >= 0
    }

    pub open spec fn into_int(self) -> int {
        self.value
    }
}

pub struct SpecRunId {
    pub value: int,
}

impl SpecRunId {
    pub open spec fn value_valid(self) -> bool {
        self.value >= 0
    }
}

pub enum SpecJournalEventKind {
    RunAccepted,
    RunAdmission,
    StepStarted,
    StepSucceeded,
    ActionScheduled,
    ActionCompleted,
    ActionFailed,
    SlotWritten,
    WaitScheduled,
    AskScheduled,
    AskAnswered,
    RetryScheduled,
    RunCancelled,
    RunFinished,
    RunFailed,
    RunResumed,
    RunRetried,
    RunAnswered,
}

pub struct SpecJournalEvent {
    pub run_id: SpecRunId,
    pub seq: SpecEventSeq,
    pub kind: SpecJournalEventKind,
}

impl SpecJournalEvent {
    pub open spec fn run_id_valid(self) -> bool {
        self.run_id.value_valid()
    }

    pub open spec fn seq_valid(self) -> bool {
        self.seq.value_valid()
    }

    pub open spec fn well_formed(self) -> bool {
        &&& self.run_id_valid()
        &&& self.seq_valid()
    }
}

pub enum SpecJournalErrorKind {
    Fjall,
    Encode,
    KeyCapacity,
    DuplicateEvent,
    WriteLockPoisoned,
    QueueCapacity,
    QueueFull,
    QueueShutdown,
    WrongRun,
    SequenceGap,
    SequenceOverflow,
    BadMagic,
    UnsupportedSchemaVersion,
    MigrationRequired,
    UnknownRecordKind,
    RecordKindFamilyMismatch,
    PayloadDigestMismatch,
    PostcardDecodeFailed,
    PayloadTooLarge,
    TooManyEvents,
    ReplayAllocationFailed,
    StrictDurabilityFailed,
}

pub enum SpecSnapshotStatus {
    NoSnapshot,
    ValidSnapshot,
    BadMagic,
    PayloadDigestMismatch,
    PostcardDecodeFailed,
    WrongRun,
    WrongSeq,
}

pub open spec fn spec_next_seq(seq: SpecEventSeq, max_seq: int) -> Result<
    SpecEventSeq,
    SpecJournalErrorKind,
> {
    if seq.value < max_seq {
        Ok(SpecEventSeq { value: seq.value + 1 })
    } else {
        Err(SpecJournalErrorKind::SequenceOverflow)
    }
}

pub open spec fn snapshot_authority_result(
    status: SpecSnapshotStatus,
    snapshot_seq: SpecEventSeq,
    max_seq: int,
) -> Result<SpecEventSeq, SpecJournalErrorKind> {
    match status {
        SpecSnapshotStatus::NoSnapshot => Ok(SpecEventSeq { value: 0 }),
        SpecSnapshotStatus::ValidSnapshot => spec_next_seq(snapshot_seq, max_seq),
        SpecSnapshotStatus::BadMagic => Err(SpecJournalErrorKind::BadMagic),
        SpecSnapshotStatus::PayloadDigestMismatch => Err(
            SpecJournalErrorKind::PayloadDigestMismatch,
        ),
        SpecSnapshotStatus::PostcardDecodeFailed => Err(SpecJournalErrorKind::PostcardDecodeFailed),
        SpecSnapshotStatus::WrongRun => Err(SpecJournalErrorKind::WrongRun),
        SpecSnapshotStatus::WrongSeq => Err(SpecJournalErrorKind::SequenceGap),
    }
}

pub open spec fn spec_events_for_run_contract(
    run: SpecRunId,
    snapshot_status: SpecSnapshotStatus,
    snapshot_seq: SpecEventSeq,
    max_seq: int,
    result: Result<Seq<SpecJournalEvent>, SpecJournalErrorKind>,
) -> bool {
    match snapshot_authority_result(snapshot_status, snapshot_seq, max_seq) {
        Ok(start_seq) => spec_events_for_run_from_contract(run, start_seq, result),
        Err(error) => result == Err::<Seq<SpecJournalEvent>, SpecJournalErrorKind>(error),
    }
}

pub open spec fn spec_events_for_run_from_contract(
    run: SpecRunId,
    start_seq: SpecEventSeq,
    result: Result<Seq<SpecJournalEvent>, SpecJournalErrorKind>,
) -> bool {
    match result {
        Ok(events) => {
            &&& (forall|i: int|
                0 <= i && i < events.len() as int ==> #[trigger] events[i as int].run_id == run)
            &&& (events.len() as int > 0 ==> events[0].seq.value == start_seq.value)
            &&& (forall|i: int|
                0 <= i && i < events.len() as int - 1 ==> #[trigger] events[i as int].seq.value + 1
                    == events[(i + 1) as int].seq.value)
        },
        Err(_) => true,
    }
}

pub open spec fn spec_events_for_run_from_vec_contract(
    run: int,
    first_event_seq: int,
    limit_max: int,
    result: Result<Vec<MirrorJournalEvent>, MirrorJournalError>,
) -> bool {
    &&& (result matches Ok(_) ==> events_for_run_from_run_id_holds(run, result, limit_max))
    &&& (result matches Ok(_) ==> events_for_run_from_seq_contiguous(result))
    &&& (result matches Ok(_) ==> events_for_run_from_first_matches(result, first_event_seq))
    &&& (result matches Ok(_) ==> events_for_run_from_limit_bound(result, limit_max))
}

pub open spec fn events_for_run_from_run_id_holds(
    run: int,
    result: Result<Vec<MirrorJournalEvent>, MirrorJournalError>,
    limit_max: int,
) -> bool {
    match result {
        Ok(events) => forall|i: int|
            #![trigger events@[i].run_id.0 as int]
            0 <= i && i < events@.len() ==> events@[i].run_id.0 as int == run,
        Err(_) => true,
    }
}

pub open spec fn events_for_run_from_seq_contiguous(
    result: Result<Vec<MirrorJournalEvent>, MirrorJournalError>,
) -> bool {
    match result {
        Ok(events) => forall|i: int|
            #![trigger events@[i].seq.0 as int]
            0 <= i && i < events@.len() as int - 1 ==> events@[i].seq.0 as int + 1 == events@[((i
                + 1) as nat) as int].seq.0 as int,
        Err(_) => true,
    }
}

pub open spec fn events_for_run_from_first_matches(
    result: Result<Vec<MirrorJournalEvent>, MirrorJournalError>,
    first_event_seq: int,
) -> bool {
    match result {
        Ok(events) => events@.len() > 0 ==> events@[0].seq.0 as int == first_event_seq,
        Err(_) => true,
    }
}

pub open spec fn events_for_run_from_limit_bound(
    result: Result<Vec<MirrorJournalEvent>, MirrorJournalError>,
    limit_max: int,
) -> bool {
    match result {
        Ok(events) => events@.len() <= limit_max,
        Err(_) => true,
    }
}

pub open spec fn spec_events_for_run_vec_contract(
    run: int,
    snapshot_seq: Option<int>,
    result: Result<Vec<MirrorJournalEvent>, MirrorJournalError>,
) -> bool {
    &&& ((snapshot_seq.is_some() && result matches Ok(_)) ==> events_for_run_after_snapshot(
        run,
        snapshot_seq.unwrap(),
        result,
    ))
    &&& ((snapshot_seq.is_none() && result matches Ok(_)) ==> events_for_run_no_snapshot(
        run,
        result,
    ))
    &&& (result matches Err(_) ==> true)
}

pub open spec fn events_for_run_no_snapshot(
    run: int,
    result: Result<Vec<MirrorJournalEvent>, MirrorJournalError>,
) -> bool {
    &&& events_for_run_from_run_id_holds(run, result, 0)
    &&& events_for_run_from_seq_contiguous(result)
}

pub open spec fn events_for_run_after_snapshot(
    run: int,
    snapshot_seq: int,
    result: Result<Vec<MirrorJournalEvent>, MirrorJournalError>,
) -> bool {
    let start = snapshot_seq + 1;
    &&& events_for_run_from_run_id_holds(run, result, 0)
    &&& events_for_run_from_seq_contiguous(result)
    &&& events_for_run_from_first_matches(result, start)
    &&& (match result {
        Ok(events) => forall|i: int|
            #![trigger events@[i].seq.0 as int]
            0 <= i && i < events@.len() ==> events@[i].seq.0 as int >= start,
        Err(_) => true,
    })
}

pub open spec fn production_next_seq_view(seq: EventSeq) -> EventSeq {
    if seq.0 < u64::MAX as int {
        EventSeq((seq.0 + 1) as u64)
    } else {
        EventSeq(u64::MAX)
    }
}

pub open spec fn spec_latest_snapshot_seq_view(journal: &MirrorJournal, run: RunId) -> Option<u64> {
    let idx = run.0 as int;
    if 0 <= idx && idx < journal.latest_snapshot_seq_for_run@.len() {
        journal.latest_snapshot_seq_for_run@[idx as int]
    } else {
        None
    }
}

// crates/vb_storage/src/journal/replay.rs:142-145.
pub open spec fn spec_expected_seq_view(expected: Option<EventSeq>) -> EventSeq {
    match expected {
        Some(s) => s,
        None => EventSeq(0),
    }
}

// `crates/vb_storage/src/codec/mod.rs:126-126`.
pub assume_specification[ production::production_codec_next_seq ](seq: EventSeq) -> (result: Result<
    EventSeq,
    MirrorJournalError,
>)
    ensures
        match result {
            Ok(next) => next.0 as int == seq.0 as int + 1,
            Err(MirrorJournalError::SequenceOverflow) => seq.0 as int == u64::MAX as int,
            Err(_) => false,
        },
;

// `crates/vb_storage/src/codec/mod.rs:126-134`.
pub assume_specification[ production::production_validate_replayed_event ](
    run: RunId,
    expected: EventSeq,
    event: MirrorJournalEvent,
) -> (result: Result<(), MirrorJournalError>)
    ensures
        match result {
            Ok(_) => event.run_id.0 == run.0 && event.seq.0 == expected.0,
            Err(MirrorJournalError::WrongRun { expected: e, actual: a }) => e.0 == run.0 && a.0
                == event.run_id.0 && event.seq.0 == expected.0,
            Err(MirrorJournalError::SequenceGap { expected: e, actual: a }) => event.run_id.0
                == run.0 && e.0 == expected.0 && a.0 == event.seq.0,
            Err(_) => false,
        },
;

// `crates/vb_storage/src/trimming/logic.rs:13-20`.
pub assume_specification[ production::production_latest_durable_snapshot_seq ](
    journal: &MirrorJournal,
    run: RunId,
) -> (result: Option<u64>)
    ensures
        result == spec_latest_snapshot_seq_view(journal, run),
;

// `crates/vb_storage/src/journal/replay.rs:137-149`.
pub assume_specification[ production::production_validate_replay_sequence ](
    run: RunId,
    expected: Option<EventSeq>,
    event: MirrorJournalEvent,
) -> (result: Result<Option<EventSeq>, MirrorJournalError>)
    ensures
        match result {
            Ok(next) => {
                let expected_seq: EventSeq = match expected {
                    Some(s) => s,
                    None => event.seq,
                };
                event.run_id.0 == run.0 && event.seq.0 == expected_seq.0 && next == Some(
                    production_next_seq_view(expected_seq),
                )
            },
            Err(MirrorJournalError::WrongRun { expected: e, actual: a }) => e.0 == run.0 && a.0
                == event.run_id.0 && event.run_id.0 != run.0,
            Err(MirrorJournalError::SequenceGap { expected: e, actual: a }) => event.run_id.0
                == run.0 && e.0 == spec_expected_seq_view(expected).0 && a.0 == event.seq.0
                && event.seq.0 != spec_expected_seq_view(expected).0,
            Err(_) => false,
        },
;

// `crates/vb_storage/src/journal/replay.rs:88-118`.
pub assume_specification[ production::production_events_for_run_from ](
    journal: &MirrorJournal,
    run: RunId,
    start_seq: EventSeq,
    first_event: EventSeq,
    limit: EventReplayLimit,
) -> (result: Result<Vec<MirrorJournalEvent>, MirrorJournalError>)
    ensures
        spec_events_for_run_from_vec_contract(
            run.0 as int,
            first_event.0 as int,
            limit.max_events as int,
            result,
        ),
;

// `crates/vb_storage/src/journal/replay.rs:40-42, 61-77`.
pub assume_specification[ production::production_events_for_run ](
    journal: &MirrorJournal,
    run: RunId,
) -> (result: Result<Vec<MirrorJournalEvent>, MirrorJournalError>)
    ensures
        spec_events_for_run_vec_contract(
            run.0 as int,
            match spec_latest_snapshot_seq_view(journal, run) {
                Some(s) => Some(s as int),
                None => None,
            },
            result,
        ),
;

// `crates/vb_storage/src/journal/replay.rs:18-37`.
pub assume_specification[ production::production_classify_replay_push_len ](
    current_len: usize,
    limit: EventReplayLimit,
) -> (decision: ReplayPushLimitDecision)
    ensures
        match decision {
            ReplayPushLimitDecision::Accept { observed } => observed == current_len + 1 && (
            observed as int) <= limit.max_events as int,
            ReplayPushLimitDecision::TooMany { limit: l, observed } => l == limit.max_events as int
                && (observed as int) > limit.max_events as int,
        },
;

pub fn witness_codec_next_seq(seq: EventSeq) -> (result: Result<EventSeq, MirrorJournalError>)
    ensures
        match result {
            Ok(next) => next.0 as int == seq.0 as int + 1,
            Err(MirrorJournalError::SequenceOverflow) => seq.0 as int == u64::MAX as int,
            Err(_) => false,
        },
{
    production::production_codec_next_seq(seq)
}

pub fn witness_validate_replayed_event(
    run: RunId,
    expected: EventSeq,
    event: MirrorJournalEvent,
) -> (result: Result<(), MirrorJournalError>)
    ensures
        match result {
            Ok(_) => event.run_id.0 == run.0 && event.seq.0 == expected.0,
            Err(MirrorJournalError::WrongRun { expected: e, actual: a }) => e.0 == run.0 && a.0
                == event.run_id.0,
            Err(MirrorJournalError::SequenceGap { expected: e, actual: a }) => e.0 == expected.0
                && a.0 == event.seq.0,
            Err(_) => false,
        },
{
    production::production_validate_replayed_event(run, expected, event)
}

pub fn witness_latest_durable_snapshot_seq(journal: &MirrorJournal, run: RunId) -> (result: Option<
    u64,
>)
    ensures
        result == spec_latest_snapshot_seq_view(journal, run),
{
    production::production_latest_durable_snapshot_seq(journal, run)
}

pub fn witness_events_for_run_from(
    journal: &MirrorJournal,
    run: RunId,
    start_seq: EventSeq,
    first_event: EventSeq,
    limit: EventReplayLimit,
) -> (result: Result<Vec<MirrorJournalEvent>, MirrorJournalError>)
    ensures
        spec_events_for_run_from_vec_contract(
            run.0 as int,
            first_event.0 as int,
            limit.max_events as int,
            result,
        ),
{
    production::production_events_for_run_from(journal, run, start_seq, first_event, limit)
}

pub fn witness_events_for_run(journal: &MirrorJournal, run: RunId) -> (result: Result<
    Vec<MirrorJournalEvent>,
    MirrorJournalError,
>)
    ensures
        spec_events_for_run_vec_contract(
            run.0 as int,
            match spec_latest_snapshot_seq_view(journal, run) {
                Some(s) => Some(s as int),
                None => None,
            },
            result,
        ),
{
    production::production_events_for_run(journal, run)
}

pub fn witness_classify_replay_push_len(current_len: usize, limit: EventReplayLimit) -> (decision:
    ReplayPushLimitDecision)
    ensures
        match decision {
            ReplayPushLimitDecision::Accept { observed } => observed == current_len + 1 && (
            observed as int) <= limit.max_events as int,
            ReplayPushLimitDecision::TooMany { limit: l, observed } => l == limit.max_events as int
                && (observed as int) > limit.max_events as int,
        },
{
    production::production_classify_replay_push_len(current_len, limit)
}

pub proof fn proof_events_for_run_from_strict_ordering(
    run: SpecRunId,
    start_seq: SpecEventSeq,
    events: Seq<SpecJournalEvent>,
)
    requires
        spec_events_for_run_from_contract(run, start_seq, Ok(events)),
        events.len() as int >= 2,
    ensures
        (forall|i: int|
            0 <= i && i < events.len() as int - 1 ==> #[trigger] events[i as int].seq.value
                < events[(i + 1) as int].seq.value),
{
    reveal(spec_events_for_run_from_contract);
}

pub proof fn proof_events_for_run_from_run_preserved(
    run: SpecRunId,
    start_seq: SpecEventSeq,
    events: Seq<SpecJournalEvent>,
)
    requires
        spec_events_for_run_from_contract(run, start_seq, Ok(events)),
    ensures
        forall|i: int|
            0 <= i && i < events.len() as int ==> #[trigger] events[i as int].run_id == run,
{
    assert_forall_by(
        |i: int|
            {
                requires(0 <= i && i < events.len() as int);
                ensures(#[trigger] events[i as int].run_id == run);
                reveal(spec_events_for_run_from_contract);
            },
    );
}

pub proof fn proof_events_for_run_from_first_event_matches_start(
    run: SpecRunId,
    start_seq: SpecEventSeq,
    events: Seq<SpecJournalEvent>,
)
    requires
        spec_events_for_run_from_contract(run, start_seq, Ok(events)),
        events.len() as int > 0,
    ensures
        events[0].seq.value == start_seq.value,
{
    reveal(spec_events_for_run_from_contract);
}

pub proof fn proof_events_for_run_subsumes_events_for_run_from(
    run: SpecRunId,
    snapshot_status: SpecSnapshotStatus,
    snapshot_seq: SpecEventSeq,
    max_seq: int,
    start_seq: SpecEventSeq,
    events: Seq<SpecJournalEvent>,
)
    requires
        snapshot_authority_result(snapshot_status, snapshot_seq, max_seq) == Ok::<
            SpecEventSeq,
            SpecJournalErrorKind,
        >(start_seq),
        spec_events_for_run_from_contract(run, start_seq, Ok(events)),
    ensures
        spec_events_for_run_contract(run, snapshot_status, snapshot_seq, max_seq, Ok(events)),
{
    reveal(spec_events_for_run_from_contract);
    reveal(spec_events_for_run_contract);
    reveal(snapshot_authority_result);
}

pub proof fn proof_events_for_run_propagates_snapshot_error(
    run: SpecRunId,
    snapshot_status: SpecSnapshotStatus,
    snapshot_seq: SpecEventSeq,
    max_seq: int,
    error: SpecJournalErrorKind,
)
    requires
        snapshot_authority_result(snapshot_status, snapshot_seq, max_seq) == Err::<
            SpecEventSeq,
            SpecJournalErrorKind,
        >(error),
    ensures
        spec_events_for_run_contract(run, snapshot_status, snapshot_seq, max_seq, Err(error)),
{
    reveal(spec_events_for_run_contract);
    reveal(snapshot_authority_result);
}

}
fn main() {}
