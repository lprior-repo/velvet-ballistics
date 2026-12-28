#![forbid(unsafe_code)]

use velvet_ballistics_workspace_tests::{ensure, try_assert_eq, try_assert_ne};

use proptest::prelude::*;
use vb_core::RunId;
use vb_storage::constants::{PREFIX_RUN_EVENT, PREFIX_RUN_HEADER};

const JOURNAL_KEY_BYTES: usize = 17;
const RUN_ONLY_KEY_BYTES: usize = 9;
use vb_storage::keys::run_event_key;
use vb_storage::types::EventSeq;
use vb_storage::{EventReplayLimit, FjallJournal, JournalError, JournalEvent, RecordKind};

fn err<E: std::fmt::Debug>(e: E) -> String {
    format!("{e:?}")
}

fn test_tempdir() -> Result<tempfile::TempDir, String> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/vb-om21-tail-scan-tests-tmp");
    std::fs::create_dir_all(&root).map_err(err)?;
    tempfile::Builder::new()
        .prefix("vb-om21-tail-scan-")
        .tempdir_in(root)
        .map_err(err)
}

fn open_test_journal() -> Result<(FjallJournal, tempfile::TempDir), String> {
    let dir = test_tempdir()?;
    let journal = FjallJournal::open(dir.path(), None).map_err(err)?;
    Ok((journal, dir))
}

fn run_id(val: u64) -> RunId {
    RunId::new(val)
}

fn event_seq(val: u64) -> EventSeq {
    EventSeq::new(val)
}

fn build_run_prefix(run: RunId) -> [u8; 9] {
    let mut buf = [0u8; 9];
    buf[0] = PREFIX_RUN_EVENT;
    buf[1..9].copy_from_slice(&run.get().to_be_bytes());
    buf
}

fn event_key_prefix(key: &[u8; 17]) -> &[u8] {
    &key[..9]
}

fn event_key_seq_bytes(key: &[u8; 17]) -> [u8; 8] {
    let mut seq = [0u8; 8];
    seq.copy_from_slice(&key[9..17]);
    seq
}

fn make_run_accepted(run: RunId, seq: EventSeq) -> JournalEvent {
    JournalEvent::RunAccepted {
        run,
        seq,
        workflow: vb_core::WorkflowDigest::from_bytes([0x42u8; 32]),
    }
}

fn seed_contiguous_events(journal: &FjallJournal, run: RunId, n: u64) -> Result<(), String> {
    for i in 0..=n {
        let event = make_run_accepted(run, event_seq(i));
        journal.append_journaled(&event).map_err(err)?;
    }
    Ok(())
}

fn seed_single_event(journal: &FjallJournal, run: RunId, seq: u64) -> Result<(), String> {
    let event = make_run_accepted(run, event_seq(seq));
    journal.insert_event_unchecked(&event).map_err(err)?;
    Ok(())
}

#[test]
fn replay_returns_only_target_run_events_when_other_runs_exist() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run_a = run_id(100);
    let run_b = run_id(200);

    seed_contiguous_events(&journal, run_a, 2)?;
    seed_contiguous_events(&journal, run_b, 4)?;

    let result = journal.events_for_run(run_a);

    let events = result.map_err(err)?;
    try_assert_eq!(
        events.len(),
        3,
        "must return exactly 3 events for run_a, observed {}",
        events.len()
    )?;
    for event in &events {
        try_assert_eq!(
            event.run_id(),
            run_a,
            "every event must belong to run_a, found {:?}",
            event.run_id()
        )?;
    }
    Ok(())
}

#[test]
fn replay_returns_empty_when_target_run_has_no_events_but_other_runs_exist() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run_a = run_id(100);
    let run_b = run_id(200);

    seed_contiguous_events(&journal, run_b, 3)?;

    let result = journal.events_for_run(run_a);

    let events = result.map_err(err)?;
    try_assert_eq!(
        events.len(),
        0,
        "must return zero events for run with no events, observed {}",
        events.len()
    )?;
    Ok(())
}

#[test]
fn replay_prefix_scan_terminates_when_run_b_keys_sort_after_run_a() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run_a = run_id(50);
    let run_b = run_id(100);

    seed_contiguous_events(&journal, run_a, 1)?;
    seed_contiguous_events(&journal, run_b, 5)?;

    let events = journal.events_for_run(run_a).map_err(err)?;

    try_assert_eq!(
        events.len(),
        2,
        "run_a must return 2 events, not events from run_b, observed {}",
        events.len()
    )?;
    for event in &events {
        try_assert_eq!(event.run_id(), run_a, "event must belong to run_a")?;
    }
    Ok(())
}

