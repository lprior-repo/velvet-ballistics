use crate::ids::StepIdx;
use thiserror::Error;

#[derive(Debug, Clone, Error, PartialEq, Eq)]
pub enum ConcurrentAnalysisError {
    #[error("concurrent region analysis failed: invalid layout in the region table")]
    InvalidLayout,

    #[error("group {owner:?} has an invalid shape")]
    InvalidShape { owner: StepIdx },

    #[error("group {owner:?} requires fanout {actual} but the declared maximum is {max}")]
    OverFanout {
        owner: StepIdx,
        actual: u64,
        max: u16,
    },

    #[error("workflow requires {actual} physical frames, which cannot be represented in u16")]
    FrameOverflow { owner: StepIdx, actual: u64 },

    #[error("workflow has {actual} simultaneous groups, which cannot be represented in u16")]
    GroupOverflow { owner: StepIdx, actual: u64 },
}
