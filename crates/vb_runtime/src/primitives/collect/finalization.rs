/// Magic prefix of the terminal finalization marker carried in a collect
/// slot-write frame extra. Raw pagination-state bytes never carry it, so
/// the classifier can tell the two frame-extra kinds apart.
const FINALIZATION_EXTRA_PREFIX: [u8; 5] = *b"VBCF\x01";

/// Encode the terminal finalization marker naming `collector_slot`.
pub(crate) fn encode_finalization_extra(collector_slot: SlotIdx) -> Result<Vec<u8>, EngineError> {
    let payload = postcard::to_allocvec(&collector_slot).map_err(|_| {
        EngineError::InternalInvariantViolation {
            reason: "collect finalization encode failed".into(),
        }
    })?;
    Ok(FINALIZATION_EXTRA_PREFIX.into_iter().chain(payload).collect())
}

/// Classify a frame extra as a terminal finalization marker. Returns
/// `None` when the bytes are not a finalization marker, and `Some(Err(_))`
/// when the marker prefix is present but the trailing slot payload is
/// malformed or carries trailing bytes.
pub(crate) fn decode_finalization_extra(
    run_id: RunId,
    collector_slot: SlotIdx,
    event_seq: Option<EventSeq>,
    extra: &[u8],
) -> Option<Result<SlotIdx, EngineError>> {
    let (prefix, payload) = extra.split_at_checked(FINALIZATION_EXTRA_PREFIX.len())?;
    if prefix != FINALIZATION_EXTRA_PREFIX {
        return None;
    }
    Some(match postcard::take_from_bytes::<SlotIdx>(payload) {
        Ok((slot, [])) => Ok(slot),
        _ => Err(finalization_decode_failed(run_id, collector_slot, event_seq)),
    })
}

fn finalization_decode_failed(
    run_id: RunId,
    collector_slot: SlotIdx,
    event_seq: Option<EventSeq>,
) -> EngineError {
    EngineError::CollectExtraHydrationFailed {
        kind: CollectExtraHydrationFailureKind::DecodeFailed,
        run_id,
        collector_slot,
        event_seq,
    }
}