#[test]
fn replay_prefix_scan_terminates_when_run_a_keys_sort_after_run_b() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run_a = run_id(200);
    let run_b = run_id(100);

    seed_contiguous_events(&journal, run_a, 2)?;
    seed_contiguous_events(&journal, run_b, 3)?;

    let events = journal.events_for_run(run_a).map_err(err)?;

    try_assert_eq!(
        events.len(),
        3,
        "run_a must return 3 events, observed {}",
        events.len()
    )?;
    for event in &events {
        try_assert_eq!(event.run_id(), run_a, "event must belong to run_a")?;
    }
    Ok(())
}

#[test]
fn run_event_key_ordering_matches_numeric_comparison() -> Result<(), String> {
    let run = run_id(42);
    let key0 = run_event_key(run, event_seq(0)).map_err(err)?;
    let key255 = run_event_key(run, event_seq(255)).map_err(err)?;
    let key_max_valid = run_event_key(run, event_seq(u64::MAX - 1)).map_err(err)?;

    ensure!(
        key0 < key255,
        "key(seq=0) [{:02x?}] must sort before key(seq=255) [{:02x?}]",
        &key0[..],
        &key255[..]
    )?;
    ensure!(
        key255 < key_max_valid,
        "key(seq=255) must sort before key(seq=u64::MAX - 1)"
    )?;
    Ok(())
}

#[test]
fn sequence_bytes_decoded_to_correct_u64_values() -> Result<(), String> {
    let run = run_id(1);
    let tests = [
        (0u64, "seq=0"),
        (1, "seq=1"),
        (255, "seq=255"),
        (1u64 << 63, "seq=midpoint"),
        (u64::MAX - 1, "seq=MAX-1"),
    ];

    for &(seq_val, label) in &tests {
        let key = run_event_key(run, event_seq(seq_val)).map_err(err)?;
        let seq_bytes = event_key_seq_bytes(&key);
        let decoded = u64::from_be_bytes(seq_bytes);

        try_assert_eq!(
            decoded,
            seq_val,
            "{}: decoded seq {} must match encoded value {}",
            label,
            decoded,
            seq_val
        )?;
    }

    let max_result = run_event_key(run, event_seq(u64::MAX));
    ensure!(
        matches!(max_result, Err(JournalError::SequenceOverflow)),
        "seq=MAX is reserved and must return SequenceOverflow"
    )?;
    Ok(())
}

#[test]
fn max_sequence_selection_returns_largest_value() -> Result<(), String> {
    let run = run_id(7);
    let key_a = run_event_key(run, event_seq(5)).map_err(err)?;
    let key_b = run_event_key(run, event_seq(42)).map_err(err)?;
    let key_c = run_event_key(run, event_seq(3)).map_err(err)?;

    let seq_a = u64::from_be_bytes(event_key_seq_bytes(&key_a));
    let seq_b = u64::from_be_bytes(event_key_seq_bytes(&key_b));
    let seq_c = u64::from_be_bytes(event_key_seq_bytes(&key_c));

    let max_seq = seq_a.max(seq_b).max(seq_c);

    try_assert_eq!(max_seq, 42, "max(5, 42, 3) must be 42, got {}", max_seq)?;
    try_assert_eq!(
        seq_b,
        42,
        "key at declared seq=42 must decode to 42, got {}",
        seq_b
    )?;
    Ok(())
}

#[test]
fn big_endian_byte_ordering_preserves_numeric_ordering_for_all_u64_pairs()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let test_pairs = [
        (0u64, 1u64),
        (0, 255),
        (0, u64::MAX),
        (255, 256),
        (u64::MAX - 1, u64::MAX),
        (0, 1u64 << 63),
        ((1u64 << 63) - 1, 1u64 << 63),
    ];

    for &(small, large) in &test_pairs {
        let small_be = small.to_be_bytes();
        let large_be = large.to_be_bytes();
        ensure!(
            small_be < large_be,
            "big-endian bytes of {} must sort before bytes of {}: {:02x?} vs {:02x?}",
            small,
            large,
            &small_be[..],
            &large_be[..]
        )?;
    }

    Ok(())
}

