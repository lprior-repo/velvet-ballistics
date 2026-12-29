#![forbid(unsafe_code)]
use super::*;

#[test]
fn batch_constructed_with_default_constructor_is_empty() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let batch = journal.batch();
    check_assert_eq!(batch.len(), 0, "new batch must have zero length");
    check_condition!(batch.is_empty(), "new batch must be empty");
    Ok(())
}

#[test]
fn batch_constructed_via_new_starts_empty() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let batch = JournalWriteBatch::new(&journal);
    check_assert_eq!(batch.len(), 0);
    check_condition!(batch.is_empty());
    Ok(())
}

#[test]
fn encode_record_returns_at_least_record_header_bytes() -> crate::test_assertions::TestResult {
    let (_temp, _journal) = temp_journal()?;
    let run = RunId::new(1);
    let event = make_event(run, 0);
    let value = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    check_condition!(
        value.len() >= RECORD_HEADER_BYTES,
        "encoded len {} must be >= RECORD_HEADER_BYTES ({})",
        value.len(),
        RECORD_HEADER_BYTES
    );
    check_condition!(
        value.len() > RECORD_HEADER_BYTES,
        "encoded len {} must exceed header (has payload)",
        value.len()
    );
    Ok(())
}

#[test]
fn encoded_length_exceeds_postcard_payload_length() -> crate::test_assertions::TestResult {
    let (_temp, _journal) = temp_journal()?;
    let run = RunId::new(2);
    let event = make_event(run, 0);
    let value = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let postcard_len = postcard::to_allocvec(&event)?.len();
    check_condition!(
        value.len() > postcard_len,
        "encoded len {} must exceed payload len {}",
        value.len(),
        postcard_len
    );
    check_assert_eq!(
        value.len() - postcard_len,
        RECORD_HEADER_BYTES,
        "difference must be exactly RECORD_HEADER_BYTES (60)"
    );
    Ok(())
}

#[test]
fn accounting_uses_full_encoded_length_not_payload_length() -> crate::test_assertions::TestResult {
    let (_temp, journal) = temp_journal()?;
    let run = RunId::new(3);
    let event = make_event(run, 0);
    let value = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &event,
        MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;
    let full_len = value.len();
    let postcard_len = postcard::to_allocvec(&event)?.len();
    check_condition!(
        full_len > postcard_len,
        "full encoded len {full_len} must be greater than payload-only len {postcard_len}"
    );
    let mut batch = journal.batch();
    batch.append_event(&event)?;
    check_assert_eq!(batch.staged_event_bytes(), u64::try_from(full_len)?);
    Ok(())
}

#[test]
fn encode_record_rejects_oversize_payload_with_payload_too_large()
-> crate::test_assertions::TestResult {
    let (_temp, _journal) = temp_journal()?;
    let run = RunId::new(4);
    let event = make_event(run, 0);
    let result = encode_record(
        MAGIC_JOURNAL_EVENT,
        RecordKind::RunAccepted,
        0,
        &event,
        0u32,
    );
    check_condition!(
        matches!(result, Err(JournalError::PayloadTooLarge { .. })),
        "must return PayloadTooLarge when max=0, got {result:?}"
    );
    Ok(())
}

#[test]
fn encode_record_accepts_payload_at_exact_cap() -> crate::test_assertions::TestResult {
    let run = RunId::new(5);
    let event = make_event(run, 0);
    let cap = u32::try_from(postcard::to_allocvec(&event)?.len())?;
    let encode = |max| encode_record(MAGIC_JOURNAL_EVENT, RecordKind::RunAccepted, 0, &event, max);
    let encoded = encode(cap)?;
    check_assert_eq!(encoded.len() - RECORD_HEADER_BYTES, usize::try_from(cap)?);
    let result = encode(cap - 1);
    check_condition!(
        matches!(result, Err(JournalError::PayloadTooLarge { len, max }) if len == cap && max == cap - 1),
        "one byte below payload size: {result:?}"
    );
    Ok(())
}
