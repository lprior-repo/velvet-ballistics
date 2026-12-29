#![forbid(unsafe_code)]

mod bound;
mod bound_open;
mod bound_receipt;
mod bound_recovery;
mod errors;
mod evaluate;
mod gate_replay;
mod participants;
mod receipt;
mod receipt_check;
mod recovery_authorization;
mod replay;
mod window;

#[cfg(test)]
mod tests;

pub use bound::{
    BoundGateReplay, bound_gate_decision_event, bound_gate_opened_event, evaluate_bound_decision,
    evaluate_bound_timeout, replay_bound_gate_history,
};
pub(crate) use bound_open::{
    check_admitted_decision, check_bound_open, check_live_processing_window,
};
pub use bound_receipt::{compute_bound_receipt_digest, verify_bound_receipt};
#[cfg(test)]
pub(crate) use bound_recovery::reconstruct_bound_open_gates;
pub(crate) use bound_recovery::{BoundLedger, StoredBoundLedger};
pub use errors::GateError;
pub use evaluate::{evaluate_decision, evaluate_timeout};
pub use receipt::{compute_receipt_digest, verify_receipt};
pub(crate) use replay::GateLedger;
#[cfg(test)]
pub(crate) use replay::reconstruct_open_gates;
pub use replay::{
    GateReplay, gate_decision_event, gate_opened_event, replay_gate_history, replay_gate_outcome,
};
