#![forbid(unsafe_code)]

use vb_core::Taint;

pub const SLOT_WRITTEN_EXTRA_PREFIX: &[u8; 5] = b"VBSE\x01";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SlotWrittenExtraError {
    EncodeFailed,
    AllocationFailed,
    DecodeFailed,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SlotWrittenExtraEnvelope {
    pub taint: Taint,
    pub frame_extra: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodedSlotWrittenExtra<'a> {
    Envelope(SlotWrittenExtraEnvelope),
    LegacyFrameExtra(&'a [u8]),
}

pub fn encode_slot_written_extra(
    taint: Taint,
    frame_extra: Option<Vec<u8>>,
) -> Result<Vec<u8>, SlotWrittenExtraError> {
    let envelope = SlotWrittenExtraEnvelope { taint, frame_extra };
    let payload =
        postcard::to_allocvec(&envelope).map_err(|_| SlotWrittenExtraError::EncodeFailed)?;
    let capacity = SLOT_WRITTEN_EXTRA_PREFIX
        .len()
        .checked_add(payload.len())
        .ok_or(SlotWrittenExtraError::AllocationFailed)?;
    let mut out = Vec::new();
    out.try_reserve(capacity)
        .map_err(|_| SlotWrittenExtraError::AllocationFailed)?;
    out.extend_from_slice(SLOT_WRITTEN_EXTRA_PREFIX);
    out.extend_from_slice(&payload);
    Ok(out)
}

pub fn decode_slot_written_extra(
    bytes: &[u8],
) -> Result<DecodedSlotWrittenExtra<'_>, SlotWrittenExtraError> {
    match bytes.strip_prefix(SLOT_WRITTEN_EXTRA_PREFIX) {
        Some(payload) => postcard::from_bytes::<SlotWrittenExtraEnvelope>(payload)
            .map(DecodedSlotWrittenExtra::Envelope)
            .map_err(|_| SlotWrittenExtraError::DecodeFailed),
        None => Ok(DecodedSlotWrittenExtra::LegacyFrameExtra(bytes)),
    }
}