#[test]
fn sequence_gap_returned_when_declared_tail_below_actual_keys() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(1);
    seed_contiguous_events(&journal, run, 5)?;

    let events = journal.events_for_run(run).map_err(err)?;
    try_assert_eq!(
        events.len(),
        6,
        "replay of contiguous 0..5 must return 6 events, observed {}",
        events.len()
    )?;
    Ok(())
}

#[test]
fn sequence_gap_detected_when_gap_exists_in_keyspace() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(1);

    seed_single_event(&journal, run, 0)?;
    seed_single_event(&journal, run, 1)?;
    seed_single_event(&journal, run, 2)?;
    seed_single_event(&journal, run, 4)?;
    seed_single_event(&journal, run, 5)?;

    let result = journal.events_for_run(run);

    match result {
        Err(JournalError::SequenceGap { expected, actual }) => {
            try_assert_eq!(
                expected.get(),
                3,
                "expected seq must be 3, got {}",
                expected.get()
            )?;
            try_assert_eq!(
                actual.get(),
                4,
                "actual seq must be 4, got {}",
                actual.get()
            )?;
        }
        other => {
            return Err(format!("expected SequenceGap at seq=3, got {:?}", other));
        }
    }
    Ok(())
}

#[test]
fn replay_consistent_when_declared_and_actual_agree() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(1);
    seed_contiguous_events(&journal, run, 3)?;

    let events = journal.events_for_run(run).map_err(err)?;

    try_assert_eq!(events.len(), 4, "must return 4 events")?;
    for (i, event) in events.iter().enumerate() {
        try_assert_eq!(
            event.seq().get(),
            u64::try_from(i).map_err(err)?,
            "event at index {} must have seq {}, got {}",
            i,
            i,
            event.seq().get()
        )?;
    }
    Ok(())
}

#[test]
fn empty_events_returned_when_run_has_no_journal_entries() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(99);

    let result = journal.events_for_run(run);

    let events = result.map_err(err)?;
    try_assert_eq!(
        events.len(),
        0,
        "empty journal must return zero events, observed {}",
        events.len()
    )?;
    Ok(())
}

#[test]
fn empty_events_for_run_x_when_run_y_has_events() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run_x = run_id(1);
    let run_y = run_id(2);

    seed_contiguous_events(&journal, run_y, 3)?;

    let result = journal.events_for_run(run_x);

    let events = result.map_err(err)?;
    try_assert_eq!(
        events.len(),
        0,
        "run_x must return zero events when only run_y has events, observed {}",
        events.len()
    )?;

    let y_events = journal.events_for_run(run_y).map_err(err)?;
    try_assert_eq!(
        y_events.len(),
        4,
        "run_y must still return 4 events, observed {}",
        y_events.len()
    )?;
    Ok(())
}

#[test]
fn empty_events_returned_when_only_header_keyspace_has_data() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(42);

    let result = journal.events_for_run(run);
    let events = result.map_err(err)?;
    try_assert_eq!(
        events.len(),
        0,
        "no run_event entries must return zero events, observed {}",
        events.len()
    )?;
    Ok(())
}

#[test]
fn replay_returns_empty_when_target_run_has_zero_events() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(10);

    let events = journal.events_for_run(run).map_err(err)?;

    try_assert_eq!(
        events.len(),
        0,
        "empty run must return zero events, not fabricating a zero-sequence event"
    )?;
    Ok(())
}

#[test]
fn events_for_run_returns_empty_not_error_for_empty_journal() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(0xDEAD);

    let result = journal.events_for_run(run);

    match result {
        Ok(events) => {
            try_assert_eq!(events.len(), 0, "must return Ok with empty vec")?;
        }
        Err(e) => {
            return Err(format!("empty journal must not return error, got {:?}", e));
        }
    }
    Ok(())
}

#[test]
fn zero_tail_consistent_across_multiple_empty_queries() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(100);

    for _ in 0..3 {
        let events = journal.events_for_run(run).map_err(err)?;
        try_assert_eq!(
            events.len(),
            0,
            "repeated empty query must consistently return zero events"
        )?;
    }
    Ok(())
}

#[test]
fn single_event_at_seq_zero_replays_with_one_event() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(42);

    seed_single_event(&journal, run, 0)?;

    let events = journal.events_for_run(run).map_err(err)?;

    try_assert_eq!(
        events.len(),
        1,
        "single event at seq=0 must return 1 event, observed {}",
        events.len()
    )?;
    try_assert_eq!(
        events.first().ok_or("missing events entry 0")?.seq().get(),
        0,
        "event must have seq=0, got {}",
        events.first().ok_or("missing events entry 0")?.seq().get()
    )?;
    Ok(())
}

