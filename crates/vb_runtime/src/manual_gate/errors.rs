#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GateError {
    #[error("gate id mismatch: submitted {submitted} does not match gate {expected}")]
    GateIdMismatch { expected: u64, submitted: u64 },
    #[error("approver role mismatch: required {required} but approver holds {actual}")]
    WrongRole { required: String, actual: String },
    #[error("evidence bundle digest does not match the gate evidence bundle")]
    EvidenceDigestMismatch,
    #[error("evidence must be displayed before approving a high-risk non-compensatable action")]
    EvidenceNotShown,
    #[error("separation of duties violated: requester and approver must differ")]
    SeparationOfDutiesViolation,
    #[error("approval reason is required by this gate")]
    ReasonRequired,
    #[error("break-glass is not allowed by this gate")]
    BreakGlassNotAllowed,
    #[error("break-glass justification is required")]
    BreakGlassJustificationRequired,
    #[error("delegation requires a target approver")]
    DelegateTargetMissing,
    #[error("delegation target must differ from the delegating approver")]
    DelegateTargetIsApprover,
    #[error("decision at {decided_at_ms} is after the gate deadline {deadline_ms}")]
    DecisionAfterTimeout {
        deadline_ms: u64,
        decided_at_ms: u64,
    },
    #[error("decision at {decided_at_ms} is before the gate opened at {opened_at_ms}")]
    DecisionBeforeOpen {
        opened_at_ms: u64,
        decided_at_ms: u64,
    },
    #[error("gate has not timed out yet")]
    NotTimedOut,
    #[error("gate deadline arithmetic overflowed")]
    DeadlineOverflow,
    #[error("gate definition is structurally invalid")]
    InvalidGate,
    #[error("requester does not match the durable gate opening")]
    RequesterMismatch,
    #[error("approver identity is invalid")]
    InvalidApprover,
    #[error("requester identity is invalid")]
    InvalidRequester,
    #[error("approver role is invalid")]
    InvalidRole,
    #[error("receipt digest encoding failed")]
    ReceiptDigestEncoding,
    #[error("gate outcome record is structurally invalid")]
    InvalidRecord,
    #[error("gate outcome record does not match its gate")]
    RecordGateMismatch,
    #[error("replay record carries a receipt without an approval outcome")]
    ReplayReceiptMismatch,
    #[error("replay found a decision for gate {gate} without a durable opening")]
    ReplayDecisionWithoutOpenGate { gate: u64 },
    #[error("replay found a decision for gate {gate} after it was closed")]
    ReplayDecisionAfterClose { gate: u64 },
    #[error("timestamp {timestamp_ms} is later than the runtime clock {clock_ms}")]
    TimestampFromFuture { timestamp_ms: u64, clock_ms: u64 },
    #[error("bound approval receipt does not verify")]
    BoundReceiptMismatch,
    #[error("bound gate decision does not match the durable opening for gate {gate}")]
    ReplayBoundGateMismatch { gate: u64 },
    #[error("replay contains duplicate bound approval receipt for gate {gate}")]
    ReplayDuplicateBoundReceipt { gate: u64 },
    #[error("replay decision on gate {gate} is not by its delegate")]
    ReplayWrongDelegate { gate: u64 },
    #[error("gate {gate} requires the bound approval path")]
    BoundGateRequired { gate: u64 },
    #[error("gate {gate} is a legacy gate without a binding")]
    LegacyGateWithoutBinding { gate: u64 },
    #[error("bound gate {gate} binding does not match live run field {field}")]
    BoundGateBindingMismatch { gate: u64, field: &'static str },
    #[error("replay opened gate {gate} twice without a closing decision")]
    ReplayDuplicateOpen { gate: u64 },
    #[error("replay gate-opened event carries a structurally invalid gate")]
    ReplayInvalidGate,
    #[error(
        "replay found a self break-glass or self approval on gate {gate} where separation of duties applies"
    )]
    ReplaySeparationViolation { gate: u64 },
    #[error(
        "decision on gate {gate} takes {bytes} bytes, more than the {max} one journal event holds"
    )]
    DecisionTooLarge { gate: u64, bytes: u64, max: u64 },
}
