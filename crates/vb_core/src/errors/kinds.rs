#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CompilePrimitive {
    NotYetImplemented,
    ActionFailedNonRetryable,
    Unknown(&'static str),
}

impl CompilePrimitive {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotYetImplemented => "not_yet_implemented",
            Self::ActionFailedNonRetryable => "action_failed_non_retryable",
            Self::Unknown(name) => name,
        }
    }
}

impl core::fmt::Display for CompilePrimitive {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&'static str> for CompilePrimitive {
    fn from(name: &'static str) -> Self {
        match name {
            "not_yet_implemented" => Self::NotYetImplemented,
            "action_failed_non_retryable" => Self::ActionFailedNonRetryable,
            other => Self::Unknown(other),
        }
    }
}

#[cfg(kani)]
impl kani::Arbitrary for CompilePrimitive {
    fn any() -> Self {
        match kani::any::<u8>() % 3 {
            0 => Self::NotYetImplemented,
            1 => Self::ActionFailedNonRetryable,
            _ => Self::Unknown("test"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum InvariantKind {
    ParallelInFlightOverflow,
    ParallelInFlightUnderflow,
    TaintSlotsDiverged,
    InvalidStateTransition,
    SlotIndexExceedsRange,
    FrameDimensionMismatch,
    StepCountZero,
    ExecutedCounterOverflow,
    MaxAttemptsCannotBeZero,
    AccessorIndexOutOfBounds,
    AccessorPathIndexOverflow,
    AccessorPathIndexCheckedByLoopBound,
    ExpressionStackPopIndexCheckedByLength,
    ExpressionOpIndexOverflow,
    ExpressionOpIndexCheckedByLoopBound,
    ObjectFieldIndexOverflow,
    ObjectFieldIndexCheckedByLoopBound,
    ListItemIndexOverflow,
    ListItemIndexCheckedByLoopBound,
    ChooseBranchIndexOverflow,
    ChooseBranchIndexCheckedByLoopBound,
    UnknownActionOutcome,
    Unknown(&'static str),
}

impl InvariantKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ParallelInFlightOverflow => "parallel_in_flight overflow",
            Self::ParallelInFlightUnderflow => "parallel_in_flight underflow",
            Self::TaintSlotsDiverged => "taint_slots_diverged",
            Self::InvalidStateTransition => "invalid_state_transition",
            Self::SlotIndexExceedsRange => "slot index exceeds SlotIdx range",
            Self::FrameDimensionMismatch => "frame_dimension_mismatch",
            Self::StepCountZero => "step_count_zero",
            Self::ExecutedCounterOverflow => "executed counter overflow",
            Self::MaxAttemptsCannotBeZero => "max_attempts_cannot_be_zero",
            Self::AccessorIndexOutOfBounds => "accessor index out of bounds",
            Self::AccessorPathIndexOverflow => "accessor path index overflow",
            Self::AccessorPathIndexCheckedByLoopBound => {
                "accessor path index checked by loop bound"
            }
            Self::ExpressionStackPopIndexCheckedByLength => {
                "expression stack pop index checked by length"
            }
            Self::ExpressionOpIndexOverflow => "expression op index overflow",
            Self::ExpressionOpIndexCheckedByLoopBound => {
                "expression op index checked by loop bound"
            }
            Self::ObjectFieldIndexOverflow => "build_object field index overflow",
            Self::ObjectFieldIndexCheckedByLoopBound => {
                "build_object field index checked by loop bound"
            }
            Self::ListItemIndexOverflow => "build_list item index overflow",
            Self::ListItemIndexCheckedByLoopBound => "build_list item index checked by loop bound",
            Self::ChooseBranchIndexOverflow => "choose slot branch index overflow",
            Self::ChooseBranchIndexCheckedByLoopBound => {
                "choose slot branch index checked by loop bound"
            }
            Self::UnknownActionOutcome => "unknown_action_outcome",
            Self::Unknown(reason) => reason,
        }
    }
}

impl core::fmt::Display for InvariantKind {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<&'static str> for InvariantKind {
    fn from(reason: &'static str) -> Self {
        match reason {
            "parallel_in_flight overflow" => Self::ParallelInFlightOverflow,
            "parallel_in_flight underflow" => Self::ParallelInFlightUnderflow,
            "taint_slots_diverged" => Self::TaintSlotsDiverged,
            "invalid_state_transition" => Self::InvalidStateTransition,
            "slot index exceeds SlotIdx range" => Self::SlotIndexExceedsRange,
            "frame_dimension_mismatch" => Self::FrameDimensionMismatch,
            "step_count_zero" => Self::StepCountZero,
            "executed counter overflow" => Self::ExecutedCounterOverflow,
            "max_attempts_cannot_be_zero" => Self::MaxAttemptsCannotBeZero,
            "accessor index out of bounds" => Self::AccessorIndexOutOfBounds,
            "accessor path index overflow" => Self::AccessorPathIndexOverflow,
            "accessor path index checked by loop bound" => {
                Self::AccessorPathIndexCheckedByLoopBound
            }
            "expression stack pop index checked by length" => {
                Self::ExpressionStackPopIndexCheckedByLength
            }
            "expression op index overflow" => Self::ExpressionOpIndexOverflow,
            "expression op index checked by loop bound" => {
                Self::ExpressionOpIndexCheckedByLoopBound
            }
            "build_object field index overflow" => Self::ObjectFieldIndexOverflow,
            "build_object field index checked by loop bound" => {
                Self::ObjectFieldIndexCheckedByLoopBound
            }
            "build_list item index overflow" => Self::ListItemIndexOverflow,
            "build_list item index checked by loop bound" => Self::ListItemIndexCheckedByLoopBound,
            "choose slot branch index overflow" => Self::ChooseBranchIndexOverflow,
            "choose slot branch index checked by loop bound" => {
                Self::ChooseBranchIndexCheckedByLoopBound
            }
            "unknown_action_outcome" => Self::UnknownActionOutcome,
            other => Self::Unknown(other),
        }
    }
}

#[cfg(kani)]
impl kani::Arbitrary for InvariantKind {
    fn any() -> Self {
        match kani::any::<u8>() % 4 {
            0 => Self::TaintSlotsDiverged,
            1 => Self::InvalidStateTransition,
            2 => Self::ParallelInFlightOverflow,
            _ => Self::Unknown("test"),
        }
    }
}
