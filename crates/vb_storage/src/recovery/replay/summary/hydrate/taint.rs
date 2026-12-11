//! Per-slot taint recovery for `SlotWritten` events.
//!
//! Decodes the optional extra sidecar, falls back to the legacy taint rule
//! when it is absent, and records the decoded value and taint onto the
//! frame seed accumulator.

use vb_core::{SlotIdx, SlotValue, Taint};

use crate::recovery::types::{RecoveryError, RecoveryResult};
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
    // vb-i21a2 (SR-013): `Bool(false)` MUST NOT downgrade to `Taint::Clean`.
    // Master §47 declares `Clean < DerivedFromSecret < Secret` and forbids
    // any asymmetric downgrade from secret-provenance frames. Legacy
    // frames lack a taint sidecar, so their taint provenance is unknown —
    // the lattice-preserving choice is the most restrictive variant for
    // the variant family rather than collapsing `Bool(false)` to Clean
    // while `Bool(true)` stays `DerivedFromSecret`. We collapse every
    // legacy `Bool` and `Null` to `Secret` so the recovered run never
    // under-taints a value whose source provenance is unprovable.
    Taint::Secret
}

/// Records a `SlotWrittenEvent` payload onto the accumulator, decoding
/// the postcard value and recovering the per-slot taint.
pub(in crate::recovery::replay::summary) fn record_slot_write(
    mut accumulator: FrameSeedAccumulator,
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
            accumulator.slot_values.insert(slot, slot_value);
            accumulator.slot_taint.insert(slot, recovered_taint.taint);
            accumulator.event_slot_taint_unsupported |= recovered_taint.unsupported;
            Ok(accumulator)
        }
        Some(Err(_)) | None => {
            accumulator.missing_slot_values = true;
            Ok(accumulator)
        }
    }
}