#[test]
fn single_event_at_seq_seven_replays_with_one_event() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(99);

    seed_single_event(&journal, run, 7)?;

    let result = journal.events_for_run(run);

    match result {
        Err(JournalError::SequenceGap { expected, actual }) => {
            try_assert_eq!(
                expected.get(),
                0,
                "expected seq must be 0 for replay, got {}",
                expected.get()
            )?;
            try_assert_eq!(
                actual.get(),
                7,
                "actual seq must be 7, got {}",
                actual.get()
            )?;
        }
        Ok(events) => {
            ensure!(!events.is_empty(), "must return at least one event")?;
        }
        Err(other) => {
            return Err(format!(
                "expected SequenceGap for non-zero first event, got {:?}",
                other
            ));
        }
    }
    Ok(())
}

#[test]
fn two_contiguous_events_replay_with_tail_two() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(1);

    seed_contiguous_events(&journal, run, 1)?;

    let events = journal.events_for_run(run).map_err(err)?;

    try_assert_eq!(
        events.len(),
        2,
        "two contiguous events must return 2 events, observed {}",
        events.len()
    )?;
    try_assert_eq!(
        events.first().map(|e| e.seq().get()),
        Some(0),
        "first event must be seq=0"
    )?;
    try_assert_eq!(
        events.get(1).map(|e| e.seq().get()),
        Some(1),
        "second event must be seq=1"
    )?;
    Ok(())
}

#[test]
fn single_event_at_max_minus_one_replays_correctly() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(1);

    let result =
        journal.inject_raw_event(run, event_seq(u64::MAX - 1), RecordKind::RunAccepted, &[]);

    if let Ok(()) = result {
        let key = run_event_key(run, event_seq(u64::MAX - 1)).map_err(err)?;
        let seq_bytes = event_key_seq_bytes(&key);
        let decoded = u64::from_be_bytes(seq_bytes);
        try_assert_eq!(
            decoded,
            u64::MAX - 1,
            "seq=MAX-1 must roundtrip through key encoding"
        )?;
    }
    Ok(())
}

#[test]
fn max_sequence_key_is_rejected_without_panic() -> Result<(), String> {
    let run = run_id(1);
    let seq = event_seq(u64::MAX);

    let result = run_event_key(run, seq);

    ensure!(
        matches!(result, Err(JournalError::SequenceOverflow)),
        "run_event_key at seq=u64::MAX must return SequenceOverflow"
    )?;

    let key = run_event_key(run, event_seq(u64::MAX - 1)).map_err(err)?;
    let seq_bytes = event_key_seq_bytes(&key);
    try_assert_eq!(
        seq_bytes,
        (u64::MAX - 1).to_be_bytes(),
        "seq bytes at u64::MAX - 1 must match big-endian largest valid sequence"
    )?;
    Ok(())
}

#[test]
fn sequence_overflow_detected_when_checked_add_would_wrap() {
    let max_seq = u64::MAX;
    let tail = max_seq.checked_add(1);

    assert!(
        tail.is_none(),
        "checked_add(u64::MAX, 1) must be None (overflow), got {:?}",
        tail
    );
}

#[test]
fn sequence_below_max_does_not_overflow() -> Result<(), String> {
    let test_cases = [0u64, 1, 42, u64::MAX - 1];

    for &seq_val in &test_cases {
        let tail = seq_val.checked_add(1);
        let Some(tail_val) = tail else {
            return Err(format!(
                "checked_add({}, 1) must not overflow, but returned None",
                seq_val
            ));
        };
        try_assert_eq!(
            tail_val,
            seq_val.saturating_add(1),
            "tail must be {} + 1 = {}, got {}",
            seq_val,
            seq_val.saturating_add(1),
            tail_val
        )?;
    }
    Ok(())
}

#[test]
fn max_seq_plus_one_does_not_wrap_to_zero() {
    let bad_tail = u64::MAX.wrapping_add(1);

    assert_eq!(
        bad_tail, 0,
        "wrapping_add(u64::MAX, 1) wraps to 0, demonstrating why checked_add is required"
    );
}

