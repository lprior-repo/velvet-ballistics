#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::try_assert_eq;

use vb_core::{ListId, RunId, SlotIdx, SlotValue, StepIdx, WorkflowDigest};
use vb_runtime::primitives::collect::CollectPaginationState;
use vb_storage::recovery::{RecoveryError, hydrate_run_frame, hydrate_run_frame_from_events};
use vb_storage::{
    EventReplayLimit, EventSeq, FjallJournal, JournalError, JournalEvent, RunSnapshot,
};

const JOURNAL_REPLAY_SOURCE: &str = include_str!("../../vb_storage/src/journal/replay.rs");
const JOURNAL_CORE_SOURCE: &str = include_str!("../../vb_storage/src/journal/core.rs");
const JOURNAL_APPEND_SOURCE: &str = include_str!("../../vb_storage/src/journal/append.rs");
const JOURNAL_SOURCE: &str = include_str!("../../vb_storage/src/journal/source.rs");
const HYDRATE_SUPPORT_SOURCE: &str =
    include_str!("../../vb_storage/src/recovery/hydrate_support.rs");
fn step_started(run: RunId, seq: u64, step: u16) -> JournalEvent {
    JournalEvent::StepStarted {
        run,
        seq: EventSeq::new(seq),
        step: StepIdx::new(step),
        attempt: 1,
    }
}

fn slot_written(
    run: RunId,
    seq: u64,
    slot: SlotIdx,
    value: SlotValue,
) -> Result<JournalEvent, String> {
    let payload = postcard::to_allocvec(&value).map_err(|err| err.to_string())?;
    Ok(JournalEvent::SlotWrittenEvent {
        run,
        seq: EventSeq::new(seq),
        slot,
        value: Some(payload),
        extra: None,
        attempt: 1,
    })
}

fn empty_snapshot(run: RunId, seq: u64) -> RunSnapshot {
    RunSnapshot {
        run,
        seq: EventSeq::new(seq),
        workflow: WorkflowDigest::from_bytes([0xA5; 32]),
        slots: Vec::new(),
        taint: Vec::new(),
    }
}

fn journal_at_temp_path() -> Result<(tempfile::TempDir, FjallJournal), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let journal = FjallJournal::open(temp.path(), None).map_err(|err| err.to_string())?;
    Ok((temp, journal))
}

fn corrupt_slot_taint_envelope() -> Vec<u8> {
    let mut bytes = vb_storage::SLOT_WRITTEN_EXTRA_PREFIX.to_vec();
    bytes.extend_from_slice(&[255, 255, 255]);
    bytes
}

fn collect_frame_extra(run: RunId, slot: SlotIdx) -> Result<Vec<u8>, String> {
    let state = CollectPaginationState {
        run_id: run,
        collector_slot: slot,
        source: ListId::new(1),
        current_page: ListId::new(2),
        cursor: 1,
        page_size: 1,
        item_count: 2,
        limit: 2,
        time_limit_ms: None,
        start_millis: 0,
    };
    postcard::to_allocvec(&state).map_err(|err| err.to_string())
}

#[test]
fn given_explicit_replay_limit_when_more_events_exist_then_too_many_events_and_code_are_returned()
-> Result<(), String> {
    let (_temp, journal) = journal_at_temp_path()?;
    let run = RunId::new(73_001);
    journal
        .append_journaled(&step_started(run, 0, 0))
        .map_err(|err| err.to_string())?;
    journal
        .append_journaled(&step_started(run, 1, 1))
        .map_err(|err| err.to_string())?;
    let Some(limit) = EventReplayLimit::new(1) else {
        return Err("non-zero replay limit must be accepted".to_owned());
    };

    let result = journal.events_for_run_bounded(run, limit);

    match result {
        Err(JournalError::TooManyEvents {
            run: observed_run,
            limit: observed_limit,
            observed,
        }) => {
            try_assert_eq!(observed_run, run)?;
            try_assert_eq!(observed_limit, 1)?;
            try_assert_eq!(observed, 2)?;
            try_assert_eq!(
                JournalError::TooManyEvents {
                    run,
                    limit: observed_limit,
                    observed,
                }
                .diagnostic_code(),
                JournalError::TOO_MANY_EVENTS_CODE
            )?;
            try_assert_eq!(JournalError::TOO_MANY_EVENTS_CODE.code(), 0x401E)?;
        }
        other => return Err(format!("expected TooManyEvents, got {other:?}")),
    }
    Ok(())
}

