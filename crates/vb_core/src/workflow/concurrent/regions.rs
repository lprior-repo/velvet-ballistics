use crate::execution_lanes::GroupMode;
use crate::ids::StepIdx;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConcurrentGroupRegion {
    pub(crate) owner: StepIdx,
    pub(crate) join: StepIdx,
    pub(crate) parent: Option<StepIdx>,
    pub(crate) mode: GroupMode,
    pub(crate) capacity: u16,
    pub(crate) lanes: Box<[ConcurrentLaneRegion]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConcurrentLaneRegion {
    pub(crate) entry: StepIdx,
    pub(crate) exclusive_end: StepIdx,
    pub(crate) ends: Box<[StepIdx]>,
    pub(crate) children: Box<[StepIdx]>,
}
