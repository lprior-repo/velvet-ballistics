#![forbid(unsafe_code)]

use crate::{
    codec::header::decode_record_header,
    codec::payload::verify_digest_match,
    constants::RECORD_HEADER_BYTES,
    error::JournalError,
    types::{RecordEnvelope, RecordHeader},
};

#[allow(
    dead_code,
    reason = "inspection-only entry point retained for doctor/filtering workflows"
)]
pub(crate) fn decode_envelope_only(bytes: &[u8]) -> Result<(RecordEnvelope, &[u8]), JournalError> {
    let header: RecordHeader = decode_record_header(
        bytes,
        crate::constants::MAGIC_JOURNAL_EVENT,
        crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?;

    let payload_start = RECORD_HEADER_BYTES;
    let payload_len: usize = header
        .payload_len
        .try_into()
        .map_err(|_| JournalError::UnexpectedEof)?;
    let payload_end = payload_start
        .checked_add(payload_len)
        .ok_or(JournalError::UnexpectedEof)?;
    let raw_payload = bytes
        .get(payload_start..payload_end)
        .ok_or(JournalError::UnexpectedEof)?;
    if bytes.len() != payload_end {
        return Err(JournalError::PostcardDecodeFailed(
            postcard::Error::DeserializeBadEncoding,
        ));
    }

    verify_digest_match(raw_payload, header.payload_digest)?;

    let envelope = RecordEnvelope {
        magic: header.magic,
        schema_version: header.schema_version,
        record_kind: header.record_kind,
        sequence: header.sequence,
    };

    Ok((envelope, raw_payload))
}

#[cfg(test)]
#[allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::as_conversions
)]
mod tests {

    use super::decode_envelope_only;
    use crate::{
        codec::encode_record_header,
        constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES},
        error::JournalError,
        records::RecordKind,
    };

    fn build_valid_record(payload: &[u8]) -> Vec<u8> {
        let header = encode_record_header(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            1,
            payload,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )
        .expect("encode_record_header must succeed for valid inputs");
        let mut bytes = Vec::with_capacity(header.len() + payload.len());
        bytes.extend_from_slice(&header);
        bytes.extend_from_slice(payload);
        bytes
    }

    #[test]
    fn decode_envelope_only_accepts_valid_record() {
        let payload = b"valid payload bytes";
        let record = build_valid_record(payload);

        let (envelope, returned_payload) =
            decode_envelope_only(&record).expect("valid record must decode");

        assert_eq!(envelope.magic, MAGIC_JOURNAL_EVENT);
        assert_eq!(envelope.record_kind, RecordKind::RunAccepted.id());
        assert_eq!(envelope.sequence, 1);
        assert_eq!(returned_payload, payload);
    }

    #[test]
    fn decode_envelope_only_rejects_corrupted_payload() {
        let original_payload = b"original payload bytes";
        let mut record = build_valid_record(original_payload);

        let tampered_offset = record.len() - original_payload.len();
        record[tampered_offset] ^= 0xFF;

        let result = decode_envelope_only(&record);

        assert!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "corrupted payload must yield PayloadDigestMismatch, got {:?}",
            result
        );
    }

    #[test]
    fn decode_envelope_only_rejects_truncated_payload() {
        let payload = b"payload to truncate";
        let mut record = build_valid_record(payload);

        let truncated_len = record.len() - 1;
        record.truncate(truncated_len);

        let result = decode_envelope_only(&record);

        assert!(
            matches!(result, Err(JournalError::UnexpectedEof)),
            "truncated payload must yield UnexpectedEof, got {:?}",
            result
        );
    }

    #[test]
    fn decode_envelope_only_rejects_trailing_physical_bytes() {
        let payload = b"payload with forged trailing bytes";
        let mut record = build_valid_record(payload);
        record.push(0xAA);

        let result = decode_envelope_only(&record);

        assert!(
            matches!(
                result,
                Err(JournalError::PostcardDecodeFailed(
                    postcard::Error::DeserializeBadEncoding
                ))
            ),
            "trailing bytes after declared payload_len must be rejected, got {:?}",
            result
        );
    }
}
