use crate::RecordKind;
use crate::codec::{decode_record, encode_record, validate_known_record_kind};
use crate::constants::DIGEST_BYTES;
use crate::records::BlobRecord;
use blake3::Hasher;
use proptest::prelude::*;

use crate::constants::MAGIC_BLOB;

const MAX_PAYLOAD: u32 = 65536;

fn test_digest(data: &[u8]) -> [u8; DIGEST_BYTES] {
    let mut hasher = Hasher::new();
    hasher.update(data);
    *hasher.finalize().as_bytes()
}

proptest! {
    #[test]
    fn blob_content_roundtrip(data in "[a-zA-Z0-9 ]{0,5000}") {
        let bytes = data.as_bytes();
        let digest = test_digest(bytes);
        let record = BlobRecord {
            digest,
            bytes: bytes.to_vec(),
        };
        let encoded = encode_record(MAGIC_BLOB, RecordKind::Blob, 1, &record, MAX_PAYLOAD)?;

        let decoded = decode_record(&encoded, MAGIC_BLOB, MAX_PAYLOAD)?;
        let envelope = decoded.0;
        let result: BlobRecord = decoded.1;

        prop_assert_eq!(envelope.record_kind, 40);
        prop_assert_eq!(result.digest, record.digest);
        prop_assert_eq!(result.bytes, record.bytes);
    }
}

proptest! {
    #[test]
    fn binary_blob_roundtrip(bytes in "[a-zA-Z0-9 ]{0,1000}") {
        let data: Vec<u8> = bytes.bytes().collect();
        let digest = test_digest(&data);
        let record = BlobRecord {
            digest,
            bytes: data.clone(),
        };
        let encoded = encode_record(MAGIC_BLOB, RecordKind::Blob, 1, &record, MAX_PAYLOAD)?;

        let decoded = decode_record(&encoded, MAGIC_BLOB, MAX_PAYLOAD)?;
        let envelope = decoded.0;
        let result: BlobRecord = decoded.1;

        prop_assert_eq!(envelope.record_kind, 40);
        prop_assert_eq!(result.bytes, data);
    }
}

proptest! {
    #[test]
    fn known_kind_validation(kind in 0u16..=65535) {
        let known = crate::codec::is_known_record_kind(kind);
        let validate_result = validate_known_record_kind(kind);
        prop_assert_eq!(known, validate_result.is_ok());
    }
}

#[test]
fn empty_blob_roundtrip() -> crate::test_assertions::TestResult {
    let digest = test_digest(&[]);
    let record = BlobRecord {
        digest,
        bytes: vec![],
    };
    let encoded = encode_record(MAGIC_BLOB, RecordKind::Blob, 1, &record, MAX_PAYLOAD)?;

    let decoded = decode_record(&encoded, MAGIC_BLOB, MAX_PAYLOAD)?;
    let result: BlobRecord = decoded.1;
    check_assert_eq!(result.bytes, Vec::<u8>::new());
    Ok(())
}
