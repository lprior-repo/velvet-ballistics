use super::{
    ConstValue, EventSeq, JournalEvent, MAGIC_JOURNAL_EVENT, RecordKind, RunId, SlotIdx,
    decode_record, encode_record,
};
use vb_core::UtcTimestamp;

// Captured with Chrono 0.4.44 before migrating the journal. Each row stores
// Unix seconds, subsecond nanos (including leap seconds), event name, JSON,
// postcard payload and full record. Different inputs can normalize to the
// same UTC instant, so some of the 25 input triples have identical bytes.
const FIXTURES: &str = include_str!("journal_timestamps.tsv");

fn unhex(text: &str) -> crate::test_assertions::TestResult<Vec<u8>> {
    let (pairs, remainder) = text.as_bytes().as_chunks::<2>();
    check_condition!(remainder.is_empty());
    pairs
        .iter()
        .map(|pair| {
            let digits = std::str::from_utf8(pair)?;
            Ok(u8::from_str_radix(digits, 16)?)
        })
        .collect()
}

fn events(timestamp: UtcTimestamp) -> [(RecordKind, JournalEvent); 3] {
    let run = RunId::new(7);
    let seq = EventSeq::new(42);
    [
        (
            RecordKind::RunResumed,
            JournalEvent::RunResumed {
                run,
                seq,
                timestamp,
            },
        ),
        (
            RecordKind::RunRetried,
            JournalEvent::RunRetried {
                run,
                seq,
                timestamp,
            },
        ),
        (
            RecordKind::RunAnswered,
            JournalEvent::RunAnswered {
                run,
                seq,
                timestamp,
                slot_idx: SlotIdx::new(2),
                answer: ConstValue::Bool(true),
            },
        ),
    ]
}

fn check_bytes(
    kind: RecordKind,
    event: &JournalEvent,
    payload: &[u8],
    record: &[u8],
) -> crate::test_assertions::TestResult {
    let decoded = postcard::from_bytes::<JournalEvent>(payload)?;
    check_assert_eq!(&decoded, event);
    check_assert_eq!(postcard::to_allocvec(event)?, payload);
    let (header, stored) = decode_record::<JournalEvent>(record, MAGIC_JOURNAL_EVENT, 4096)?;
    check_assert_eq!(header.record_kind, kind.id());
    check_assert_eq!(header.sequence, 42);
    check_assert_eq!(&stored, event);
    let encoded = encode_record(MAGIC_JOURNAL_EVENT, kind, 42, &stored, 4096)?;
    check_assert_eq!(encoded, record);
    Ok(())
}

fn check_json(
    kind: RecordKind,
    event: &JournalEvent,
    json: &str,
) -> crate::test_assertions::TestResult {
    check_assert_eq!(serde_json::to_string(event)?, json);
    // Historical JSON output uses names. The input visitor expects numeric keys.
    let numeric = json.replacen(&format!("{kind:?}"), &kind.id().to_string(), 1);
    let decoded = serde_json::from_str::<JournalEvent>(&numeric)?;
    check_assert_eq!(&decoded, event);
    Ok(())
}

#[test]
fn timestamped_journal_events_preserve_pre_migration_bytes() -> crate::test_assertions::TestResult {
    let mut rows = FIXTURES.lines().peekable();
    for _ in 0..25 {
        let mut first = rows.peek().ok_or("timestamp triple")?.split('\t');
        let seconds = first.next().ok_or("seconds")?.parse()?;
        let nanos = first.next().ok_or("nanos")?.parse()?;
        let timestamp = UtcTimestamp::from_timestamp(seconds, nanos).ok_or("legacy instant")?;
        for (kind, event) in events(timestamp) {
            let mut row = rows.next().ok_or("complete event triple")?.split('\t');
            check_assert_eq!(
                row.next().ok_or("seconds")?,
                timestamp.timestamp().to_string()
            );
            check_assert_eq!(
                row.next().ok_or("nanos")?,
                timestamp.timestamp_subsec_nanos().to_string()
            );
            check_assert_eq!(row.next().ok_or("kind")?, format!("{kind:?}"));
            check_json(kind, &event, row.next().ok_or("JSON")?)?;
            let payload = unhex(row.next().ok_or("payload")?)?;
            let record = unhex(row.next().ok_or("record")?)?;
            check_assert_eq!(row.next(), None);
            check_bytes(kind, &event, &payload, &record)?;
        }
    }
    check_condition!(rows.next().is_none());
    Ok(())
}
