use super::{
    build_record_header, decode_record_header, decode_record_header_unchecked_len,
    digest_from_header, header_prefix_for_crc,
};
use crate::{
    constants::{CURRENT_SCHEMA_VERSION, MAGIC_JOURNAL_EVENT},
    error::JournalError,
    records::RecordKind,
    test_assertions::TestResult,
};

#[test]
fn header_wire_layout_round_trip() -> TestResult {
    let payload: Vec<u8> = (0..=255).collect();
    for len in [0, 1, 31, 32, 255, 256] {
        let body = payload.get(..len).ok_or("missing payload")?;
        let size = u32::try_from(len)?;
        for seq in [0, 1, 0x0102_0304_0506_0708, u64::MAX] {
            let kind = RecordKind::RunAccepted;
            let header = build_record_header(MAGIC_JOURNAL_EVENT, kind, seq, body, size)?;
            let mut wire = Vec::from(MAGIC_JOURNAL_EVENT.to_le_bytes());
            wire.extend(CURRENT_SCHEMA_VERSION.to_le_bytes());
            wire.extend(kind.id().to_le_bytes());
            wire.extend(60_u32.to_le_bytes());
            wire.extend(size.to_le_bytes());
            wire.extend(seq.to_le_bytes());
            let digest = *blake3::hash(body).as_bytes();
            wire.extend(digest);
            let checksum = crc32c::crc32c(&wire);
            wire.extend(checksum.to_le_bytes());
            check_assert_eq!(header.as_slice(), wire.as_slice());
            let decoded = decode_record_header(&wire, MAGIC_JOURNAL_EVENT, size)?;
            check_assert_eq!(decoded.record_kind, kind.id());
            check_assert_eq!(decoded.sequence, seq);
            check_assert_eq!(decoded.payload_len, size);
            check_assert_eq!(decoded.payload_digest, digest);
            check_assert_eq!(decoded.header_checksum, checksum);
        }
    }
    Ok(())
}

#[test]
fn every_header_cut_and_extension() -> TestResult {
    let bytes: Vec<u8> = (0..=255).collect();
    for len in 0..=bytes.len() {
        let raw = bytes.get(..len).ok_or("missing prefix")?;
        if len < 56 {
            check_condition!(matches!(
                header_prefix_for_crc(raw),
                Err(JournalError::UnexpectedEof)
            ));
            check_condition!(matches!(
                digest_from_header(raw),
                Err(JournalError::UnexpectedEof)
            ));
        } else {
            check_assert_eq!(
                header_prefix_for_crc(raw)?,
                bytes.get(..56).ok_or("missing CRC input")?
            );
            check_assert_eq!(
                digest_from_header(raw)?.as_slice(),
                bytes.get(24..56).ok_or("missing digest")?
            );
        }
        if len < 60 {
            check_condition!(matches!(
                decode_record_header_unchecked_len(raw),
                Err(JournalError::UnexpectedEof)
            ));
        } else {
            let header = decode_record_header_unchecked_len(raw)?;
            check_assert_eq!(header.header_checksum, 0x3b3a_3938);
            check_assert_eq!(header.sequence, 0x1716_1514_1312_1110);
        }
    }
    Ok(())
}