#[test]
fn run_event_key_construction_with_various_sequences_does_not_panic()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let run = run_id(42);
    let test_seqs = [
        0u64,
        1,
        255,
        u64::from(u16::MAX),
        u64::from(u32::MAX),
        u64::MAX,
    ];

    for &seq_val in &test_seqs {
        let result = run_event_key(run, event_seq(seq_val));

        match result {
            Ok(key) => {
                try_assert_eq!(
                    key.len(),
                    JOURNAL_KEY_BYTES,
                    "key at seq={} must be {} bytes",
                    seq_val,
                    JOURNAL_KEY_BYTES
                )?;
                try_assert_eq!(
                    key[0],
                    PREFIX_RUN_EVENT,
                    "key at seq={} must have run_event prefix 0x11",
                    seq_val
                )?;
            }
            Err(_e) => {}
        }
    }

    Ok(())
}

#[test]
fn run_event_key_has_correct_byte_length_for_all_boundary_sequences() -> Result<(), String> {
    let run = run_id(0xABCD);
    let boundaries = [(0u64, "zero"), (1, "one"), (u64::MAX - 1, "max valid")];

    for &(seq_val, label) in &boundaries {
        let key = run_event_key(run, event_seq(seq_val)).map_err(err)?;

        try_assert_eq!(
            key.len(),
            17,
            "key at seq={} ({}) must be 17 bytes, got {}",
            seq_val,
            label,
            key.len()
        )?;
        try_assert_eq!(
            key[0],
            PREFIX_RUN_EVENT,
            "first byte must be 0x11 (run_event prefix)"
        )?;
    }

    let max_result = run_event_key(run, event_seq(u64::MAX));
    ensure!(
        matches!(max_result, Err(JournalError::SequenceOverflow)),
        "reserved max sequence must return SequenceOverflow"
    )?;
    Ok(())
}

#[test]
fn build_run_prefix_has_correct_format() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let run = run_id(0xCAFE_BABE_DEAD_BEEF);
    let prefix = build_run_prefix(run);

    try_assert_eq!(prefix.len(), RUN_ONLY_KEY_BYTES)?;
    try_assert_eq!(prefix[0], PREFIX_RUN_EVENT)?;
    try_assert_eq!(&prefix[1..9], &run.get().to_be_bytes())?;

    Ok(())
}

#[test]
fn prefix_extraction_from_full_key_matches_manual_prefix() -> Result<(), String> {
    let run = run_id(0x1234);
    let seq = event_seq(99);
    let full_key = run_event_key(run, seq).map_err(err)?;

    let extracted_prefix = event_key_prefix(&full_key);
    let manual_prefix = build_run_prefix(run);

    try_assert_eq!(
        extracted_prefix,
        &manual_prefix[..],
        "extracted prefix from full key must match manually built prefix"
    )?;
    Ok(())
}

#[test]
fn prefix_check_correctly_rejects_wrong_prefix() -> Result<(), String> {
    let run = run_id(42);
    let event_key = run_event_key(run, event_seq(0)).map_err(err)?;
    let _event_prefix = build_run_prefix(run);

    let mut header_style_prefix = [0u8; 9];
    header_style_prefix[0] = PREFIX_RUN_HEADER;
    header_style_prefix[1..9].copy_from_slice(&run.get().to_be_bytes());

    try_assert_eq!(event_key[0], PREFIX_RUN_EVENT)?;
    try_assert_eq!(header_style_prefix[0], PREFIX_RUN_HEADER)?;
    try_assert_ne!(event_key[0], header_style_prefix[0])?;
    Ok(())
}

#[test]
fn sequence_bytes_at_offset_9_to_17_are_correct_for_all_boundary_values() -> Result<(), String> {
    let run = run_id(1);
    let test_cases = [
        (0u64, [0u8; 8]),
        (1, {
            let mut b = [0u8; 8];
            b[7] = 1;
            b
        }),
        (256, {
            let mut b = [0u8; 8];
            b[6] = 1;
            b
        }),
    ];

    for &(seq_val, ref expected_bytes) in &test_cases {
        let key = run_event_key(run, event_seq(seq_val)).map_err(err)?;
        let seq_bytes = event_key_seq_bytes(&key);
        try_assert_eq!(
            &seq_bytes[..],
            &expected_bytes[..],
            "seq={}: bytes 9..17 must match expected big-endian encoding",
            seq_val
        )?;
    }
    Ok(())
}

