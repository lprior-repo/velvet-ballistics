use vb_core::{SlotIdx, SlotValue, Taint};

use crate::EventSeq;
use crate::recovery::types::{RecoveredSlotEntry, RecoveryError, RecoveryResult};
use crate::slot_extra::DecodedSlotWrittenExtra;

use super::super::accumulator::FrameSeedAccumulator;
use super::max_slot;

mod metadata;

fn recovered_slot_taint(
    slot: SlotIdx,
    value: SlotValue,
    extra: &Option<Vec<u8>>,
) -> RecoveryResult<(Taint, bool)> {
    let classified = match extra
        .as_deref()
        .map(crate::slot_extra::decode_slot_written_extra)
    {
        None => metadata::Extra::Absent,
        Some(Ok(DecodedSlotWrittenExtra::Envelope(envelope))) => {
            metadata::Extra::Envelope(envelope.taint)
        }
        Some(Ok(DecodedSlotWrittenExtra::LegacyFrameExtra(_))) => metadata::Extra::LegacyFrame,
        Some(Err(_)) => metadata::Extra::Corrupt,
    };
    metadata::resolve(classified, legacy_slot_taint(value))
        .ok_or(RecoveryError::CorruptSlotTaint { slot })
}

pub(crate) fn legacy_slot_taint(_value: SlotValue) -> Taint {
    Taint::Secret
}

pub(in crate::recovery::replay::summary) fn record_slot_write(
    mut accumulator: FrameSeedAccumulator,
    at: EventSeq,
    slot: SlotIdx,
    value: &Option<Vec<u8>>,
    extra: &Option<Vec<u8>>,
) -> RecoveryResult<FrameSeedAccumulator> {
    accumulator.max_slot_idx = max_slot(accumulator.max_slot_idx, slot);
    match value
        .as_ref()
        .map(|bytes| crate::recovery::hydrate_support::decode_postcard_exact::<SlotValue>(bytes))
    {
        Some(Ok(slot_value)) => {
            let (taint, unsupported) = recovered_slot_taint(slot, slot_value, extra)?;
            accumulator.capture_slot(
                at,
                RecoveredSlotEntry {
                    slot,
                    value: slot_value,
                    taint,
                },
            );
            accumulator.event_slot_taint_unsupported =
                metadata::after_write(accumulator.event_slot_taint_unsupported, unsupported);
            Ok(accumulator)
        }
        Some(Err(_)) | None => {
            accumulator.missing_slot_values = true;
            Ok(accumulator)
        }
    }
}

#[cfg(test)]
mod tests;
