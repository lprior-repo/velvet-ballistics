use vb_core::RunId;
use vb_storage::{
    constants::{MAGIC_INDEX_RECORD, MAX_PAYLOAD_BYTES},
    journal::FjallJournal,
    records::{IndexStatusRecord, RecordKind},
};

fn make_journal(path: &std::path::Path) -> FjallJournal {
    FjallJournal::open(path, None).expect("open journal")
}

#[test]
fn envelope_survives_close_and_reopen() {
    let tmp = std::env::temp_dir().join(format!("vb_index_env_{}", std::process::id()));
    std::fs::create_dir_all(&tmp).expect("mkdir");

    let journal = make_journal(&tmp);
    let run = RunId::new(1);
    let mut batch = journal.batch().strict();
    batch
        .put_status_index(vb_storage::IndexStatusState::Active, 1000, run)
        .expect("stage status index");
    batch.commit().expect("strictly persist status index");
    drop(journal);

    let journal = make_journal(&tmp);
    let record = journal
        .get_status_index_record(vb_storage::IndexStatusState::Active, 1000, run)
        .expect("get");
    assert!(record.is_some());
    let rec = record.unwrap();
    assert_eq!(rec.run_id, run);
    assert_eq!(rec.state, 1);

    let other_run = RunId::new(2);
    let wrong = journal
        .get_status_index_record(vb_storage::IndexStatusState::Active, 1000, other_run)
        .expect("cross-run read");
    assert!(wrong.is_none(), "different run key should return None");

    let mut corrupt_batch = journal.batch();
    corrupt_batch
        .put_status_index(vb_storage::IndexStatusState::Completed, 2000, other_run)
        .expect("stage");
    corrupt_batch.commit().expect("commit");
    drop(journal);

    let journal = make_journal(&tmp);
    let rec = journal
        .get_status_index_record(vb_storage::IndexStatusState::Completed, 2000, other_run)
        .expect("get");
    assert!(rec.is_some());
    assert_eq!(rec.unwrap().state, 2);
    drop(journal);

    std::fs::remove_dir_all(&tmp).ok();
}

#[test]
fn envelope_validation_catches_corruption() {
    use vb_storage::codec::{decode_record, encode_record};

    let payload = IndexStatusRecord {
        run_id: RunId::new(1),
        state: 1,
    };
    let original = encode_record(
        MAGIC_INDEX_RECORD,
        RecordKind::IndexUpdate,
        1,
        &payload,
        MAX_PAYLOAD_BYTES,
    )
    .expect("encode");

    // Corrupt the payload
    let mut corrupted = original.clone();
    if corrupted.len() > 32 {
        corrupted[32] ^= 0xFF;
    }

    let result =
        decode_record::<IndexStatusRecord>(&corrupted, MAGIC_INDEX_RECORD, MAX_PAYLOAD_BYTES);
    assert!(result.is_err(), "corrupted record should fail validation");
}

#[test]
fn multiple_records_distinct_envelopes() {
    let tmp = std::env::temp_dir().join(format!("vb_index_multi_{}", std::process::id()));
    std::fs::create_dir_all(&tmp).expect("mkdir");

    let journal = make_journal(&tmp);

    let run1 = RunId::new(10);
    let run2 = RunId::new(20);
    let run3 = RunId::new(30);

    journal
        .put_status_index(vb_storage::IndexStatusState::Submitted, 100, run1)
        .expect("put 1");
    journal
        .put_status_index(vb_storage::IndexStatusState::Active, 200, run2)
        .expect("put 2");
    journal
        .put_status_index(vb_storage::IndexStatusState::Completed, 300, run3)
        .expect("put 3");

    // All three should be retrievable and distinct
    let r1 = journal
        .get_status_index_record(vb_storage::IndexStatusState::Submitted, 100, run1)
        .expect("get 1");
    let r2 = journal
        .get_status_index_record(vb_storage::IndexStatusState::Active, 200, run2)
        .expect("get 2");
    let r3 = journal
        .get_status_index_record(vb_storage::IndexStatusState::Completed, 300, run3)
        .expect("get 3");

    assert!(r1.is_some() && r2.is_some() && r3.is_some());
    assert_eq!(r1.unwrap().state, 0);
    assert_eq!(r2.unwrap().state, 1);
    assert_eq!(r3.unwrap().state, 2);

    drop(journal);
    std::fs::remove_dir_all(&tmp).ok();
}

#[test]
fn raw_envelope_bytes_have_correct_structure() {
    use vb_storage::codec::encode_record;

    let payload = IndexStatusRecord {
        run_id: RunId::new(999),
        state: 1,
    };
    let envelope = encode_record(
        MAGIC_INDEX_RECORD,
        RecordKind::IndexUpdate,
        999,
        &payload,
        MAX_PAYLOAD_BYTES,
    )
    .expect("encode");

    // Header: magic(4) + schema_version(4) + kind(4) + header_len(4) + payload_len(4) + crc(4) + sequence(8) = 32
    assert!(
        envelope.len() > 32,
        "envelope must include header and payload"
    );
    // Magic is little-endian u32
    assert_eq!(envelope[0], 88); // 0x58 = 'X'
    assert_eq!(envelope[1], 73); // 0x49 = 'I'
    assert_eq!(envelope[2], 66); // 0x42 = 'B'
    assert_eq!(envelope[3], 86); // 0x56 = 'V'
}