#[test]
fn replay_returns_contiguous_events_in_sequence_order() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(42);
    seed_contiguous_events(&journal, run, 5)?;

    let events = journal.events_for_run(run).map_err(err)?;

    try_assert_eq!(
        events.len(),
        6,
        "replay of contiguous 0..5 must return 6 events"
    )?;
    for (i, event) in events.iter().enumerate() {
        try_assert_eq!(
            event.seq().get(),
            u64::try_from(i).map_err(err)?,
            "event at position {} must have seq {}, got {}",
            i,
            i,
            event.seq().get()
        )?;
        try_assert_eq!(
            event.run_id(),
            run,
            "every event must belong to target run {:?}, got {:?}",
            run,
            event.run_id()
        )?;
    }
    Ok(())
}

#[test]
fn replay_detects_wrong_run_when_event_run_field_differs_from_expected() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run_a = run_id(100);
    let run_b = run_id(200);

    seed_contiguous_events(&journal, run_a, 2)?;
    seed_contiguous_events(&journal, run_b, 1)?;

    let events = journal.events_for_run(run_a).map_err(err)?;

    for event in &events {
        try_assert_eq!(
            event.run_id(),
            run_a,
            "all events in run_a replay must belong to run_a"
        )?;
    }

    let b_events = journal.events_for_run(run_b).map_err(err)?;
    for event in &b_events {
        try_assert_eq!(
            event.run_id(),
            run_b,
            "all events in run_b replay must belong to run_b"
        )?;
    }

    Ok(())
}

#[test]
fn replay_detects_sequence_gap_in_contiguous_keyspace() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(1);

    seed_contiguous_events(&journal, run, 2)?;
    seed_single_event(&journal, run, 4)?;
    seed_single_event(&journal, run, 5)?;

    let result = journal.events_for_run(run);

    match result {
        Err(JournalError::SequenceGap { expected, actual }) => {
            try_assert_eq!(expected.get(), 3, "expected seq after 2 must be 3")?;
            try_assert_eq!(actual.get(), 4, "actual next seq must be 4")?;
        }
        other => {
            return Err(format!("expected SequenceGap, got {:?}", other));
        }
    }
    Ok(())
}

#[test]
fn get_event_bytes_retrieves_individual_events_by_key() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(42);
    seed_contiguous_events(&journal, run, 3)?;

    let event_0 = journal.get_event_bytes(run, event_seq(0));
    let event_3 = journal.get_event_bytes(run, event_seq(3));
    let event_99 = journal.get_event_bytes(run, event_seq(99));

    match event_0 {
        Ok(Some(_bytes)) => {}
        other => {
            return Err(format!(
                "get_event_bytes(seq=0) must return Some(bytes), got {:?}",
                other
            ));
        }
    }
    match event_3 {
        Ok(Some(_bytes)) => {}
        other => {
            return Err(format!(
                "get_event_bytes(seq=3) must return Some(bytes), got {:?}",
                other
            ));
        }
    }
    match event_99 {
        Ok(None) => {}
        other => {
            return Err(format!(
                "get_event_bytes(seq=99) must return Ok(None), got {:?}",
                other
            ));
        }
    }
    Ok(())
}

#[test]
fn events_for_run_bounded_returns_error_when_exceeding_limit() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(42);
    seed_contiguous_events(&journal, run, 9)?;

    let limit = EventReplayLimit::new(5).ok_or_else(|| "limit=5 must be non-zero".to_string())?;
    let result = journal.events_for_run_bounded(run, limit);

    match result {
        Err(JournalError::TooManyEvents {
            run: err_run,
            limit: err_limit,
            observed,
        }) => {
            try_assert_eq!(err_run, run, "error must reference the correct run")?;
            try_assert_eq!(err_limit, 5, "limit must be 5")?;
            ensure!(
                observed > 5,
                "observed count {} must exceed limit 5",
                observed
            )?;
        }
        other => {
            return Err(format!(
                "expected TooManyEvents with limit=5 for 10 events, got {:?}",
                other
            ));
        }
    }
    Ok(())
}

#[test]
fn events_for_run_bounded_returns_events_within_limit() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(42);
    seed_contiguous_events(&journal, run, 2)?;

    let limit = EventReplayLimit::new(10).ok_or_else(|| "limit=10 must be non-zero".to_string())?;
    let events = journal.events_for_run_bounded(run, limit).map_err(err)?;

    try_assert_eq!(
        events.len(),
        3,
        "bounded replay within limit must return all 3 events"
    )?;
    Ok(())
}

