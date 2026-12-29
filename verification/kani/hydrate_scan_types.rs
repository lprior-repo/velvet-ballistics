// Only StepStarted is constructed. Keep the production enum declaration and
// numeric ID implementations, but erase payloads of unreachable variants.
extern crate self as vb_core;
use std::{num::ParseIntError, str::FromStr};
include!("scan_ids.rs");
include!("scan_events.rs");

macro_rules! unused_types {
    ($($name:ident),*) => { $(type $name = ();)* };
}
unused_types!(
    ActionId,
    AggregateResourceBudget,
    ApproverId,
    BoundGateOutcomeRecord,
    BoundManualGate,
    CapabilitySet,
    ConstValue,
    DurableActionOutcome,
    ManualGate,
    OwnedContinuationCarrier,
    RunInputBinding,
    RunPolicyPin,
    RuntimePolicy,
    Taint,
    TenantId,
    UtcTimestamp
);
mod compat {
    pub type CompatDecision = ();
}
mod retry_timer {
    pub type RetryTimerV1 = ();
}
mod manual_gate {
    pub type GateOutcomeRecord = ();
}
mod policy {
    pub type DecisionRecord = ();
}
pub struct ActionTicket {
    step: StepIdx,
}
pub struct WorkflowDigest([u8; 32]);
impl WorkflowDigest {
    fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
}
mod recovery {
    pub mod types {
        use super::super::{EventSeq, RunId, SlotIdx, WorkflowDigest};
        pub struct RunSnapshot {
            pub run: RunId,
            pub seq: EventSeq,
            pub workflow: WorkflowDigest,
            pub slots: Vec<u8>,
            pub taint: Vec<u8>,
        }
        pub struct RecoveredSlotEntry {
            pub slot: SlotIdx,
        }
        pub enum RecoveryError {
            FrameDimensionOverflow { run: RunId },
        }
        pub type RecoveryResult<T> = Result<T, RecoveryError>;
    }
}
