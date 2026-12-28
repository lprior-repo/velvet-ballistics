#![forbid(unsafe_code)]

use crate::{codec::payload::CheckedHeader, error::JournalError, types::RecordEnvelope};

#[allow(
    dead_code,
    reason = "inspection-only entry point retained for doctor/filtering workflows"
)]
pub(crate) fn decode_envelope_only(bytes: &[u8]) -> Result<(RecordEnvelope, &[u8]), JournalError> {
    CheckedHeader::parse(
        bytes,
        crate::constants::MAGIC_JOURNAL_EVENT,
        crate::constants::MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
    )?
    .into_payload()
}

#[cfg(test)]
mod tests {

    use super::decode_envelope_only;
    use crate::{
        codec::encode_record_header,
        constants::{MAGIC_JOURNAL_EVENT, MAX_JOURNAL_EVENT_PAYLOAD_BYTES},
        error::JournalError,
        records::RecordKind,
    };

    fn build_valid_record(payload: &[u8]) -> crate::test_assertions::TestResult<Vec<u8>> {
        let header = encode_record_header(
            MAGIC_JOURNAL_EVENT,
            RecordKind::RunAccepted,
            1,
            payload,
            MAX_JOURNAL_EVENT_PAYLOAD_BYTES,
        )?;
        let mut bytes = Vec::with_capacity(
            header
                .len()
                .checked_add(payload.len())
                .ok_or("record length overflow")?,
        );
        bytes.extend_from_slice(&header);
        bytes.extend_from_slice(payload);
        Ok(bytes)
    }

    #[test]
    fn decode_envelope_only_accepts_valid_record() -> crate::test_assertions::TestResult {
        let payload = b"valid payload bytes";
        let record = build_valid_record(payload)?;

        let (envelope, returned_payload) = decode_envelope_only(&record)?;

        check_assert_eq!(envelope.magic, MAGIC_JOURNAL_EVENT);
        check_assert_eq!(envelope.record_kind, RecordKind::RunAccepted.id());
        check_assert_eq!(envelope.sequence, 1);
        check_assert_eq!(returned_payload, payload);
        Ok(())
    }

    #[test]
    fn decode_envelope_only_rejects_corrupted_payload() -> crate::test_assertions::TestResult {
        let original_payload = b"original payload bytes";
        let mut record = build_valid_record(original_payload)?;

        let tampered_offset = record.len() - original_payload.len();
        *record
            .get_mut(tampered_offset)
            .ok_or("record fixture index out of range")? ^= 0xFF;

        let result = decode_envelope_only(&record);

        check_condition!(
            matches!(result, Err(JournalError::PayloadDigestMismatch)),
            "corrupted payload must yield PayloadDigestMismatch, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn decode_envelope_only_rejects_truncated_payload() -> crate::test_assertions::TestResult {
        let payload = b"payload to truncate";
        let mut record = build_valid_record(payload)?;

        let truncated_len = record.len() - 1;
        record.truncate(truncated_len);

        let result = decode_envelope_only(&record);

        check_condition!(
            matches!(result, Err(JournalError::UnexpectedEof)),
            "truncated payload must yield UnexpectedEof, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn decode_envelope_only_rejects_trailing_physical_bytes() -> crate::test_assertions::TestResult
    {
        let payload = b"payload with forged trailing bytes";
        let mut record = build_valid_record(payload)?;
        record.push(0xAA);

        let result = decode_envelope_only(&record);

        check_condition!(
            matches!(
                result,
                Err(JournalError::PostcardDecodeFailed(
                    postcard::Error::DeserializeBadEncoding
                ))
            ),
            "trailing bytes after declared payload_len must be rejected, got {:?}",
            result
        );
        Ok(())
    }

    #[test]
    fn every_single_header_bit_is_checked() -> crate::test_assertions::TestResult {
        let record = build_valid_record(b"nonempty")?;
        decode_envelope_only(&record)?;
        for index in 0..crate::constants::RECORD_HEADER_BYTES {
            for bit in 0..8 {
                let mut malformed = record.clone();
                *malformed.get_mut(index).ok_or("missing header byte")? ^= 1_u8 << bit;
                check_condition!(
                    decode_envelope_only(&malformed).is_err(),
                    "accepted byte {index} bit {bit}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn rejects_well_formed_foreign_envelope() -> crate::test_assertions::TestResult {
        let magic = crate::constants::MAGIC_SNAPSHOT;
        let record = encode_record_header(magic, RecordKind::Snapshot, 1, b"", 0)?;
        check_condition!(
            matches!(decode_envelope_only(&record), Err(JournalError::BadMagic { found }) if found == magic)
        );
        Ok(())
    }
}

#[cfg(test)]
mod wire_properties {
    use crate::codec::payload::encode_record_payload;
    use crate::{
        codec::envelope::decode_envelope_only,
        constants::{MAGIC_JOURNAL_EVENT, RECORD_HEADER_BYTES},
        records::RecordKind,
        test_assertions::TestResult,
    };

    #[test]
    fn every_payload_prefix_round_trips() -> TestResult {
        let bytes: Vec<u8> = (0..=255).rev().collect();
        for len in 0..=bytes.len() {
            let payload = bytes.get(..len).ok_or("missing payload")?;
            let record = encode_record_payload(
                MAGIC_JOURNAL_EVENT,
                RecordKind::RunAccepted,
                u64::MAX,
                payload,
                u32::try_from(len)?,
            )?;
            check_assert_eq!(record.get(RECORD_HEADER_BYTES..), Some(payload));
            let (envelope, decoded) = decode_envelope_only(&record)?;
            check_assert_eq!(envelope.sequence, u64::MAX);
            check_assert_eq!(decoded, payload);
        }
        Ok(())
    }
}
