//      serde derives for `AggregateResourceBudget` at `crates/vb_core/src/budget/aggregate.rs:10` are NOT re-included.
// DRIFT POLICY: This file MUST be regenerated from
//   - `count_and_push_loop_body`            <- crates/vb_core/src/budget/loop_body.rs:222-249
//         loop_body.rs:235 and the addition is `total.checked_add(product)`
//         at loop_body.rs:241; the trailing `push_done_continuation`
//         call at loop_body.rs:246 is performed inline via the
//         `count_body_region_nodes` at loop_body.rs:232)
//           error-exit filter from budget/loop_region.rs:162-177
//   - `find_node_position`                   <- crates/vb_core/src/budget.rs:133-157
//   - `push_done_continuation`              <- crates/vb_core/src/budget/loop_body.rs:251-267
//         via `From<BudgetTraversalError>` at budget/traversal_error.rs:33-40 to
//   - `checked_step_add`                    <- crates/vb_core/src/budget/loop_body.rs:213-218
//   - `update_workflow_metrics` CollectStart arm
//                                          <- crates/vb_core/src/budget/reachable.rs:164-176
//   - `visit_node_for_total_steps`          <- crates/vb_core/src/budget/loop_body.rs:20-143
//         `total.checked_add(1)` at loop_body.rs:42-46 is referenced,
//   - `visit_body_region_node`              <- crates/vb_core/src/budget/loop_region.rs:19-116
//        (production: per-body `count.checked_add(1)` at loop_region.rs:39-44
#![forbid(unsafe_code)]
#![allow(dead_code)]
#![allow(non_snake_case)]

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

// Mirror of `crates/vb_core/src/workflow/resource_contract.rs:6-25`. Field names

// `crates/vb_core/src/workflow/resource_contract.rs:6-25`. Field-by-field copy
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


#[allow(non_camel_case_types)]
#[derive(Clone, Copy)]
pub enum CompiledNodeKind {
    Nop,
    Do {
        action: u16,
        input: SlotIdx,
    },
    ForEachStart {
        input: SlotIdx,
        item_slot: SlotIdx,
        limit: u32,
        body: StepIdx,
        done: StepIdx,
    },
    CollectStart {
        source: SlotIdx,
        limit: u32,
        page_size: u32,
        body: StepIdx,
        done: StepIdx,
    },
    CollectNext {
        collector_slot: SlotIdx,
        body: StepIdx,
        done: StepIdx,
    },
    ReduceStart {
        limit: u32,
        input: SlotIdx,
        accumulator: SlotIdx,
        initial: ConstIdx,
        body: StepIdx,
        done: StepIdx,
    },
    RepeatStart {
        max_attempts: u16,
        body: StepIdx,
        done: StepIdx,
    },
    Jump {
        target: StepIdx,
    },
    Choose {
        otherwise: Option<StepIdx>,
    },
    ChooseSlot {
        otherwise: Option<StepIdx>,
    },
    Finish,
    WaitUntil,
    WaitEvent,
    Ask,
    Other,
}

// `crates/vb_core/src/workflow/node.rs:8-14`. Every field name,
#[derive(Clone, Copy)]
pub struct CompiledRetryPolicy {
    pub max_attempts: u16,
    pub delay_ms: u64,
}

#[derive(Clone, Copy)]
pub struct CompiledNode {
    pub id: StepIdx,
    pub output: NodeOutput,
    pub routing: NodeRouting,
    pub kind: CompiledNodeKind,
    pub retry: Option<CompiledRetryPolicy>,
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

// Mirror of `crates/vb_core/src/budget.rs:234-258` and `:706-753`.

// `crates/vb_core/src/budget.rs:234-258`. Restricted to the
#[derive(Clone, Copy)]
pub enum BudgetTraversalError {
    EntryOutOfBounds { entry: StepIdx },
    StepOutOfBounds { step: StepIdx },
    StepCountOverflow { actual: u64 },
    DepthOverflow { depth: u16 },
    JumpCycle { step: StepIdx, target: StepIdx },
}

// `BudgetError::TotalStepsExceeded` at `crates/vb_core/src/budget/validate_error.rs:7-9`
#[derive(Clone, Copy)]
pub enum BudgetError {
    TotalStepsExceeded { actual: u64, limit: u64 },
}


pub mod workflow {
    use super::{CompiledNode, CompiledNodeKind, StepIdx};

    pub use super::CompiledNode as CompiledNodeT;
    pub use super::CompiledNodeKind as CompiledNodeKindT;

