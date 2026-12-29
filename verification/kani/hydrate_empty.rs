#![forbid(unsafe_code)]
//! Standalone environment for the production empty-event entry point and
//! RecoveryError. No event or frame payload is inspected on this path.
extern crate self as vb_core;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(transparent)]
pub struct RunId(u64);
impl RunId {
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }
    pub const fn get(self) -> u64 {
        self.0
    }
}

pub struct JournalEvent;
pub struct RunFrame;
pub type JournalError = ();
pub type WorkflowDigest = [u8; 32];
pub type ActionId = u16;
pub type SlotIdx = u16;
pub type StepIdx = u16;
pub type EventSeq = u64;

#[path = "../../crates/vb_storage/src/recovery/types/errors.rs"]
mod errors;
use errors::{RecoveryError, RecoveryResult};
#[path = "../../crates/vb_storage/src/recovery/hydrate/from_events/ingress.rs"]
mod ingress;
use ingress::hydrate_run_frame_from_events;

// Reaching the nonempty continuation is a verification failure, not an assumption.
fn hydrate_nonempty(_: &[JournalEvent], _: RunId) -> RecoveryResult<RunFrame> {
    panic!("empty input entered seed replay")
}

#[kani::proof]
fn hydrate_run_frame_from_events_precond_empty() {
    include!("../../crates/vb_storage/src/verification/kani/empty_events.rs");
}