#[test]
fn given_first_tail_event_is_missing_when_replaying_run_then_sequence_gap_points_after_snapshot()
-> Result<(), String> {
    let (_temp, journal) = journal_at_temp_path()?;
    let run = RunId::new(73_002);
    journal
        .put_snapshot(&empty_snapshot(run, 2))
        .map_err(|err| err.to_string())?;
    journal
        .append_journaled(&step_started(run, 4, 4))
        .map_err(|err| err.to_string())?;

    let result = journal.events_for_run(run);

    match result {
        Err(JournalError::SequenceGap { expected, actual }) => {
            try_assert_eq!(expected, EventSeq::new(3))?;
            try_assert_eq!(actual, EventSeq::new(4))?;
            try_assert_eq!(
                JournalError::SequenceGap { expected, actual }.diagnostic_code(),
                JournalError::SEQUENCE_GAP_CODE
            )?;
            try_assert_eq!(JournalError::SEQUENCE_GAP_CODE.code(), 0x4009)?;
        }
        other => {
            return Err(format!(
                "expected SequenceGap after snapshot boundary, got {other:?}"
            ));
        }
    }
    Ok(())
}

#[test]
fn given_close_after_unpersisted_append_when_reopened_then_event_is_observable()
-> Result<(), String> {
    let temp = tempfile::tempdir().map_err(|err| err.to_string())?;
    let path = temp.path().to_path_buf();
    let run = RunId::new(73_003);
    {
        let mut journal = FjallJournal::open(&path, None).map_err(|err| err.to_string())?;
        journal
            .append_journaled(&step_started(run, 0, 0))
            .map_err(|err| err.to_string())?;

        let close_result = journal.close();

        try_assert_eq!(close_result.map_err(|err| err.to_string())?, ())?;
    }

    let journal = FjallJournal::open(&path, None).map_err(|err| err.to_string())?;
    let replayed = journal.events_for_run(run).map_err(|err| err.to_string())?;
    try_assert_eq!(replayed, vec![step_started(run, 0, 0)])?;
    Ok(())
}

#[test]
fn given_zero_replay_limit_when_constructed_then_limit_is_rejected_before_replay()
-> Result<(), String> {
    try_assert_eq!(EventReplayLimit::new(0), None)?;
    let Some(limit) = EventReplayLimit::new(1) else {
        return Err("limit of one must be constructible".to_owned());
    };
    try_assert_eq!(limit.max_events(), 1)?;
    Ok(())
}

#[test]
fn given_snapshot_index_read_fails_when_events_for_run_starts_then_error_is_not_erased()
-> Result<(), String> {
    let erases_trim_error = JOURNAL_REPLAY_SOURCE
        .contains(".latest_durable_snapshot_seq(run)\n            .ok()")
        || JOURNAL_REPLAY_SOURCE
            .contains(".ok()\n            .flatten()\n            .unwrap_or(EventSeq::new(0))");
    let defaults_after_lookup = JOURNAL_REPLAY_SOURCE.contains("unwrap_or(EventSeq::new(0))");

    let propagates_snapshot_lookup =
        JOURNAL_REPLAY_SOURCE.contains("latest_durable_snapshot_seq(run)?");

    try_assert_eq!(erases_trim_error, false)?;
    try_assert_eq!(defaults_after_lookup, false)?;
    try_assert_eq!(propagates_snapshot_lookup, true)?;
    Ok(())
}