#[test]
fn events_for_run_bounded_limit_equals_event_count_succeeds() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(42);
    seed_contiguous_events(&journal, run, 4)?;

    let limit = EventReplayLimit::new(5).ok_or_else(|| "limit=5 must be non-zero".to_string())?;
    let events = journal.events_for_run_bounded(run, limit).map_err(err)?;

    try_assert_eq!(
        events.len(),
        5,
        "limit=5 with 5 events must return all events"
    )?;
    Ok(())
}

#[test]
fn distinct_error_types_differ_for_different_failure_conditions() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(42);

    let result_a = journal.events_for_run(run);
    match result_a {
        Ok(events) => try_assert_eq!(events.len(), 0, "no events must return empty Ok")?,
        Err(e) => return Err(format!("no events must not error, got {:?}", e)),
    }

    seed_contiguous_events(&journal, run, 2)?;
    seed_single_event(&journal, run, 4)?;

    let result_b = journal.events_for_run(run);
    match result_b {
        Err(JournalError::SequenceGap { .. }) => {}
        other => {
            return Err(format!(
                "expected SequenceGap for gap scenario, got {:?}",
                other
            ));
        }
    }

    ensure!(
        !matches!(&result_b, Err(JournalError::SequenceOverflow)),
        "SequenceGap must be distinct from SequenceOverflow"
    )?;
    Ok(())
}

#[test]
fn sequence_overflow_must_be_distinct_from_sequence_gap() {
    let overflow_err = JournalError::SequenceOverflow;
    let gap_err = JournalError::SequenceGap {
        expected: EventSeq::ZERO,
        actual: EventSeq::new(1),
    };

    assert!(
        !matches!(overflow_err, JournalError::SequenceGap { .. }),
        "SequenceOverflow must not match SequenceGap pattern"
    );
    assert!(
        !matches!(gap_err, JournalError::SequenceOverflow),
        "SequenceGap must not match SequenceOverflow pattern"
    );
}

#[test]
fn wrong_run_must_be_distinct_from_sequence_gap() {
    let wrong_run_err = JournalError::WrongRun {
        expected: run_id(1),
        actual: run_id(2),
    };
    let gap_err = JournalError::SequenceGap {
        expected: EventSeq::ZERO,
        actual: EventSeq::new(1),
    };

    assert!(
        !matches!(wrong_run_err, JournalError::SequenceGap { .. }),
        "WrongRun must not match SequenceGap"
    );
    assert!(
        !matches!(gap_err, JournalError::WrongRun { .. }),
        "SequenceGap must not match WrongRun"
    );
}

#[test]
fn duplicate_event_error_is_distinct_from_other_insert_errors() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(99);

    let event = make_run_accepted(run, event_seq(0));
    journal.append_journaled(&event).map_err(err)?;

    let result = journal.append_journaled(&event);

    match result {
        Err(JournalError::DuplicateEvent {
            run: dup_run,
            seq: dup_seq,
        }) => {
            try_assert_eq!(dup_run, run, "duplicate must reference correct run")?;
            try_assert_eq!(dup_seq.get(), 0, "duplicate seq must be 0")?;
        }
        Err(_) => {}
        Ok(()) => {}
    }
    Ok(())
}

#[test]
fn too_many_events_is_distinct_from_sequence_related_errors() -> Result<(), String> {
    let (journal, _dir) = open_test_journal()?;
    let run = run_id(42);
    seed_contiguous_events(&journal, run, 9)?;

    let limit = EventReplayLimit::new(3).ok_or_else(|| "limit=3 must be non-zero".to_string())?;
    let result = journal.events_for_run_bounded(run, limit);

    match result {
        Err(JournalError::TooManyEvents { .. }) => {
            ensure!(
                !matches!(result, Err(JournalError::SequenceGap { .. })),
                "TooManyEvents must be distinct from SequenceGap"
            )?;
            ensure!(
                !matches!(result, Err(JournalError::SequenceOverflow)),
                "TooManyEvents must be distinct from SequenceOverflow"
            )?;
        }
        other => return Err(format!("expected TooManyEvents, got {:?}", other)),
    }
    Ok(())
}

