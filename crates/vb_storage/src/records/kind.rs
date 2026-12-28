#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u16)]
#[non_exhaustive]
pub enum RecordKind {
    WorkflowSource = 1,
    CompiledIr = 2,
    RunHeader = 3,
    RunAccepted = 10,
    StepStarted = 11,
    SlotWritten = 12,
    ActionScheduled = 13,
    ActionScheduledTicket = 34,
    ActionCompleted = 14,
    ActionCompletedEnvelope = 35,
    RetryCheckpoint = 37,
    ActionFailed = 15,
    WaitScheduled = 16,
    AskScheduled = 17,
    AskAnswered = 18,
    RetryScheduled = 19,
    StepFailed = 20,
    StepSucceeded = 33,
    RunCancelled = 21,
    RunKilled = 28,
    AskTimedOut = 29,
    WaitResolved = 31,
    ActionAbandoned = 32,
    RunFinished = 22,
    RunFailed = 23,
    RunAdmission = 24,
    RunResumed = 25,
    RunRetried = 26,
    RunAnswered = 27,
    Snapshot = 30,
    Blob = 40,
    IndexUpdate = 50,
    RunInputs = 4,
    RunAdmissionBound = 36,
    PolicyDecision = 38,
    RunAdmissionPinned = 39,
    RunAdmissionBoundPinned = 41,
    RunOwnedInputs = 42,
    RunContinuation = 43,
    GateDecision = 44,
    CompatibilityDecision = 45,
    CapabilityGrant = 46,
    RunAdmissionBudget = 47,
    GateOpened = 48,
    TenantAdmission = 49,
    RetryTimerScheduled = 51,
    GateOpenedBound = 54,
    GateDecisionBound = 55,
    RunBudgetOrigin = 56,
    SuspensionDeadline = 57,
}

impl RecordKind {
    #[must_use]
    pub const fn id(self) -> u16 {
        match self {
            Self::WorkflowSource => 1,
            Self::CompiledIr => 2,
            Self::RunHeader => 3,
            Self::RunInputs => 4,
            Self::RunAdmissionBound => 36,
            Self::PolicyDecision => 38,
            Self::RunAccepted => 10,
            Self::StepStarted => 11,
            Self::SlotWritten => 12,
            Self::ActionScheduled => 13,
            Self::ActionCompleted => 14,
            Self::ActionFailed => 15,
            Self::WaitScheduled => 16,
            Self::AskScheduled => 17,
            Self::AskAnswered => 18,
            Self::RetryScheduled => 19,
            Self::StepFailed => 20,
            Self::RunCancelled => 21,
            Self::RunFinished => 22,
            Self::RunFailed => 23,
            Self::RunAdmission => 24,
            Self::RunResumed => 25,
            Self::RunRetried => 26,
            Self::RunAnswered => 27,
            Self::RunKilled => 28,
            Self::AskTimedOut => 29,
            Self::Snapshot => 30,
            Self::WaitResolved => 31,
            Self::ActionAbandoned => 32,
            Self::StepSucceeded => 33,
            Self::ActionScheduledTicket => 34,
            Self::ActionCompletedEnvelope => 35,
            Self::RetryCheckpoint => 37,
            Self::RunAdmissionPinned => 39,
            Self::RunAdmissionBoundPinned => 41,
            Self::RunOwnedInputs => 42,
            Self::RunContinuation => 43,
            Self::GateDecision => 44,
            Self::CompatibilityDecision => 45,
            Self::CapabilityGrant => 46,
            Self::RunAdmissionBudget => 47,
            Self::GateOpened => 48,
            Self::TenantAdmission => 49,
            Self::RetryTimerScheduled => 51,
            Self::GateOpenedBound => 54,
            Self::GateDecisionBound => 55,
            Self::RunBudgetOrigin => 56,
            Self::SuspensionDeadline => 57,
            Self::Blob => 40,
            Self::IndexUpdate => 50,
        }
    }

