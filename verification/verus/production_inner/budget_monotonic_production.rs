//      serde derives for `AggregateResourceBudget` at `crates/vb_core/src/budget/aggregate.rs:10` are NOT re-included.
// DRIFT POLICY: This file MUST be regenerated from
//                                               crates/vb_core/src/workflow/resource_contract.rs:6-25)
//                                               crates/vb_core/src/workflow/node.rs:8-14,
//                                               crates/vb_core/src/workflow/node_kind.rs:12-153)
//                                               crates/vb_core/src/workflow/error.rs:11-103)
//                                               crates/vb_core/src/budget/traversal_error.rs:9-16)
//                                               crates/vb_core/src/budget/compute.rs:17-49)
// Production `crates/vb_core/src/budget/compute.rs:17-49`
//                                               crates/vb_core/src/budget/compute.rs:52-56)
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]
#![allow(unused_imports)]

use vstd::prelude::*;


// Mirror of `StepIdx` (u16 newtype) at `crates/vb_core/src/ids/mod.rs:49`.
#[derive(Clone, Copy)]
pub struct StepIdx(pub u16);

impl StepIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u16 {
        self.0
    }
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

// Mirror of `SlotIdx` (u16 newtype) at `crates/vb_core/src/ids/mod.rs:50`.
#[derive(Clone, Copy)]
pub struct SlotIdx(pub u16);

impl SlotIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u16 {
        self.0
    }
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

// Mirror of `ConstIdx` (u16 newtype) at `crates/vb_core/src/ids/mod.rs:54`.
#[derive(Clone, Copy)]
pub struct ConstIdx(pub u16);

impl ConstIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u16 {
        self.0
    }
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

// Mirror of `ActionId` (u16 newtype) at `crates/vb_core/src/ids/mod.rs:52`.
#[derive(Clone, Copy)]
pub struct ActionId(pub u16);

impl ActionId {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u16 {
        self.0
    }
}

// Mirror of `ExprIdx` (u16 newtype) at `crates/vb_core/src/ids/mod.rs:51`.
#[derive(Clone, Copy)]
pub struct ExprIdx(pub u16);

impl ExprIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u16 {
        self.0
    }
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

// Mirror of `AccessorIdx` (u16 newtype) at `crates/vb_core/src/ids/mod.rs:53`.
#[derive(Clone, Copy)]
pub struct AccessorIdx(pub u16);

impl AccessorIdx {
    pub const fn new(value: u16) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u16 {
        self.0
    }
    pub const fn as_usize(self) -> usize {
        self.0 as usize
    }
}

// Mirror of `SymbolId` (u32 newtype) at `crates/vb_core/src/ids/mod.rs:55`.
#[derive(Clone, Copy)]
pub struct SymbolId(pub u32);

impl SymbolId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }
    pub const fn get(self) -> u32 {
        self.0
    }
}


pub mod workflow {
    use super::{AccessorIdx, ActionId, ConstIdx, ExprIdx, SlotIdx, StepIdx, SymbolId};

    // `crates/vb_core/src/workflow/node.rs:8-14`. Every field name,
    #[derive(Clone, Copy)]
    pub struct CompiledRetryPolicy {
        pub max_attempts: u16,
        pub delay_ms: u64,
    }

    #[derive(Clone, Copy)]
    pub struct CompiledNode {
        pub retry: Option<CompiledRetryPolicy>,
        pub id: StepIdx,
        pub output: NodeOutput,
        pub routing: NodeRouting,
        pub kind: CompiledNodeKind,
    }

    // `crates/vb_core/src/workflow/node.rs:17-20`.
    #[derive(Clone, Copy)]
    pub enum NodeOutput {
        Discard,
        Slot(SlotIdx),
    }

    impl NodeOutput {
        pub const fn slot(self) -> Option<SlotIdx> {
            match self {
                Self::Discard => None,
                Self::Slot(slot) => Some(slot),
            }
        }
    }

    // `crates/vb_core/src/workflow/node.rs:33-36`.
    #[derive(Clone, Copy)]
    pub struct NodeRouting {
        pub next: NodeContinuation,
        pub error: ErrorRouting,
    }