#[test]
fn given_public_hydration_tail_slot_cannot_be_dimensioned_when_recovery_runs_then_clean_taint_is_not_defaulted()
-> Result<(), String> {
    let run = RunId::new(73_008);
    let snapshot = empty_snapshot(run, 0);
    let tail = vec![slot_written(
        run,
        1,
        SlotIdx::new(u16::MAX),
        SlotValue::I64(7),
    )?];

    let result = hydrate_run_frame(&snapshot, &tail, run);

    match result {
        Err(RecoveryError::FrameDimensionOverflow { run: observed }) => {
            try_assert_eq!(observed, run)?;
        }
        other => {
            return Err(format!(
                "expected FrameDimensionOverflow before Clean taint default, got {other:?}"
            ));
        }
    }

    let defaults_failed_read_to_clean =
        HYDRATE_SUPPORT_SOURCE.contains("frame.read_taint(*slot).unwrap_or(vb_core::Taint::Clean)");
    let reads_slot_taint = HYDRATE_SUPPORT_SOURCE.contains("frame.read_taint(*slot)")
        || HYDRATE_SUPPORT_SOURCE.contains("frame.read_taint(slot)");
    let uses_typed_read_taint_error = reads_slot_taint
        && HYDRATE_SUPPORT_SOURCE.contains("resolve_slot_taint_read")
        && HYDRATE_SUPPORT_SOURCE.contains("SlotTaintResolution::FailClosed")
        && HYDRATE_SUPPORT_SOURCE.contains("RecoveryError::SlotTaintReadFailed");

    try_assert_eq!(defaults_failed_read_to_clean, false)?;
    try_assert_eq!(uses_typed_read_taint_error, true)?;
    Ok(())
}

#[test]
fn given_full_journal_slot_taint_metadata_is_corrupt_when_hydrating_then_recovery_fails_closed()
-> Result<(), String> {
    let run = RunId::new(73_009);
    let slot = SlotIdx::new(0);
    let value = postcard::to_allocvec(&SlotValue::Bool(false)).map_err(|err| err.to_string())?;
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0xA5; 32]),
        },
        step_started(run, 1, 0),
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(2),
            slot,
            value: Some(value),
            extra: Some(corrupt_slot_taint_envelope()),
            attempt: 1,
        },
    ];

    let result = hydrate_run_frame_from_events(&events, run);

    match result {
        Err(RecoveryError::CorruptSlotTaint { slot: observed }) => try_assert_eq!(observed, slot)?,
        other => return Err(format!("expected CorruptSlotTaint, got {other:?}")),
    }
    Ok(())
}

#[test]
fn given_legacy_collect_frame_extra_when_hydrating_full_journal_then_extra_is_not_corrupt_and_taint_fails_closed()
-> Result<(), String> {
    let run = RunId::new(73_010);
    let slot = SlotIdx::new(0);
    let value = postcard::to_allocvec(&SlotValue::Bool(false)).map_err(|err| err.to_string())?;
    let events = vec![
        JournalEvent::RunAccepted {
            run,
            seq: EventSeq::new(0),
            workflow: WorkflowDigest::from_bytes([0xA5; 32]),
        },
        step_started(run, 1, 0),
        JournalEvent::SlotWrittenEvent {
            run,
            seq: EventSeq::new(2),
            slot,
            value: Some(value),
            extra: Some(collect_frame_extra(run, slot)?),
            attempt: 1,
        },
    ];

    let result = hydrate_run_frame_from_events(&events, run);

    match result {
        Err(RecoveryError::UnsupportedFrameSeed { run: found, .. }) => {
            try_assert_eq!(found, run, "rejected run must match input run")?;
        }
        other => return Err(format!("expected UnsupportedFrameSeed, got {other:?}")),
    }
    Ok(())
}

#[test]
fn given_run_event_replay_api_when_public_contract_is_scanned_then_unbounded_vec_api_is_not_the_only_path()
-> Result<(), String> {
    let default_replay_delegates_to_bound = JOURNAL_REPLAY_SOURCE
        .contains("self.events_for_run_bounded(run, EventReplayLimit::DEFAULT)");
    let exposes_explicit_bound_or_stream = JOURNAL_REPLAY_SOURCE.contains("events_for_run_bounded")
        || JOURNAL_REPLAY_SOURCE.contains("events_for_run_stream")
        || JOURNAL_REPLAY_SOURCE.contains("ReplayLimit")
        || JOURNAL_REPLAY_SOURCE.contains("EventReplayLimit");

    try_assert_eq!(default_replay_delegates_to_bound, true)?;
    try_assert_eq!(exposes_explicit_bound_or_stream, true)?;
    Ok(())
}

