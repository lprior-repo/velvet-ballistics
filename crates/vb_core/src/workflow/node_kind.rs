#![forbid(unsafe_code)]

use super::{BranchContinuation, Deadline, ErrorSink, ExprBranch, SlotBranch};
use crate::ids::{
    ActionId, BranchCount, BranchIdx, ConstIdx, ExprIdx, FanoutLimit, MaxAttempts, SlotIdx, StepIdx,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(missing_docs)]
#[non_exhaustive]
pub enum CompiledNodeKind {
    Nop,
    SetConst {
        value: ConstIdx,
    },
    Copy {
        source: SlotIdx,
    },
    EvalExpr {
        expr: ExprIdx,
    },
    BuildObject {
        fields: Box<[(crate::ids::SymbolId, SlotIdx)]>,
    },
    BuildList {
        items: Box<[SlotIdx]>,
    },
    Do {
        action: ActionId,
        input: SlotIdx,
    },
    Choose {
        branches: Box<[ExprBranch]>,
        otherwise: BranchContinuation,
    },
    ChooseSlot {
        branches: Box<[SlotBranch]>,
        otherwise: BranchContinuation,
    },
    ForEachStart {
        input: SlotIdx,
        item_slot: SlotIdx,
        limit: FanoutLimit,
        body: StepIdx,
        done: StepIdx,
    },
    ForEachNext {
        iterator_slot: SlotIdx,
        body: StepIdx,
        done: StepIdx,
    },
    ForEachJoin {
        output: SlotIdx,
    },
    TogetherStart {
        branches: Box<[StepIdx]>,
        join: StepIdx,
    },
    TogetherBranch {
        branch: BranchIdx,
        entry: StepIdx,
        join: StepIdx,
        accumulator: SlotIdx,
    },
    TogetherJoin {
        branch_count: BranchCount,
        accumulator: SlotIdx,
    },
    CollectStart {
        source: SlotIdx,
        limit: FanoutLimit,
        page_size: u32,
        body: StepIdx,
        done: StepIdx,
    },
    CollectPage {
        collector_slot: SlotIdx,
        body: StepIdx,
        done: StepIdx,
    },
    CollectNext {
        collector_slot: SlotIdx,
        body: StepIdx,
        done: StepIdx,
    },
    CollectFinish {
        collector_slot: SlotIdx,
    },
    ReduceStart {
        limit: u32,
        input: SlotIdx,
        accumulator: SlotIdx,
        initial: ConstIdx,
        body: StepIdx,
        done: StepIdx,
    },
    ReduceNext {
        iterator_slot: SlotIdx,
        accumulator: SlotIdx,
        body: StepIdx,
        done: StepIdx,
    },
    ReduceFinish {
        accumulator: SlotIdx,
    },
    RepeatStart {
        max_attempts: MaxAttempts,
        body: StepIdx,
        done: StepIdx,
    },
    RepeatAttempt {
        attempt_slot: SlotIdx,
        body: StepIdx,
        done: StepIdx,
    },
    RepeatCheck {
        attempt_slot: SlotIdx,
        done: StepIdx,
    },
    RepeatFinish {
        result: SlotIdx,
    },
    WaitUntil {
        deadline_slot: SlotIdx,
    },
    WaitEvent {
        event: SlotIdx,
        timeout_slot: Deadline,
    },
    Ask {
        prompt: SlotIdx,
        timeout_slot: Deadline,
    },
    AskResume {
        answer: SlotIdx,
    },
    RetryCheck {
        policy_slot: SlotIdx,
        body: StepIdx,
        exhausted: StepIdx,
    },
    ErrorHandler {
        body: StepIdx,
        handler: StepIdx,
        error_slot: ErrorSink,
    },
    Jump {
        target: StepIdx,
    },
    Finish {
        result: SlotIdx,
    },
    ForEachConcurrentStart {
        input: SlotIdx,
        item_slot: SlotIdx,
        limit: FanoutLimit,
        at_once: BranchCount,
        body: StepIdx,
        join: StepIdx,
    },
    TogetherConcurrentStart {
        branches: Box<[StepIdx]>,
        join: StepIdx,
    },
    FirstSuccessStart {
        branches: Box<[StepIdx]>,
        join: StepIdx,
    },
    ConcurrentLaneEnd {
        owner: StepIdx,
        result: Option<SlotIdx>,
    },
    ConcurrentGroupJoin {
        owner: StepIdx,
    },
}
