use vb_core::{SlotIdx, SlotValue, Taint};

use crate::EventSeq;
use crate::recovery::types::{RecoveredSlotEntry, RecoveryError, RecoveryResult};
use crate::slot_extra::DecodedSlotWrittenExtra;

use super::super::accumulator::FrameSeedAccumulator;
use super::max_slot;

#[derive(Debug, Clone, Copy)]
struct RecoveredSlotTaint {
    taint: Taint,
    unsupported: bool,
}

fn recovered_slot_taint(
    slot: SlotIdx,
    value: SlotValue,
    extra: &Option<Vec<u8>>,
) -> RecoveryResult<RecoveredSlotTaint> {
    match extra {
        Some(bytes) => decoded_slot_taint(slot, value, bytes),
        None => Ok(legacy_recovered_slot_taint(value)),
    }
}

fn decoded_slot_taint(
    slot: SlotIdx,
    value: SlotValue,
    bytes: &[u8],
) -> RecoveryResult<RecoveredSlotTaint> {
    match crate::slot_extra::decode_slot_written_extra(bytes) {
        Ok(DecodedSlotWrittenExtra::Envelope(envelope)) => Ok(RecoveredSlotTaint {
            taint: envelope.taint,
            unsupported: false,
        }),
        Ok(DecodedSlotWrittenExtra::LegacyFrameExtra(_)) => {
            Ok(legacy_frame_extra_recovered_slot_taint(value))
        }
        Err(_) => Err(RecoveryError::CorruptSlotTaint { slot }),
    }
}

fn legacy_recovered_slot_taint(value: SlotValue) -> RecoveredSlotTaint {
    RecoveredSlotTaint {
        taint: legacy_slot_taint(value),
        unsupported: false,
    }
}

fn legacy_frame_extra_recovered_slot_taint(value: SlotValue) -> RecoveredSlotTaint {
    RecoveredSlotTaint {
        taint: legacy_slot_taint(value),
        unsupported: true,
    }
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
            let recovered_taint = recovered_slot_taint(slot, slot_value, extra)?;
            accumulator.capture_slot(
                at,
                RecoveredSlotEntry {
                    slot,
                    value: slot_value,
                    taint: recovered_taint.taint,
                },
            );
            accumulator.event_slot_taint_unsupported |= recovered_taint.unsupported;
            Ok(accumulator)
        }
        Some(Err(_)) | None => {
            accumulator.missing_slot_values = true;
            Ok(accumulator)
        }
    }
}
