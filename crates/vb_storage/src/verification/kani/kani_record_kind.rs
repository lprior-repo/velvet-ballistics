#![forbid(unsafe_code)]

// Each unwind(1) covers a loop-free codec check. Only unboxed errors can be
// returned, so JournalError drop glue cannot recurse via TrimError.

#[kani::proof]
fn check_kind_28_known() {
    let kind: u16 = 28;
    let result = crate::codec::validation::is_known_record_kind(kind);
    kani::assert(result, "kind 28 (RunKilled) must be a known record kind");
}

#[kani::proof]
fn check_kind_29_known() {
    let kind: u16 = 29;
    let result = crate::codec::validation::is_known_record_kind(kind);
    kani::assert(result, "kind 29 (AskTimedOut) must be a known record kind");
}

#[kani::proof]
#[kani::unwind(1)]
fn check_kind_28_journal_family() {
    let magic: u32 = crate::MAGIC_JOURNAL_EVENT;
    let kind: u16 = 28;
    let result = crate::codec::validation::validate_kind_family(magic, kind);
    match result {
        Ok(()) => {}
        Err(e) => {
            assert!(
                false,
                "kind 28 with MAGIC_JOURNAL_EVENT must return Ok(()) — got {:?}",
                e
            );
        }
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn check_kind_29_journal_family() {
    let magic: u32 = crate::MAGIC_JOURNAL_EVENT;
    let kind: u16 = 29;
    let result = crate::codec::validation::validate_kind_family(magic, kind);
    kani::assert(
        result.is_ok(),
        "kind 29 with MAGIC_JOURNAL_EVENT must return Ok(())",
    );
}

#[kani::proof]
fn check_ask_timed_out_kind_id() {
    let id = crate::RecordKind::AskTimedOut.id();
    kani::assert(id == 29, "AskTimedOut wire kind must remain 29");
}

#[kani::proof]
fn check_suspension_deadline_id_round_trip() {
    let kind = crate::RecordKind::SuspensionDeadline;
    kani::assert(kind.id() == 57, "SuspensionDeadline wire kind must be 57");
    kani::assert(
        crate::RecordKind::from_id(57) == Some(kind),
        "wire kind 57 must decode as SuspensionDeadline",
    );
}

#[kani::proof]
#[kani::unwind(1)]
fn check_ask_timed_out_payload_kind_parity_accepts_kind_29() {
    let run_val: u64 = kani::any();
    let seq_val: u64 = kani::any();
    let attempt_val: u16 = kani::any();
    let event = crate::JournalEvent::AskTimedOutEvent {
        run: vb_core::RunId::new(run_val),
        seq: crate::EventSeq::new(seq_val),
        step: vb_core::StepIdx::new(1),
        attempt: attempt_val,
    };
    let envelope = crate::types::RecordEnvelope {
        magic: crate::MAGIC_JOURNAL_EVENT,
        schema_version: crate::constants::CURRENT_SCHEMA_VERSION,
        record_kind: crate::RecordKind::AskTimedOut.id(),
        sequence: seq_val,
    };
    let result = crate::codec::validate_journal_event_record_kind(&envelope, &event);
    kani::assert(
        result.is_ok(),
        "AskTimedOut payload must match envelope kind 29 regardless of field values",
    );
}

#[kani::proof]
#[kani::unwind(1)]
fn check_ask_timed_out_payload_kind_parity_rejects_kind_18() {
    let run_val: u64 = kani::any();
    let seq_val: u64 = kani::any();
    let attempt_val: u16 = kani::any();
    let event = crate::JournalEvent::AskTimedOutEvent {
        run: vb_core::RunId::new(run_val),
        seq: crate::EventSeq::new(seq_val),
        step: vb_core::StepIdx::new(1),
        attempt: attempt_val,
    };
    let envelope = crate::types::RecordEnvelope {
        magic: crate::MAGIC_JOURNAL_EVENT,
        schema_version: crate::constants::CURRENT_SCHEMA_VERSION,
        record_kind: crate::RecordKind::AskAnswered.id(),
        sequence: seq_val,
    };
    let result = crate::codec::validate_journal_event_record_kind(&envelope, &event);
    kani::assert(
        matches!(
            result,
            Err(crate::JournalError::RecordKindPayloadMismatch {
                envelope_kind: 18,
                payload_kind: 29,
            })
        ),
        "AskTimedOut payload must be rejected when envelope kind is AskAnswered(18)",
    );
}

#[kani::proof]
#[kani::unwind(1)]
fn check_kind_28_validate_known_kind() {
    let kind: u16 = 28;
    let result = crate::codec::validation::validate_known_kind(kind);
    match result {
        Ok(()) => {}
        Err(e) => {
            assert!(
                false,
                "validate_known_kind(28) must return Ok(()) — got {:?}",
                e
            );
        }
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn check_kind_28_snapshot_family_rejected() {
    let magic: u32 = crate::MAGIC_SNAPSHOT;
    let kind: u16 = 28;
    let result = crate::codec::validation::validate_kind_family(magic, kind);
    kani::assert(
        matches!(result, Err(crate::JournalError::RecordKindFamilyMismatch { magic: actual, kind: 28 }) if actual == magic),
        "kind 28 with MAGIC_SNAPSHOT must return Err(RecordKindFamilyMismatch)",
    );
}

#[kani::proof]
#[kani::unwind(1)]
fn check_kind_28_blob_family_rejected() {
    let magic: u32 = crate::MAGIC_BLOB;
    let kind: u16 = 28;
    let result = crate::codec::validation::validate_kind_family(magic, kind);
    kani::assert(
        matches!(result, Err(crate::JournalError::RecordKindFamilyMismatch { magic: actual, kind: 28 }) if actual == magic),
        "kind 28 with MAGIC_BLOB must return Err(RecordKindFamilyMismatch)",
    );
}

#[kani::proof]
#[kani::unwind(1)]
fn check_unknown_kind_rejected() {
    // 36 is RunAdmissionBound. Exercise the entire unassigned wire space.
    let kind: u16 = kani::any();
    if matches!(kind, 1..=4 | 10..=51 | 54..=57) {
        return;
    }
    let magic: u32 = crate::MAGIC_JOURNAL_EVENT;
    let result = crate::codec::validation::validate_kind_family(magic, kind);
    kani::assert(
        matches!(result, Err(crate::JournalError::UnknownRecordKind { kind: actual }) if actual == kind),
        "unknown kind must be reported with its original wire value",
    );
}

#[kani::proof]
#[kani::unwind(1)]
fn check_kind_31_journal_family() {
    let magic: u32 = crate::MAGIC_JOURNAL_EVENT;
    let kind: u16 = 31;
    let result = crate::codec::validation::validate_kind_family(magic, kind);
    kani::assert(
        result.is_ok(),
        "kind 31 (WaitResolved) with MAGIC_JOURNAL_EVENT must return Ok(())",
    );
}

#[kani::proof]
fn check_kind_31_known() {
    let kind: u16 = 31;
    let result = crate::codec::validation::is_known_record_kind(kind);
    kani::assert(result, "kind 31 (WaitResolved) must be a known record kind");
}

#[kani::proof]
fn check_wait_resolved_kind_id() {
    let id = crate::RecordKind::WaitResolved.id();
    kani::assert(id == 31, "WaitResolved wire kind must remain 31");
}

#[kani::proof]
#[kani::unwind(1)]
fn check_kind_32_journal_family() {
    let magic: u32 = crate::MAGIC_JOURNAL_EVENT;
    let kind: u16 = 32;
    let result = crate::codec::validation::validate_kind_family(magic, kind);
    kani::assert(
        result.is_ok(),
        "kind 32 (ActionAbandoned) with MAGIC_JOURNAL_EVENT must return Ok(())",
    );
}

#[kani::proof]
fn check_kind_32_known() {
    let kind: u16 = 32;
    let result = crate::codec::validation::is_known_record_kind(kind);
    kani::assert(
        result,
        "kind 32 (ActionAbandoned) must be a known record kind",
    );
}

#[kani::proof]
fn check_action_abandoned_kind_id() {
    let id = crate::RecordKind::ActionAbandoned.id();
    kani::assert(id == 32, "ActionAbandoned wire kind must remain 32");
}

#[kani::proof]
#[kani::unwind(1)]
fn check_kind_33_journal_family() {
    let result = crate::codec::validation::validate_kind_family(crate::MAGIC_JOURNAL_EVENT, 33);
    kani::assert(
        result.is_ok(),
        "kind 33 (StepSucceeded) with MAGIC_JOURNAL_EVENT must return Ok(())",
    );
}

#[kani::proof]
#[kani::unwind(1)]
fn check_kind_34_journal_family() {
    let result = crate::codec::validation::validate_kind_family(crate::MAGIC_JOURNAL_EVENT, 34);
    kani::assert(
        result.is_ok(),
        "kind 34 (ActionScheduledTicket) with MAGIC_JOURNAL_EVENT must return Ok(())",
    );
}

#[kani::proof]
#[kani::unwind(1)]
fn check_kind_35_journal_family() {
    let result = crate::codec::validation::validate_kind_family(crate::MAGIC_JOURNAL_EVENT, 35);
    kani::assert(
        result.is_ok(),
        "kind 35 (ActionCompletedEnvelope) with MAGIC_JOURNAL_EVENT must return Ok(())",
    );
}

#[kani::proof]
fn check_kind_20_known() {
    let kind: u16 = 20;
    let result = crate::codec::validation::is_known_record_kind(kind);
    kani::assert(result, "kind 20 (StepFailed) must be a known record kind");
}

#[kani::proof]
#[kani::unwind(1)]
fn check_kind_20_journal_family() {
    let result = crate::codec::validation::validate_kind_family(crate::MAGIC_JOURNAL_EVENT, 20);
    kani::assert(
        result.is_ok(),
        "kind 20 (StepFailed) with MAGIC_JOURNAL_EVENT must return Ok(())",
    );
}

#[kani::proof]
fn check_kind_20_step_failed_id() {
    let id = crate::RecordKind::StepFailed.id();
    kani::assert(id == 20, "StepFailed wire kind must remain 20");
}

#[kani::proof]
fn check_all_existing_kinds_known() {
    let kind: u16 = kani::any();
    assert_eq!(
        crate::codec::validation::is_known_record_kind(kind),
        matches!(kind, 1..=4 | 10..=51 | 54..=57)
    );
}

#[kani::proof]
#[kani::unwind(1)]
fn check_journal_family_exhaustive() {
    let kind: u16 = kani::any();
    let result = core::mem::ManuallyDrop::new(crate::codec::validation::validate_kind_family(
        crate::MAGIC_JOURNAL_EVENT,
        kind,
    ));
    // Snapshot (30), blob (40), owned inputs (42), and index (50) have separate families.
    assert_eq!(
        matches!(&*result, Ok(())),
        matches!(kind, 10..=29 | 31..=39 | 41 | 43..=49 | 51 | 54..=57)
    );
}

fn replay_killed(expected: u64, actual: u64) -> Result<(), crate::JournalError> {
    let run = vb_core::RunId::new(1);
    let event = crate::JournalEvent::RunKilled {
        run,
        seq: crate::EventSeq::new(actual),
        attempt: 1,
    };
    crate::codec::validate_replayed_event(run, crate::EventSeq::new(expected), &event)
}

#[kani::proof]
fn check_replay_contiguity_with_killed() {
    let seq: u64 = kani::any();
    // These calls can only produce scalar values or flat errors. Inspect them
    // by reference to avoid expanding drop glue for unrelated recursive errors.
    let result = core::mem::ManuallyDrop::new(crate::codec::next_seq(crate::EventSeq::new(seq)));
    match result.as_ref() {
        Ok(next) => {
            assert_eq!(u128::from(next.get()), u128::from(seq) + 1);
            let replay = core::mem::ManuallyDrop::new(replay_killed(seq, seq));
            assert!(replay.is_ok());
        }
        Err(crate::JournalError::SequenceOverflow) => assert_eq!(seq, u64::MAX),
        Err(_) => panic!("unexpected sequence error"),
    }
}

#[kani::proof]
#[kani::unwind(1)]
fn check_replay_sequence_gap_detection() {
    let expected: u64 = kani::any();
    let actual: u64 = kani::any();
    if actual > expected {
        assert!(matches!(
            replay_killed(expected, actual),
            Err(crate::JournalError::SequenceGap { expected: e, actual: a })
                if e.get() == expected && a.get() == actual
        ));
    }
}

#[kani::proof]
fn check_replay_duplicate_detection() {
    let expected: u64 = kani::any();
    let actual: u64 = kani::any();
    if actual < expected {
        // As above, only a flat error can occur here.
        let replay = core::mem::ManuallyDrop::new(replay_killed(expected, actual));
        assert!(matches!(
            replay.as_ref(),
            Err(crate::JournalError::SequenceGap { expected: e, actual: a })
                if e.get() == expected && a.get() == actual
        ));
    }
}

#[kani::proof]
fn check_runkilled_fields_preserved() {
    let run_val: u64 = kani::any();
    let seq_val: u64 = kani::any();
    let attempt_val: u16 = kani::any();

    let event = crate::JournalEvent::RunKilled {
        run: vb_core::RunId::new(run_val),
        seq: crate::EventSeq::new(seq_val),
        attempt: attempt_val,
    };

    kani::assert(
        event.run_id().get() == run_val,
        "RunKilled run_id must match",
    );
    kani::assert(event.seq().get() == seq_val, "RunKilled seq must match");
    kani::assert(
        event.attempt() == Some(attempt_val),
        "RunKilled attempt must match",
    );

    kani::assert(
        matches!(event.record_kind(), crate::RecordKind::RunKilled),
        "RunKilled event must return RecordKind::RunKilled",
    );

    let valid_fields = run_val != 0 && seq_val != u64::MAX && attempt_val != 0;
    kani::assert(
        event.is_valid() == valid_fields,
        "RunKilled validity must match run/seq/attempt structural rules",
    );
}

#[kani::proof]
fn check_runkilled_zero_run_invalid() {
    let event = crate::JournalEvent::RunKilled {
        run: vb_core::RunId::new(0),
        seq: crate::EventSeq::new(1),
        attempt: 1,
    };
    kani::assert(!event.is_valid(), "RunKilled with RunId(0) must be invalid");
}

#[kani::proof]
fn check_runkilled_zero_attempt_invalid() {
    let event = crate::JournalEvent::RunKilled {
        run: vb_core::RunId::new(1),
        seq: crate::EventSeq::new(1),
        attempt: 0,
    };
    kani::assert(
        !event.is_valid(),
        "RunKilled with attempt(0) must be invalid",
    );
}
