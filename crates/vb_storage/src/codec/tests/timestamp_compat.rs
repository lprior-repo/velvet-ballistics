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

fn unhex(text: &str) -> Vec<u8> {
    let (pairs, remainder) = text.as_bytes().as_chunks::<2>();
    assert!(remainder.is_empty());
    pairs
        .iter()
        .map(|pair| {
            let digits = std::str::from_utf8(pair).expect("ASCII hex fixture");
            u8::from_str_radix(digits, 16).expect("hex byte")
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

fn check_bytes(kind: RecordKind, event: &JournalEvent, payload: &[u8], record: &[u8]) {
    let decoded = postcard::from_bytes::<JournalEvent>(payload).expect("legacy postcard");
    assert_eq!(&decoded, event);
    assert_eq!(
        postcard::to_allocvec(event).expect("encode payload"),
        payload
    );
    let (header, stored) = decode_record::<JournalEvent>(record, MAGIC_JOURNAL_EVENT, 4096)
        .expect("legacy journal record");
    assert_eq!(header.record_kind, kind.id());
    assert_eq!(header.sequence, 42);
    assert_eq!(&stored, event);
    let encoded =
        encode_record(MAGIC_JOURNAL_EVENT, kind, 42, &stored, 4096).expect("encode journal record");
    assert_eq!(encoded, record);
}

fn check_json(kind: RecordKind, event: &JournalEvent, json: &str) {
    assert_eq!(serde_json::to_string(event).expect("encode event"), json);
    // Historical JSON output uses names. The input visitor expects numeric keys.
    let numeric = json.replacen(&format!("{kind:?}"), &kind.id().to_string(), 1);
    let decoded = serde_json::from_str::<JournalEvent>(&numeric).expect("numeric event key");
    assert_eq!(&decoded, event);
}

#[test]
fn timestamped_journal_events_preserve_pre_migration_bytes() {
    let mut rows = FIXTURES.lines().peekable();
    for _ in 0..25 {
        let mut first = rows.peek().expect("timestamp triple").split('\t');
        let seconds = first.next().expect("seconds").parse().expect("i64");
        let nanos = first.next().expect("nanos").parse().expect("u32");
        let timestamp = UtcTimestamp::from_timestamp(seconds, nanos).expect("legacy instant");
        for (kind, event) in events(timestamp) {
            let mut row = rows.next().expect("complete event triple").split('\t');
            assert_eq!(
                row.next().expect("seconds"),
                timestamp.timestamp().to_string()
            );
            assert_eq!(
                row.next().expect("nanos"),
                timestamp.timestamp_subsec_nanos().to_string()
            );
            assert_eq!(row.next().expect("kind"), format!("{kind:?}"));
            check_json(kind, &event, row.next().expect("JSON"));
            let payload = unhex(row.next().expect("payload"));
            let record = unhex(row.next().expect("record"));
            assert_eq!(row.next(), None);
            check_bytes(kind, &event, &payload, &record);
        }
    }
    assert!(rows.next().is_none());
}