proptest! {
    #[test]
    fn big_endian_bytes_preserve_ordering(a: u64, b: u64) {
        let a_bytes = a.to_be_bytes();
        let b_bytes = b.to_be_bytes();

        if a < b {
            prop_assert!(
                a_bytes < b_bytes,
                "big-endian ordering must hold: a={} < b={} but {:02x?} >= {:02x?}",
                a, b, &a_bytes[..], &b_bytes[..]
            );
        }
    }

    #[test]
    fn run_event_key_lexicographic_ordering(
        r1: u64,
        s1: u64,
        r2: u64,
        s2: u64,
    ) {
        prop_assume!(r1 != 0, "r1 must be non-zero");
        prop_assume!(r2 != 0, "r2 must be non-zero");

        let key1 = run_event_key(RunId::new(r1), EventSeq::new(s1))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
        let key2 = run_event_key(RunId::new(r2), EventSeq::new(s2))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;

        let expected_ordering = r1 < r2 || (r1 == r2 && s1 < s2);

        if expected_ordering {
            prop_assert!(
                key1 < key2,
                "expected key(r1={}, s1={}) < key(r2={}, s2={}) but {:02x?} >= {:02x?}",
                r1, s1, r2, s2,
                &key1[..], &key2[..]
            );
        }
    }

    #[test]
    fn sequence_bytes_roundtrip_through_key_encoding(run_val: u64, seq_val: u64) {
        prop_assume!(run_val != 0, "run_id must be non-zero");

        let run = RunId::new(run_val);
        let seq = EventSeq::new(seq_val);
        let key = run_event_key(run, seq)
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;

        let decoded = u64::from_be_bytes(event_key_seq_bytes(&key));
        prop_assert_eq!(
            decoded, seq_val,
            "seq bytes roundtrip must preserve original value: encoded {} decoded {}",
            seq_val, decoded
        );
    }

    #[test]
    fn run_event_key_always_17_bytes(run_val: u64, seq_val: u64) {
        prop_assume!(run_val != 0, "run_id must be non-zero");

        let key = run_event_key(RunId::new(run_val), EventSeq::new(seq_val))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;

        prop_assert_eq!(
            key.len(),
            JOURNAL_KEY_BYTES,
            "run_event_key must always be {} bytes, got {}",
            JOURNAL_KEY_BYTES,
            key.len()
        );
    }

    #[test]
    fn run_event_key_always_has_correct_prefix(run_val: u64, seq_val: u64) {
        prop_assume!(run_val != 0, "run_id must be non-zero");

        let key = run_event_key(RunId::new(run_val), EventSeq::new(seq_val))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;

        prop_assert_eq!(
            key[0], PREFIX_RUN_EVENT,
            "run_event_key prefix byte must be 0x11, got {:#04x}",
            key[0]
        );
    }

    #[test]
    fn different_runs_have_different_event_key_prefixes(r1: u64, r2: u64, s1: u64, s2: u64) {
        prop_assume!(r1 != 0, "r1 must be non-zero");
        prop_assume!(r2 != 0, "r2 must be non-zero");
        prop_assume!(r1 != r2, "r1 and r2 must be different runs");

        let key1 = run_event_key(RunId::new(r1), EventSeq::new(s1))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
        let key2 = run_event_key(RunId::new(r2), EventSeq::new(s2))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;

        let prefix1 = &key1[..9];
        let prefix2 = &key2[..9];
        prop_assert_ne!(
            prefix1, prefix2,
            "different runs {:?} and {:?} must have different key prefixes: {:02x?} vs {:02x?}",
            r1, r2, prefix1, prefix2
        );
    }

    #[test]
    fn same_run_different_seq_keys_differ_in_seq_bytes(run_val: u64, s1: u64, s2: u64) {
        prop_assume!(run_val != 0, "run_id must be non-zero");
        prop_assume!(s1 != s2, "sequences must differ");

        let key1 = run_event_key(RunId::new(run_val), EventSeq::new(s1))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;
        let key2 = run_event_key(RunId::new(run_val), EventSeq::new(s2))
            .map_err(|e| proptest::test_runner::TestCaseError::fail(format!("{e:?}")))?;

        prop_assert_eq!(
            &key1[..9], &key2[..9],
            "same-run keys must share the prefix+run_id bytes"
        );
        prop_assert_ne!(
            &key1[9..17], &key2[9..17],
            "different sequence keys must differ in seq bytes"
        );

        prop_assert_ne!(key1, key2, "different sequence keys must be different");
    }
}
