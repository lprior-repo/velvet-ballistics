#![forbid(unsafe_code)]

use crate::{
    error::JournalError,
    events::JournalEvent,
    records::RecordKind,
    types::{EventSeq, RecordEnvelope},
};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub(crate) mod sequence;

pub(crate) mod envelope;
pub(crate) mod header;
pub(crate) mod payload;
pub(crate) mod validation;

mod kind_parity;

pub use self::kind_parity::EnforceKindParity;

#[cfg(fuzzing)]
pub mod fuzz_validation {

    use crate::JournalError;

    pub const fn is_known_record_kind(kind: u16) -> bool {
        super::validation::is_known_record_kind(kind)
    }

    pub fn validate_known_kind(kind: u16) -> Result<(), JournalError> {
        super::validation::validate_known_kind(kind)
    }

    pub fn validate_kind_family(magic: u32, kind: u16) -> Result<(), JournalError> {
        super::validation::validate_kind_family(magic, kind)
    }
}

pub use self::header::{decode_record_header, encode_record_header};
pub use self::payload::verify_digest_match;

pub const fn is_known_record_kind(kind: u16) -> bool {
    self::validation::is_known_record_kind(kind)
}

pub fn validate_known_record_kind(kind: u16) -> Result<(), JournalError> {
    self::validation::validate_known_kind(kind)
}

pub fn validate_record_kind_family(magic: u32, kind: u16) -> Result<(), JournalError> {
    self::validation::validate_kind_family(magic, kind)
}

pub fn encode_record<T: Serialize>(
    magic: u32,
    kind: RecordKind,
    sequence: u64,
    payload: &T,
    max_payload_len: u32,
) -> Result<Vec<u8>, JournalError> {
    if kind == RecordKind::RunContinuation {
        return Err(JournalError::InvalidEvent);
    }
    validate_record_kind_family(magic, kind.id())?;
    let payload_bytes = postcard::to_allocvec(payload).map_err(JournalError::Encode)?;
    let payload_len = self::payload::payload_len_u32(payload_bytes.len(), max_payload_len)?;
    self::payload::encode_record_payload(magic, kind, sequence, &payload_bytes, payload_len)
}

pub fn decode_record<T>(
    bytes: &[u8],
    expected_magic: u32,
    max_payload_len: u32,
) -> Result<(RecordEnvelope, T), JournalError>
where
    T: DeserializeOwned + EnforceKindParity,
{
    let checked = self::payload::CheckedHeader::parse(bytes, expected_magic, max_payload_len)?;
    if checked.header().record_kind == RecordKind::RunContinuation.id() {
        return Err(JournalError::InvalidEvent);
    }
    let (envelope, payload) = checked.into_payload()?;
    let (value, remainder) = T::decode_payload(&envelope, payload)?;
    if !remainder.is_empty() {
        return Err(JournalError::PostcardDecodeFailed(
            postcard::Error::DeserializeBadEncoding,
        ));
    }
    T::enforce_kind_parity(&envelope, &value)?;
    Ok((envelope, value))
}

pub fn validate_journal_event_record_kind(
    envelope: &RecordEnvelope,
    event: &JournalEvent,
) -> Result<(), JournalError> {
    let payload_kind = event.record_kind().id();
    if matches!(
        crate::event_parity::parity(true, envelope.record_kind == payload_kind, false),
        crate::event_parity::Parity::Exact
    ) {
        Ok(())
    } else {
        Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind: envelope.record_kind,
            payload_kind,
        })
    }
}

pub(crate) fn validate_decoded_journal_event_record_kind(
    envelope: &RecordEnvelope,
    event: &JournalEvent,
) -> Result<(), JournalError> {
    let payload_kind = event.record_kind().id();
    if !matches!(
        crate::event_parity::parity(
            true,
            envelope.record_kind == payload_kind,
            crate::events::is_schema_one_shared_envelope_compatible(envelope, event)
        ),
        crate::event_parity::Parity::Mismatch
    ) {
        Ok(())
    } else {
        Err(JournalError::RecordKindPayloadMismatch {
            envelope_kind: envelope.record_kind,
            payload_kind,
        })
    }
}

pub fn decode_journal_event(
    bytes: &[u8],
    expected_magic: u32,
    max_payload_len: u32,
) -> Result<(RecordEnvelope, JournalEvent), JournalError> {
    let (envelope, event) = decode_record::<JournalEvent>(bytes, expected_magic, max_payload_len)?;
    validate_decoded_journal_event_record_kind(&envelope, &event)?;
    if !event.is_valid() {
        return Err(JournalError::InvalidEvent);
    }
    if envelope.sequence != event.seq().get() {
        return Err(JournalError::ReplayEnvelopeSequenceMismatch {
            run: event.run_id(),
            envelope_seq: envelope.sequence,
            payload_seq: event.seq().get(),
        });
    }
    Ok((envelope, event))
}

pub(crate) fn next_seq(seq: EventSeq) -> Result<EventSeq, JournalError> {
    sequence::successor(seq.get())
        .map(EventSeq::new)
        .ok_or(JournalError::SequenceOverflow)
}

pub(crate) fn validate_replayed_event(
    run: vb_core::RunId,
    expected: EventSeq,
    event: &JournalEvent,
) -> Result<(), JournalError> {
    match sequence::judge(event.run_id() == run, expected.get(), event.seq().get()) {
        sequence::RowOrder::InOrder => Ok(()),
        sequence::RowOrder::WrongRun => Err(JournalError::WrongRun {
            expected: run,
            actual: event.run_id(),
        }),
        sequence::RowOrder::Gap => Err(JournalError::SequenceGap {
            expected,
            actual: event.seq(),
        }),
    }
}

#[cfg(test)]
mod decode_model;

#[cfg(test)]
mod tests;

#[cfg(test)]
#[path = "proptest_roundtrip.rs"]
mod proptest_roundtrip;

#[cfg(flux)]
pub mod flux_validation;

#[test]
fn sequence_successor_wide_reference() -> Result<(), Box<dyn std::error::Error>> {
    for shift in 0..64 {
        for n in [1u64 << shift, u64::MAX >> shift, u64::MAX - (1u64 << shift)] {
            let expected = u64::try_from(u128::from(n) + 1).ok();
            match (next_seq(EventSeq::new(n)), expected) {
                (Ok(seq), Some(want)) if seq.get() == want => {}
                (Err(JournalError::SequenceOverflow), None) => {}
                _ => return Err("successor mismatch".into()),
            }
        }
    }
    Ok(())
}