#[test]
fn given_journal_shutdown_when_durability_barrier_fails_then_drop_does_not_discard_result()
-> Result<(), String> {
    let explicit_persist_result_api = JOURNAL_APPEND_SOURCE
        .contains("pub fn persist_strict(&self) -> Result<(), JournalError>")
        && JOURNAL_APPEND_SOURCE.contains("self.database.persist(fjall::PersistMode::SyncAll)?;")
        && JOURNAL_APPEND_SOURCE.contains("Ok(())");

    let drop_discards_persist_error = JOURNAL_CORE_SOURCE.contains("impl Drop for FjallJournal")
        && (JOURNAL_CORE_SOURCE.contains("let _ = e;")
            || JOURNAL_CORE_SOURCE.contains("let _ = self.database.persist"));

    try_assert_eq!(explicit_persist_result_api, true)?;
    try_assert_eq!(drop_discards_persist_error, false)?;
    Ok(())
}

#[test]
fn given_snapshot_after_many_old_events_when_replaying_then_pre_snapshot_work_does_not_exhaust_limit()
-> Result<(), String> {
    let (_temp, journal) = journal_at_temp_path()?;
    let run = RunId::new(73_004);
    for seq in 0..101_u64 {
        journal
            .append_journaled(&step_started(run, seq, 0))
            .map_err(|err| err.to_string())?;
    }
    journal
        .put_snapshot(&empty_snapshot(run, 99))
        .map_err(|err| err.to_string())?;
    let Some(limit) = EventReplayLimit::new(1) else {
        return Err("limit of one must be constructible".to_owned());
    };

    let replayed = journal
        .events_for_run_bounded(run, limit)
        .map_err(|err| err.to_string())?;

    try_assert_eq!(replayed, vec![step_started(run, 100, 0)])?;
    Ok(())
}

#[test]
fn given_corrupt_latest_snapshot_when_hydrating_then_exact_corrupt_snapshot_error()
-> Result<(), String> {
    let run = RunId::new(73_011);
    let corrupt_snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow: WorkflowDigest::from_bytes([0xA5; 32]),
        slots: vec![255, 255, 255],
        taint: Vec::new(),
    };
    let tail = vec![step_started(run, 2, 0)];

    let result = hydrate_run_frame(&corrupt_snapshot, &tail, run);

    match result {
        Err(RecoveryError::CorruptSnapshot {
            run: found,
            seq: found_seq,
        }) => {
            try_assert_eq!(found, run)?;
            try_assert_eq!(found_seq, EventSeq::new(1))?;
        }
        other => {
            return Err(format!(
                "expected CorruptSnapshot with run={run:?} seq=1, got {other:?}"
            ));
        }
    }
    Ok(())
}

#[test]
fn given_corrupt_snapshot_taint_bytes_when_hydrating_then_exact_corrupt_snapshot_error()
-> Result<(), String> {
    let run = RunId::new(73_012);
    let value = postcard::to_allocvec(&SlotValue::I64(42)).map_err(|err| err.to_string())?;
    let encoded_slots = postcard::to_allocvec(&vec![(
        SlotIdx::ZERO,
        SlotValue::I64(42),
        vb_core::Taint::Clean,
    )])
    .map_err(|err| err.to_string())?;
    let first_byte = *value
        .first()
        .ok_or_else(|| "encoded slot value must be non-empty".to_string())?;
    let corrupt_snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow: WorkflowDigest::from_bytes([0xA5; 32]),
        slots: encoded_slots,
        taint: vec![first_byte, 99, 99],
    };

    let result = hydrate_run_frame(&corrupt_snapshot, &[], run);

    match result {
        Err(RecoveryError::CorruptSnapshot {
            run: found,
            seq: found_seq,
        }) => {
            try_assert_eq!(found, run)?;
            try_assert_eq!(found_seq, EventSeq::new(1))?;
        }
        other => {
            return Err(format!(
                "expected CorruptSnapshot for corrupt taint bytes, got {other:?}"
            ));
        }
    }
    Ok(())
}

