#![forbid(unsafe_code)]

mod apply;
mod apply_action;
mod dimensions;
mod snapshot;
mod verify;

pub(crate) use crate::recovery::replay::core::check_action_abi_digest_against_expected;
pub(super) use apply::apply_tail_events;
pub(super) use snapshot::{decode_snapshot_slots, derive_dimensions_from_snapshot_and_tail};
pub(crate) use verify::{
    decode_action_envelope_slot, verified_action_envelope_digest, verify_action_ticket_event,
};

pub(crate) fn decode_postcard_exact<T: serde::de::DeserializeOwned>(
    bytes: &[u8],
) -> Result<T, postcard::Error> {
    let (value, remainder) = postcard::take_from_bytes(bytes)?;
    if remainder.is_empty() {
        Ok(value)
    } else {
        Err(postcard::Error::DeserializeBadEncoding)
    }
}

use crate::recovery::types::{RecoveryError, RecoveryResult};

mod provenance;
use provenance::{SlotTaintReadObservation, SlotTaintResolution};

fn observe_slot_taint_read(
    result: Result<vb_core::Taint, vb_core::CoreError>,
) -> SlotTaintReadObservation {
    match result {
        Ok(taint) => SlotTaintReadObservation::Existing(taint),
        Err(vb_core::CoreError::SlotUninitialized { .. }) => {
            SlotTaintReadObservation::Uninitialized
        }
        Err(_) => SlotTaintReadObservation::Failed,
    }
}

pub(crate) fn resolve_slot_taint_or_fail(
    frame: &vb_core::RunFrame,
    slot: vb_core::SlotIdx,
) -> RecoveryResult<vb_core::Taint> {
    match provenance::resolve_slot_taint_read(observe_slot_taint_read(frame.read_taint(slot))) {
        SlotTaintResolution::Use(taint) => Ok(taint),
        SlotTaintResolution::FailClosed => Err(RecoveryError::SlotTaintReadFailed { slot }),
    }
}
