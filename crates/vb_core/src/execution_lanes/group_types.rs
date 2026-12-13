use super::{GroupId, LaneError, LaneToken};
use crate::value::{SlotValue, Taint};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupMode {
    ForEachOrdered,
    TogetherOrdered,
    FirstSuccess,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneCompletion {
    Succeeded { value: SlotValue, taint: Taint },
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultCell {
    Pending,
    Value { value: SlotValue, taint: Taint },
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Winner {
    pub token: LaneToken,
    pub value: SlotValue,
    pub taint: Taint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupFailure {
    AllBranchesFailed,
    BranchFailed { ordinal: u32 },
    Canceled,
    ParentFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Termination {
    Ordered,
    Winner(Winner),
    Failed(GroupFailure),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupPhase {
    Running,
    Draining(Termination),
    Terminal(Termination),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbortReason {
    Canceled,
    ParentFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupEventKind {
    Admission(LaneToken),
    Completion {
        token: LaneToken,
        outcome: LaneCompletion,
    },
    Drained(LaneToken),
    Aborted(AbortReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupEvent {
    pub group: GroupId,
    pub revision: u64,
    pub kind: GroupEventKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupCommitReceipt {
    pub(super) event: GroupEvent,
}

impl GroupCommitReceipt {
    pub fn from_committed_event(event: GroupEvent) -> Self {
        Self { event }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupOutcome<'a> {
    Pending,
    Ordered(&'a [ResultCell]),
    Winner(Winner),
    Failed(GroupFailure),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupError {
    Lane(LaneError),
    EmptyGroup,
    InsufficientCapacity,
    InvalidTransition,
    InvalidReceipt,
    RevisionOverflow,
    RepresentationOverflow,
    Allocate,
}

impl From<LaneError> for GroupError {
    fn from(e: LaneError) -> Self {
        GroupError::Lane(e)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupTransition {
    Admitted(LaneToken),
    Changed(GroupPhase),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LaneRecord {
    Vacant,
    Live(LaneToken),
    CancelRequested(LaneToken),
}