    // `crates/vb_core/src/workflow/node.rs:39-42`.
    #[derive(Clone, Copy)]
    pub enum NodeContinuation {
        End,
        Step(StepIdx),
    }

    impl NodeContinuation {
        pub const fn step(self) -> Option<StepIdx> {
            match self {
                Self::End => None,
                Self::Step(step) => Some(step),
            }
        }
    }

    // `crates/vb_core/src/workflow/node.rs:73-79`.
    #[derive(Clone, Copy)]
    pub enum ErrorRouting {
        None,
        Handler {
            handler: StepIdx,
            error_slot: Option<SlotIdx>,
        },
    }

    impl ErrorRouting {
        pub const fn handler(self) -> Option<StepIdx> {
            match self {
                Self::None => None,
                Self::Handler { handler, .. } => Some(handler),
            }
        }
    }

    #[derive(Clone, Copy)]
    pub struct ExprBranch {
        pub condition: ExprIdx,
        pub target: StepIdx,
    }

    #[derive(Clone, Copy)]
    pub struct SlotBranch {
        pub condition: SlotIdx,
        pub target: StepIdx,
    }

    // `crates/vb_core/src/workflow/node_kind.rs:12-153`. Includes every
    #[allow(non_camel_case_types)]
    #[derive(Clone, Copy)]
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
            fields: super::BoxedFields,
        },
        BuildList {
            items: super::BoxedSlots,
        },
        Do {
            action: ActionId,
            input: SlotIdx,
        },
        Choose {
            branches: super::BoxedExprBranches,
            otherwise: Option<StepIdx>,
        },
        ChooseSlot {
            branches: super::BoxedSlotBranches,
            otherwise: Option<StepIdx>,
        },
        ForEachStart {
            input: SlotIdx,
            item_slot: SlotIdx,
            limit: u32,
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
            branches: super::BoxedStepIdxs,
            join: StepIdx,
        },
        TogetherBranch {
            branch: u16,
            entry: StepIdx,
            join: StepIdx,
            accumulator: SlotIdx,
        },
        TogetherJoin {
            branch_count: u16,
            accumulator: SlotIdx,
        },
        CollectStart {
            source: SlotIdx,
            limit: u32,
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
            max_attempts: u16,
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
        RetryCheck {
            policy_slot: SlotIdx,
            body: StepIdx,
            exhausted: StepIdx,
        },
        ErrorHandler {
            body: StepIdx,
            handler: StepIdx,
            error_slot: Option<SlotIdx>,
        },
        Jump {
            target: StepIdx,
        },
        WaitUntil {
            deadline_slot: SlotIdx,
        },
        WaitEvent {
            event: SlotIdx,
            timeout_slot: Option<SlotIdx>,
        },
        Ask {
            prompt: SlotIdx,
            timeout_slot: Option<SlotIdx>,
        },
        AskResume {
            answer: SlotIdx,
        },
        Finish {
            result: SlotIdx,
        },
    }

    // `crates/vb_core/src/workflow/error.rs:11-103`. Restricted to the
    // conversion at `crates/vb_core/src/budget/traversal_error.rs:18-31` plus the
    #[derive(Clone, Copy)]
    pub enum WorkflowError {
        EmptyNodes,
        EntryOutOfBounds { entry: StepIdx },
        StepOutOfBounds { step: StepIdx },
        SlotOutOfBounds { slot: SlotIdx },
        ConstOutOfBounds { constant: ConstIdx },
        NodeIdMismatch { expected: StepIdx, actual: StepIdx },
        Expression,
        ResourceContractExceeded { resource: &'static str },
        ResourceContractTooLarge { resource: &'static str },
        StepCountOverflow { actual: u64 },
        DepthOverflow { depth: u16 },
        JumpCycle { step: StepIdx, target: StepIdx },
    }
}

#[allow(non_camel_case_types)]
#[derive(Clone, Copy)]
pub struct BoxedFields(pub ());

#[allow(non_camel_case_types)]
#[derive(Clone, Copy)]
pub struct BoxedSlots(pub ());

#[allow(non_camel_case_types)]
#[derive(Clone, Copy)]
pub struct BoxedExprBranches(pub ());

#[allow(non_camel_case_types)]
#[derive(Clone, Copy)]
pub struct BoxedSlotBranches(pub ());

#[allow(non_camel_case_types)]
#[derive(Clone, Copy)]
pub struct BoxedStepIdxs(pub ());

// ResourceContract — mirror of `crates/vb_core/src/workflow/resource_contract.rs:6-25`

// `crates/vb_core/src/workflow/resource_contract.rs:6-25`.
#[derive(Clone, Copy)]
pub struct ResourceContract {
    pub max_steps: u16,
    pub max_slots: u16,
    pub max_constants: u16,
    pub max_accessors: u16,
    pub max_expressions: u16,
    pub max_expr_stack: u8,
    pub max_step_budget_per_tick: u64,
    pub max_transitions_per_tick: u64,
    pub max_input_bytes: u32,
    pub max_output_bytes: u32,
    pub max_blob_bytes: u64,
    pub max_ipc_payload_bytes: u32,
    pub max_retry_attempts: u16,
    pub max_fanout: u16,
    pub max_collect_items: u32,
    pub max_queue_depth: u32,
    pub max_journal_batch_bytes: u32,
    pub allows_secret_results: bool,
}

// BudgetTraversalError — mirror of `crates/vb_core/src/budget/traversal_error.rs:9-16`

// `crates/vb_core/src/budget/traversal_error.rs:9-16`.
#[derive(Clone, Copy)]
pub enum BudgetTraversalError {
    EntryOutOfBounds { entry: StepIdx },
    StepOutOfBounds { step: StepIdx },
    StepCountOverflow { actual: u64 },
    DepthOverflow { depth: u16 },
    JumpCycle { step: StepIdx, target: StepIdx },
}

// Mirror of `crates/vb_core/src/budget/compute.rs:15-47`. Every field name, type,

// `crates/vb_core/src/budget/compute.rs:15-47`. Field-by-field copy of the
#[derive(Clone, Copy)]
pub struct WholeWorkflowBudget {
    pub max_total_steps: u64,
    pub max_total_slots: u64,
    pub max_fanout: u16,
    pub max_nesting_depth: u16,
    pub max_steps_executable: u32,
    pub max_action_tickets: u32,
    pub max_parallel_in_flight: u16,
    pub max_retries_per_action: u16,
    pub max_gather_pages: u32,
    pub max_gather_items: u32,
    pub max_for_each_iterations: u32,
    pub max_together_branches: u16,
    pub max_repeat_attempts: u16,
    pub max_run_time_seconds: u64,
    pub max_result_bytes: u32,
    pub max_total_slots_written: u32,
    pub max_timer_entries: u32,
    pub max_trace_events: u64,
    pub max_journal_batch_bytes: u32,
    pub max_queue_depth: u32,
    pub max_ipc_payload_bytes: u32,
    pub max_blob_bytes: u64,
    pub max_input_bytes: u32,
    pub max_open_gates: u32,
    pub max_signal_subscriptions: u32,
    pub max_incident_emissions: u64,
    pub max_transitions: u64,
    pub max_journal_bytes_total: u64,
    pub max_value_store_entries: u64,
    pub max_cost_units: u64,
}

impl WholeWorkflowBudget {
    // `crates/vb_core/src/budget/compute.rs:52-56`. Body skipped by Verus;
    #[verifier::external]
    pub fn compute(
        _nodes: &[super::workflow::CompiledNode],
        _entry: StepIdx,
        _contract: &ResourceContract,
    ) -> Result<Self, super::workflow::WorkflowError> {
        loop {}
    }
}


// `crates/vb_core/src/budget/compute.rs:52-56`. Body skipped by Verus.
#[verifier::external]
pub fn whole_workflow_budget_compute(
    nodes: &[super::workflow::CompiledNode],
    entry: StepIdx,
    contract: &ResourceContract,
) -> Result<WholeWorkflowBudget, super::workflow::WorkflowError> {
    WholeWorkflowBudget::compute(nodes, entry, contract)
}
