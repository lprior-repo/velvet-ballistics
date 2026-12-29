#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum SlotTaintReadObservation {
    Existing(vb_core::Taint),
    Uninitialized,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) enum SlotTaintResolution {
    Use(vb_core::Taint),
    FailClosed,
}

#[must_use]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    match observation {
        SlotTaintReadObservation::Existing(t) => out == SlotTaintResolution::Use(t),
        SlotTaintReadObservation::Uninitialized => out == SlotTaintResolution::Use(vb_core::Taint::Clean),
        SlotTaintReadObservation::Failed => out == SlotTaintResolution::FailClosed,
    },
))]
pub(crate) const fn resolve_slot_taint_read(
    observation: SlotTaintReadObservation,
) -> SlotTaintResolution {
    match observation {
        SlotTaintReadObservation::Existing(taint) => SlotTaintResolution::Use(taint),
        SlotTaintReadObservation::Uninitialized => SlotTaintResolution::Use(vb_core::Taint::Clean),
        SlotTaintReadObservation::Failed => SlotTaintResolution::FailClosed,
    }
}

/// Missing provenance on the first legacy write is not evidence of clean data.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(out => ensures
    out == if uninitialized { vb_core::Taint::Secret } else { taint },
))]
pub(crate) const fn legacy_label(uninitialized: bool, taint: vb_core::Taint) -> vb_core::Taint {
    if uninitialized {
        vb_core::Taint::Secret
    } else {
        taint
    }
}