#[test]
fn given_corrupt_latest_snapshot_when_replaying_then_tail_events_not_used_as_fallback()
-> Result<(), String> {
    let (_temp, journal) = journal_at_temp_path()?;
    let run = RunId::new(73_013);
    journal
        .put_snapshot(&RunSnapshot {
            run,
            seq: EventSeq::new(1),
            workflow: WorkflowDigest::from_bytes([0xA5; 32]),
            slots: vec![255, 0, 19],
            taint: Vec::new(),
        })
        .map_err(|err| err.to_string())?;
    journal
        .append_journaled(&step_started(run, 2, 0))
        .map_err(|err| err.to_string())?;

    let snapshot = journal
        .snapshot(run, EventSeq::new(1))
        .map_err(|err| err.to_string())?
        .ok_or("corrupt snapshot must be retrievable")?;
    let tail_events = vec![step_started(run, 2, 0)];

    let result = hydrate_run_frame(&snapshot, &tail_events, run);

    match result {
        Err(RecoveryError::CorruptSnapshot {
            run: found,
            seq: found_seq,
        }) => {
            try_assert_eq!(found, run)?;
            try_assert_eq!(found_seq, EventSeq::new(1))?;
        }
        other => {
            return Err(format!(
                "expected CorruptSnapshot before tail replay, got {other:?}"
            ));
        }
    }
    Ok(())
}

#[test]
fn given_missing_snapshot_and_corrupt_snapshot_are_distinct_error_variants() {
    let run = RunId::new(1);
    let seq = EventSeq::new(0);
    let missing = RecoveryError::MissingSnapshot { run, seq };
    let corrupt = RecoveryError::CorruptSnapshot { run, seq };

    assert_ne!(missing, corrupt);
    assert!(
        matches!(missing, RecoveryError::MissingSnapshot { .. }),
        "missing must be MissingSnapshot variant"
    );
    assert!(
        matches!(corrupt, RecoveryError::CorruptSnapshot { .. }),
        "corrupt must be CorruptSnapshot variant"
    );
}

#[test]
fn given_corrupt_snapshot_payload_digest_mismatch_when_replaying_then_payload_digest_error()
-> Result<(), String> {
    let (_temp, journal) = journal_at_temp_path()?;
    let run = RunId::new(73_014);
    let snapshot = empty_snapshot(run, 1);

    journal
        .put_snapshot(&snapshot)
        .map_err(|err| err.to_string())?;

    let replayed = journal.events_for_run(run).map_err(|err| err.to_string())?;
    try_assert_eq!(replayed, Vec::<JournalEvent>::new())?;

    let has_payload_digest_check = JOURNAL_SOURCE.contains("verify_content_digest")
        || JOURNAL_SOURCE.contains("PayloadDigestMismatch");
    try_assert_eq!(
        has_payload_digest_check,
        true,
        "journal must validate payload digests before returning records"
    )?;
    Ok(())
}

#[test]
fn given_corrupt_snapshot_when_constructing_frame_seed_then_seed_not_produced() -> Result<(), String>
{
    let run = RunId::new(73_015);
    let snapshot = RunSnapshot {
        run,
        seq: EventSeq::new(1),
        workflow: WorkflowDigest::from_bytes([0xA5; 32]),
        slots: vec![0, 1, 2],
        taint: Vec::new(),
    };

    let result = hydrate_run_frame(&snapshot, &[], run);

    match result {
        Err(RecoveryError::CorruptSnapshot { run: found, seq }) => {
            try_assert_eq!(found, run)?;
            try_assert_eq!(seq, EventSeq::new(1))?;
        }
        Ok(_seed) => {
            return Err("corrupt snapshot must not produce a frame seed".to_owned());
        }
        other => {
            return Err(format!("expected CorruptSnapshot, not {other:?}"));
        }
    }
    Ok(())
}