    #[must_use]
    pub const fn from_id(id: u16) -> Option<Self> {
        match id {
            1 => Some(Self::WorkflowSource),
            2 => Some(Self::CompiledIr),
            3 => Some(Self::RunHeader),
            4 => Some(Self::RunInputs),
            36 => Some(Self::RunAdmissionBound),
            38 => Some(Self::PolicyDecision),
            10 => Some(Self::RunAccepted),
            11 => Some(Self::StepStarted),
            12 => Some(Self::SlotWritten),
            13 => Some(Self::ActionScheduled),
            14 => Some(Self::ActionCompleted),
            15 => Some(Self::ActionFailed),
            16 => Some(Self::WaitScheduled),
            17 => Some(Self::AskScheduled),
            18 => Some(Self::AskAnswered),
            19 => Some(Self::RetryScheduled),
            20 => Some(Self::StepFailed),
            21 => Some(Self::RunCancelled),
            22 => Some(Self::RunFinished),
            23 => Some(Self::RunFailed),
            24 => Some(Self::RunAdmission),
            25 => Some(Self::RunResumed),
            26 => Some(Self::RunRetried),
            27 => Some(Self::RunAnswered),
            28 => Some(Self::RunKilled),
            29 => Some(Self::AskTimedOut),
            30 => Some(Self::Snapshot),
            31 => Some(Self::WaitResolved),
            32 => Some(Self::ActionAbandoned),
            33 => Some(Self::StepSucceeded),
            34 => Some(Self::ActionScheduledTicket),
            35 => Some(Self::ActionCompletedEnvelope),
            37 => Some(Self::RetryCheckpoint),
            39 => Some(Self::RunAdmissionPinned),
            41 => Some(Self::RunAdmissionBoundPinned),
            42 => Some(Self::RunOwnedInputs),
            43 => Some(Self::RunContinuation),
            44 => Some(Self::GateDecision),
            45 => Some(Self::CompatibilityDecision),
            46 => Some(Self::CapabilityGrant),
            47 => Some(Self::RunAdmissionBudget),
            48 => Some(Self::GateOpened),
            49 => Some(Self::TenantAdmission),
            51 => Some(Self::RetryTimerScheduled),
            54 => Some(Self::GateOpenedBound),
            55 => Some(Self::GateDecisionBound),
            56 => Some(Self::RunBudgetOrigin),
            57 => Some(Self::SuspensionDeadline),
            40 => Some(Self::Blob),
            50 => Some(Self::IndexUpdate),
            _ => None,
        }
    }

    #[must_use]
    pub const fn is_journal_event(self) -> bool {
        match self {
            Self::RunAccepted
            | Self::StepStarted
            | Self::SlotWritten
            | Self::ActionScheduled
            | Self::ActionCompleted
            | Self::ActionFailed
            | Self::WaitScheduled
            | Self::AskScheduled
            | Self::AskAnswered
            | Self::RetryScheduled
            | Self::StepFailed
            | Self::RunCancelled
            | Self::RunFinished
            | Self::RunFailed
            | Self::RunAdmission
            | Self::RunAdmissionBound
            | Self::RunAdmissionPinned
            | Self::RunAdmissionBoundPinned
            | Self::RunResumed
            | Self::RunRetried
            | Self::RunAnswered
            | Self::RunKilled
            | Self::AskTimedOut
            | Self::WaitResolved
            | Self::ActionAbandoned
            | Self::StepSucceeded
            | Self::ActionScheduledTicket
            | Self::ActionCompletedEnvelope
            | Self::RetryCheckpoint
            | Self::PolicyDecision
            | Self::GateDecision
            | Self::CompatibilityDecision
            | Self::CapabilityGrant
            | Self::RunAdmissionBudget
            | Self::GateOpened
            | Self::TenantAdmission
            | Self::RetryTimerScheduled
            | Self::GateOpenedBound
            | Self::GateDecisionBound
            | Self::RunBudgetOrigin
            | Self::SuspensionDeadline
            | Self::RunContinuation => true,
            Self::WorkflowSource
            | Self::CompiledIr
            | Self::RunHeader
            | Self::RunInputs
            | Self::RunOwnedInputs
            | Self::Snapshot
            | Self::Blob
            | Self::IndexUpdate => false,
        }
    }
}
