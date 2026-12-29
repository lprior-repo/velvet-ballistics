use crate::codec::header::{build_record_header, decode_record_header};
use crate::{
    constants::{DIGEST_BYTES, RECORD_HEADER_BYTES},
    error::JournalError,
    records::RecordKind,
    types::{RecordEnvelope, RecordHeader},
};

pub fn verify_digest_match(
    payload: &[u8],
    expected_digest: [u8; DIGEST_BYTES],
) -> Result<(), JournalError> {
    check_digest(payload, &expected_digest, blake3::hash)
        .map_err(|_| JournalError::PayloadDigestMismatch)
}

pub(crate) fn payload_len_u32(len: usize, max: u32) -> Result<u32, JournalError> {
    let payload_len = u32::try_from(len).map_err(|_| JournalError::PayloadTooLarge {
        len: 4_294_967_295,
        max,
    })?;
    if !crate::payload_bound::fits_payload(payload_len, max) {
        return Err(JournalError::PayloadTooLarge {
            len: payload_len,
            max,
        });
    }
    Ok(payload_len)
}

pub(crate) fn encode_record_payload(
    magic: u32,
    kind: RecordKind,
    sequence: u64,
    payload: &[u8],
    payload_len: u32,
) -> Result<Vec<u8>, JournalError> {
    let capacity = record_capacity(payload.len()).ok_or(JournalError::PayloadTooLarge {
        len: payload_len,
        max: u32::MAX,
    })?;
    let header = build_record_header(magic, kind, sequence, payload, payload_len)?;
    Ok(frame_payload(&header, payload, capacity))
}

pub(crate) const fn record_capacity(payload_bytes: usize) -> Option<usize> {
    RECORD_HEADER_BYTES.checked_add(payload_bytes)
}

pub(crate) fn frame_payload(
    header: &[u8; RECORD_HEADER_BYTES],
    payload: &[u8],
    capacity: usize,
) -> Vec<u8> {
    let mut encoded = Vec::with_capacity(capacity);
    encoded.extend_from_slice(header);
    encoded.extend_from_slice(payload);
    encoded
}

pub(crate) struct CheckedHeader<'a> {
    header: RecordHeader,
    body: &'a [u8],
}

impl<'a> CheckedHeader<'a> {
    pub(crate) fn parse(bytes: &'a [u8], magic: u32, limit: u32) -> Result<Self, JournalError> {
        let header = decode_record_header(bytes, magic, limit)?;
        let body = bytes
            .get(RECORD_HEADER_BYTES..)
            .ok_or(JournalError::UnexpectedEof)?;
        Ok(Self { header, body })
    }

    pub(crate) fn header(&self) -> &RecordHeader {
        &self.header
    }

    pub(crate) fn into_payload(self) -> Result<(RecordEnvelope, &'a [u8]), JournalError> {
        let header = self.header;
        let body = admit(
            self.body,
            header.payload_len,
            &header.payload_digest,
            blake3::hash,
        )
        .map_err(|reason| match reason {
            Refusal::Short => JournalError::UnexpectedEof,
            Refusal::Trailing => {
                JournalError::PostcardDecodeFailed(postcard::Error::DeserializeBadEncoding)
            }
            Refusal::Digest => JournalError::PayloadDigestMismatch,
        })?;
        Ok((
            RecordEnvelope {
                magic: header.magic,
                schema_version: header.schema_version,
                record_kind: header.record_kind,
                sequence: header.sequence,
            },
            body,
        ))
    }
}

enum Refusal {
    Short,
    Trailing,
    Digest,
}

fn check_digest(
    payload: &[u8],
    expected: &[u8; DIGEST_BYTES],
    hash: impl FnOnce(&[u8]) -> blake3::Hash,
) -> Result<(), Refusal> {
    if hash(payload).as_bytes() == expected {
        Ok(())
    } else {
        Err(Refusal::Digest)
    }
}

fn admit<'a>(
    body: &'a [u8],
    declared: u32,
    expected: &[u8; DIGEST_BYTES],
    hash: impl FnOnce(&[u8]) -> blake3::Hash,
) -> Result<&'a [u8], Refusal> {
    let len = usize::try_from(declared).map_err(|_| Refusal::Short)?;
    match body.len().cmp(&len) {
        std::cmp::Ordering::Less => Err(Refusal::Short),
        std::cmp::Ordering::Greater => Err(Refusal::Trailing),
        std::cmp::Ordering::Equal => {
            check_digest(body, expected, hash)?;
            Ok(body)
        }
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(34)]
fn kani_harness_digest_before_postcard() {
    let bytes: [u8; 4] = kani::any();
    let size = usize::from(kani::any::<u8>()) % 5;
    let declared: u32 = kani::any();
    let stored: [u8; DIGEST_BYTES] = kani::any();
    let actual: [u8; DIGEST_BYTES] = kani::any();
    let mut hashed = None;
    let body = &bytes[..size];
    let result = admit(body, declared, &stored, |input| {
        hashed = Some(input == body);
        blake3::Hash::from_bytes(actual)
    });
    kani::assert(hashed != Some(false), "digest input is the whole body");
    let mut same = true;
    for i in 0..DIGEST_BYTES {
        same &= stored[i] == actual[i];
    }
    kani::assert(
        hashed.is_some() == (size as u32 == declared),
        "hash only exact physical lengths",
    );
    let exact = if (size as u32) < declared {
        matches!(result, Err(Refusal::Short))
    } else if size as u32 > declared {
        matches!(result, Err(Refusal::Trailing))
    } else if !same {
        matches!(result, Err(Refusal::Digest))
    } else {
        matches!(result, Ok(payload) if payload == body)
    };
    kani::assert(exact, "only an intact body reaches the decoder");
    kani::cover!(
        declared == u32::MAX && matches!(result, Err(Refusal::Short)),
        "maximum declared length refused"
    );
    kani::cover!(
        matches!(result, Err(Refusal::Trailing)),
        "trailing physical byte refused"
    );
    kani::cover!(
        matches!(result, Err(Refusal::Digest)),
        "wrong digest refused"
    );
    kani::cover!(size == 0 && result.is_ok(), "empty verified body admitted");
    kani::cover!(size == 4 && result.is_ok(), "full verified body admitted");
}