    // `crates/vb_core/src/workflow/error.rs:11-103`. Restricted to the
    #[derive(Clone, Copy)]
    pub enum WorkflowError {
        EntryOutOfBounds { entry: StepIdx },
        StepOutOfBounds { step: StepIdx },
        StepCountOverflow { actual: u64 },
        DepthOverflow { depth: u16 },
        JumpCycle { step: StepIdx, target: StepIdx },
        EmptyNodes,
        SlotOutOfBounds,
        ConstOutOfBounds,
        NodeIdMismatch { expected: StepIdx, actual: StepIdx },
        Expression,
        ResourceContractExceeded,
        ResourceContractTooLarge,
        EmptyBranchTable,
        UnreachableNode { step: StepIdx },
        BackwardEdge { from: StepIdx, to: StepIdx },
        ImproperLoopNesting { inner: StepIdx, outer_done: StepIdx },
        BudgetPolicyExceeded { detail: &'static str },
        Other,
    }
}


// `crates/vb_core/src/budget/loop_body.rs:222-249`.
// filter from `crates/vb_core/src/budget/loop_region.rs:162-177` is inlined.
#[verifier::external]
pub fn count_and_push_loop_body(
    _body_count: u64,
    _iter_count: u64,
    _total: u64,
    nodes: &Vec<CompiledNode>,
    body: StepIdx,
    done: StepIdx,
    node_count: usize,
    stack: &mut Vec<StepIdx>,
) -> Result<u64, BudgetError> {
    let body_count = _body_count;
    let iter_count = _iter_count.max(1);
    let product = match body_count.checked_mul(iter_count) {
        Some(v) => v,
        None => {
            return Err(BudgetError::TotalStepsExceeded {
                actual: u64::MAX,
                limit: u64::MAX,
            });
        }
    };
    let total = match _total.checked_add(product) {
        Some(v) => v,
        None => {
            return Err(BudgetError::TotalStepsExceeded {
                actual: u64::MAX,
                limit: u64::MAX,
            });
        }
    };
    if let Err(error) = push_done_continuation(nodes, done, node_count, stack) {
        return Err(error);
    }
    for node in nodes {
        if body.0 <= node.id.0 && node.id.0 < done.0 {
            if let Some(handler) = node.routing.error.handler() {
                if handler.0 >= done.0 {
                    stack.push(handler);
                }
            }
        }
    }
    Ok(total)
}

// `crates/vb_core/src/budget.rs:133-157`. Body is a faithful copy
#[verifier::external]
pub fn find_node_position(
    nodes: &Vec<CompiledNode>,
    step: StepIdx,
    node_count: usize,
) -> Result<usize, BudgetTraversalError> {
    let direct_idx = step.as_usize();
    if direct_idx < node_count {
        if let Some(node) = nodes.get(direct_idx) {
            if node.id.0 == step.0 {
                return Ok(direct_idx);
            }
        }
    }
    for (position, node) in nodes.iter().enumerate() {
        if node.id.0 == step.0 {
            return Ok(position);
        }
    }
    if direct_idx < node_count {
        return Ok(direct_idx);
    }
    Err(BudgetTraversalError::StepOutOfBounds { step })
}

// `crates/vb_core/src/budget/loop_body.rs:251-267`. Body is a faithful copy
// budget/traversal_error.rs:33-40. The nested `if let` chain of production is
#[verifier::external]
pub fn push_done_continuation(
    nodes: &Vec<CompiledNode>,
    done: StepIdx,
    node_count: usize,
    stack: &mut Vec<StepIdx>,
) -> Result<(), BudgetError> {
    let done_idx = match find_node_position(nodes, done, node_count) {
        Ok(idx) => idx,
        Err(_) => {
            return Err(BudgetError::TotalStepsExceeded {
                actual: u64::MAX,
                limit: u64::MAX,
            });
        }
    };
    if let Some(node) = nodes.get(done_idx) {
        match node.routing.next {
            NodeContinuation::End => {
                if let Some(next_idx) = done_idx.checked_add(1) {
                    if next_idx < nodes.len() {
                        if let Some(next_node) = nodes.get(next_idx) {
                            stack.push(next_node.id);
                        }
                    }
                }
            }
            NodeContinuation::Step(_) => {}
        }
    }
    stack.push(done);
    Ok(())
}

// `crates/vb_core/src/budget/loop_body.rs:213-218`. Pure checked_add of two
#[verifier::external]
pub fn checked_step_add(left: u64, right: u64) -> Result<u64, BudgetTraversalError> {
    match left.checked_add(right) {
        Some(value) => Ok(value),
        None => Err(BudgetTraversalError::StepCountOverflow { actual: u64::MAX }),
    }
}

// `update_workflow_metrics` at `crates/vb_core/src/budget/reachable.rs:164-176`:
#[verifier::external]
pub fn collect_start_update_metrics(
    max_gather_pages: u32,
    max_gather_items: u32,
    limit: u32,
    page_size: u32,
) -> Result<(u32, u32), BudgetTraversalError> {
    let per_page = u64::from(page_size).max(1);
    let pages = u64::from(limit).div_ceil(per_page);
    let pages = match u32::try_from(pages) {
        Ok(v) => v,
        Err(_) => {
            return Err(BudgetTraversalError::StepCountOverflow { actual: u64::MAX });
        }
    };
    let new_pages = match max_gather_pages.checked_add(pages) {
        Some(v) => v,
        None => return Err(BudgetTraversalError::StepCountOverflow { actual: u64::MAX }),
    };
    let new_items = match max_gather_items.checked_add(limit) {
        Some(v) => v,
        None => return Err(BudgetTraversalError::StepCountOverflow { actual: u64::MAX }),
    };
    Ok((new_pages, new_items))
}

// `visit_node_for_total_steps` at `crates/vb_core/src/budget/loop_body.rs:42-46`:
#[verifier::external]
pub fn count_total_steps_step_increment(
    total: u64,
    current: StepIdx,
) -> Result<u64, BudgetTraversalError> {
    match total.checked_add(1) {
        Some(v) => Ok(v),
        None => Err(BudgetTraversalError::StepOutOfBounds { step: current }),
    }
}

// `visit_body_region_node` at `crates/vb_core/src/budget/loop_region.rs:39-44`:
#[verifier::external]
pub fn body_region_step_increment(count: u64) -> Result<u64, BudgetError> {
    match count.checked_add(1) {
        Some(v) => Ok(v),
        None => Err(BudgetError::TotalStepsExceeded {
            actual: u64::MAX,
            limit: u64::MAX,
        }),
    }
}
