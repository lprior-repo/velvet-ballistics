//! Prove the read and legacy-write policies for the same frame observation.
//! Byte decoding, read classification and typed error mapping are pinned callers.
extern crate self as vb_core;
#[path = "../../crates/vb_core/src/value/taint.rs"]
mod taint;
pub use taint::Taint;
#[path = "../../crates/vb_storage/src/recovery/hydrate_support/provenance.rs"]
mod provenance;
use provenance::{SlotTaintReadObservation as Read, SlotTaintResolution as Resolution};
use vstd::prelude::*;

verus! {
fn legacy_write(read: Read) -> (out: Resolution)
    ensures
        match read {
            Read::Existing(t) => out == Resolution::Use(t),
            Read::Uninitialized => out == Resolution::Use(Taint::Secret),
            Read::Failed => out == Resolution::FailClosed,
        },
{
    match provenance::resolve_slot_taint_read(read) {
        Resolution::Use(t) => Resolution::Use(provenance::legacy_label(
            matches!(read, Read::Uninitialized), t,
        )),
        Resolution::FailClosed => Resolution::FailClosed,
    }
}
}
