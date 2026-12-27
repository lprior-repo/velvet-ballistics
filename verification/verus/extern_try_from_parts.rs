//   - `CompiledWorkflow::try_from_parts` exec signature
//     <- crates/vb_core/src/workflow/compiled.rs:44-46
//     crates/vb_core/src/workflow/profile_construct.rs:8-21
//   - `validate_parts` structural validation
//     <- crates/vb_core/src/workflow/validate.rs:19-40
//   - `validate_budget` budget policy validation
//     <- crates/vb_core/src/workflow/validate.rs:107-113
//   - `validate_budget_result` budget error collapse
//     <- crates/vb_core/src/workflow/validate.rs:115-124
//   - `WholeWorkflowBudget` field set
//     <- crates/vb_core/src/budget/compute.rs:18-49
//   - `WholeWorkflowBudget::compute`
//     <- crates/vb_core/src/budget/compute.rs:54-60
//   - `BoundednessPolicy` field set
//     <- crates/vb_core/src/budget/validate.rs:6-30
//   - `BoundednessPolicy::DEFAULT`
//     <- crates/vb_core/src/budget/validate.rs:33-57
//   - `BoundednessPolicy::validate`
//     <- crates/vb_core/src/budget/validate.rs:59-117
//   - `validate_budget_dimensions`
//     <- crates/vb_core/src/budget/validate.rs:120-167
//   - `validate_extended_budget`
//     <- crates/vb_core/src/budget/validate.rs:169-186
//   - `validate_payload_budget`
//     <- crates/vb_core/src/budget/validate.rs:188-223
//   - `BudgetError`
//     <- crates/vb_core/src/budget/validate_error.rs:7-54
//   - `BudgetError::dimension`
//     <- crates/vb_core/src/budget/validate_error.rs:58-84
//   - `BudgetDimension`
//     <- crates/vb_core/src/budget/validate_error.rs:88-112
//   - `validate_resource_contract`
//     <- crates/vb_core/src/workflow/resource_limits.rs:114-120
//   - `validate_entry`
//     <- crates/vb_core/src/workflow/validate.rs:141-143
//   - `validate_node` / `validate_node_common` / `validate_node_kind`
//     <- crates/vb_core/src/workflow/validate.rs:145-164
//     <- crates/vb_core/src/workflow/validate.rs:193-201
//     <- crates/vb_core/src/workflow/validate_node_kind.rs:13-152
//   - `validate_slots`
//     <- crates/vb_core/src/workflow/validate_node_kind.rs:154-159
//   - `validate_build_list`
//     <- crates/vb_core/src/workflow/validate_node_kind.rs:161-168
//   - `validate_build_object`
//     <- crates/vb_core/src/workflow/validate_node_kind.rs:170-183
//   - `validate_for_each_start`
//     <- crates/vb_core/src/workflow/validate_node_kind.rs:185-195
//   - `validate_slot_and_steps`
//     <- crates/vb_core/src/workflow/validate_node_kind.rs:197-205
//   - `validate_two_steps`
//     <- crates/vb_core/src/workflow/validate_node_kind.rs:207-214
//   - `validate_together`
//     <- crates/vb_core/src/workflow/validate_node_kind.rs:216-226
//   - `validate_nonzero_u16`
//     <- crates/vb_core/src/workflow/validate_node_kind.rs:228-234
//   - `validate_reduce_start`
//     <- crates/vb_core/src/workflow/validate_node_kind.rs:236-250
//   - `validate_reduce_next`
//     <- crates/vb_core/src/workflow/validate_node_kind.rs:252-262
//   - `validate_repeat_start`
//     <- crates/vb_core/src/workflow/validate_node_kind.rs:264-272
//   - `validate_optional_step`
//     <- crates/vb_core/src/workflow/validate_refs.rs:30-35
//   - `validate_slot_choose`
//     <- crates/vb_core/src/workflow/validate_node_kind.rs:274-285
//   - `validate_expr_choose`
//     <- crates/vb_core/src/workflow/validate_node_kind.rs:287-298
//   - `validate_branch_route`
//     <- crates/vb_core/src/workflow/validate_refs.rs:19-28
//   - `MAX_LIST_ITEMS_PER_VALUE` / `MAX_OBJECT_FIELDS_PER_VALUE`
//     <- crates/vb_core/src/limits.rs:33-33
//     <- crates/vb_core/src/limits.rs:35-35
//   - `validate_reduce_branch_targets`
//     <- crates/vb_core/src/workflow/validate.rs:166-179
//   - `validate_for_each_next_targets`
//     <- crates/vb_core/src/workflow/validate.rs:181-191
//   - `validate_input_constraint`
//     <- crates/vb_core/src/workflow/validate.rs:79-105
//   - `CompiledInputConstraint` field set
//     <- crates/vb_core/src/workflow/input_constraint.rs:8-23
//   - `validate_expr`, `validate_step`, `validate_slot`, `validate_const`
//     <- crates/vb_core/src/workflow/validate_refs.rs:37-45
//     <- crates/vb_core/src/workflow/validate_refs.rs:47-53
//     <- crates/vb_core/src/workflow/validate_refs.rs:55-61
//     <- crates/vb_core/src/workflow/validate_refs.rs:63-69
//   - `validate_accessor`
//     <- crates/vb_core/src/workflow/validate_refs.rs:104-117
//   - `validate_symbol`
//     <- crates/vb_core/src/workflow/validate_refs.rs:177-183
//   - `validate_accessor_paths`
//     <- crates/vb_core/src/workflow/validate_refs.rs:119-149
//   - `validate_constants_symbols`
//     <- crates/vb_core/src/workflow/validate_refs.rs:151-161
//   - `validate_build_object_symbols`
//     <- crates/vb_core/src/workflow/validate_refs.rs:163-175
//   - `MAX_PATH_DEPTH`
//     <- crates/vb_core/src/limits.rs:27-27
//   - `validate_reachability`
//     <- crates/vb_core/src/workflow/traversal.rs:9-78
//   - `validate_forward_edges`
//     <- crates/vb_core/src/workflow/forward_edges.rs:10-38
//   - `validate_kind_edges`
//     <- crates/vb_core/src/workflow/forward_edges.rs:40-108
//   - `validate_choose_slot_edges`
//     <- crates/vb_core/src/workflow/forward_edges.rs:110-123
//   - `validate_choose_expr_edges`
//     <- crates/vb_core/src/workflow/forward_edges.rs:125-138
//   - `validate_loop_done_only`
//     <- crates/vb_core/src/workflow/forward_edges.rs:140-142
//   - `nearest_active_owner` (repeat_check_validate)
//     <- crates/vb_core/src/workflow/repeat_check_validate.rs:6-24
//   - `validate_loop_start_edges`
//     <- crates/vb_core/src/workflow/forward_edges.rs:144-152
//   - `validate_together_start_edges`
//     <- crates/vb_core/src/workflow/forward_edges.rs:154-164
//   - `validate_together_branch_edges`
//     <- crates/vb_core/src/workflow/forward_edges.rs:166-174
//   - `validate_forward_target`
//     <- crates/vb_core/src/workflow/forward_edges.rs:176-185
//   - `push_loop_span`
//     <- crates/vb_core/src/workflow/forward_edges.rs:187-232
//   - `validate_no_nested_together` (moved out of workflow/mod.rs)
//     <- crates/vb_core/src/engine/validate/nested_together.rs:4-19
//   - `walk_contains_together_start`
//     <- crates/vb_core/src/engine/validate/nested_together.rs:100-124
//   - `find_inner_together_start`
//     <- crates/vb_core/src/engine/validate/nested_together.rs:126-151
//   - `validate` (repeat_counter_ownership)
//     <- crates/vb_core/src/workflow/repeat_counter_ownership.rs:6-12
//   - `identify_counter_owners`
//     <- crates/vb_core/src/workflow/repeat_counter_ownership.rs:14-35
//   - `validate_slot_ownership`
//     <- crates/vb_core/src/workflow/repeat_counter_ownership.rs:37-72
//   - `is_paired_check`
//     <- crates/vb_core/src/workflow/repeat_counter_ownership.rs:74-109
//   - `writes_slot`
//     <- crates/vb_core/src/workflow/repeat_counter_ownership.rs:111-137
//   - `validate` (loop_regions pairing step)
//     <- crates/vb_core/src/workflow/loop_regions.rs:71-84
//   - `cache_control`
//     <- crates/vb_core/src/workflow/loop_regions/pairing.rs:8-31
//   - `unique_owner`
//     <- crates/vb_core/src/workflow/loop_regions/pairing.rs:33-50
//   - `validate_region_relations`
//     <- crates/vb_core/src/workflow/loop_regions/pairing.rs:52-71
//   - `disjoint_or_nested`
//     <- crates/vb_core/src/workflow/loop_regions/pairing.rs:72-77
//   - `validate_region_edges`
//     <- crates/vb_core/src/workflow/loop_regions/edges.rs:14-39
//   - `collect_kind_targets`
//     <- crates/vb_core/src/workflow/loop_regions/edges.rs:41-60
//   - `validate_edge`
//     <- crates/vb_core/src/workflow/loop_regions/edges.rs:62-86
//   - `owned_backedge`
//     <- crates/vb_core/src/workflow/loop_regions/edges.rs:88-110
//   - `validate_recovery_support`
//     <- crates/vb_core/src/workflow/loop_regions/edges.rs:112-126
//   - `is_finish`
//     <- crates/vb_core/src/workflow/loop_regions/edges.rs:128-133
//   - `collect_node_targets`
//     <- crates/vb_core/src/workflow/traversal.rs:80-156
//   - `crossing` (LoopRegionCrossing constructor)
//     <- crates/vb_core/src/workflow/loop_regions.rs:124-130
//   - `control_shape`
//     <- crates/vb_core/src/workflow/loop_regions/shapes.rs:21-34
//   - `start_shape`
//     <- crates/vb_core/src/workflow/loop_regions/shapes.rs:54-67
//   - `WorkflowError` discriminant set
//     <- crates/vb_core/src/workflow/error.rs:11-109
//   - `WorkflowParts` field set
//     <- crates/vb_core/src/workflow/parts.rs:9-25
//   - `ResourceContract` field set
//     <- crates/vb_core/src/workflow/resource_contract.rs:6-25
//   - `CompiledNode` / `CompiledNodeKind` discriminant set
//     <- crates/vb_core/src/workflow/node.rs:8-14
//     <- crates/vb_core/src/workflow/node_kind.rs:12-177
//   - `ExprProgram` / `ExprOp` discriminant set
//     <- crates/vb_core/src/workflow/expr_program.rs:9-12
//     <- crates/vb_core/src/workflow/expr_program.rs:34-64
//   - `AccessorProgram` / `PathSegment`
//     <- crates/vb_core/src/workflow/parts.rs:28-31
//     <- crates/vb_core/src/workflow/parts.rs:35-38
//   - `ExprBranch` / `SlotBranch`
//     <- crates/vb_core/src/workflow/input_slot.rs:8-11
//     <- crates/vb_core/src/workflow/input_slot.rs:14-17
#![forbid(unsafe_code)]
#![allow(dead_code)]
#[verifier::external]
#[path = "production_inner/try_from_parts_production.rs"]
pub mod production_try_from_parts;
use vstd::prelude::*;

// (`crates/vb_core/src/workflow/node_kind.rs:12-177`) so a field drift
#[verifier::external]
fn compiled_node_kind_drift_check() {
    let _kind = production_try_from_parts::CompiledNodeKind::Do {
        action: production_try_from_parts::ActionId::new(0),
        input: production_try_from_parts::SlotIdx::new(0),
    };
    let _kind = production_try_from_parts::CompiledNodeKind::SetConst {
        value: production_try_from_parts::ConstIdx::new(0),
    };
    let _kind = production_try_from_parts::CompiledNodeKind::Finish {
        result: production_try_from_parts::SlotIdx::new(0),
    };
}

// `crates/vb_core/src/workflow/error.rs:11-109`. The projection collapses
#[derive(Clone, Copy)]
pub enum SpecWorkflowError {
    RepeatCounterForeignWrite,
    EmptyNodes,
    EntryOutOfBounds,
    StepOutOfBounds,
    SlotOutOfBounds,
    ConstOutOfBounds,
    NodeIdMismatch,
    ExpressionInvalid,
    ResourceContractExceeded,
    ResourceContractTooLarge,
    EmptyBranchTable,
    UnreachableNode,
    BackwardEdge,
    ReduceBranchTargetAlias,
    ForEachBranchTargetAlias,
    ImproperLoopNesting,
    BudgetPolicyExceeded,
    StepCountOverflow,
    DepthOverflow,
    SymbolOutOfBounds,
    AccessorPathTooDeep,
    JumpCycle,
    NestedTogether,
    InputSlotOutOfBounds,
    DuplicateInputSlot,
    NonCanonicalInputSlotOrder,
    InconsistentInputConstraint,
    LoopRegionUnpaired,
    LoopRegionCrossing,
    LoopRegionUnsupported,
}
#[derive(Clone, Copy)]
pub enum SpecValidationResult {
    Ok,
    Err(SpecWorkflowError),
}
// `crates/vb_core/src/workflow/resource_contract.rs:6-25`. Each `u16`/`u32`/`u64`
#[derive(Clone, Copy)]
pub struct SpecResourceContract {
    pub max_steps: u32,
    pub max_slots: u32,
    pub max_constants: u32,
    pub max_accessors: u32,
    pub max_expressions: u32,
    pub max_expr_stack: u32,
    pub max_step_budget_per_tick: u64,
    pub max_transitions_per_tick: u64,
    pub max_input_bytes: u32,
    pub max_output_bytes: u32,
    pub max_blob_bytes: u64,
    pub max_ipc_payload_bytes: u32,
    pub max_retry_attempts: u32,
    pub max_fanout: u32,
    pub max_collect_items: u32,
    pub max_queue_depth: u32,
    pub max_journal_batch_bytes: u32,
    pub allows_secret_results: bool,
}
// `crates/vb_core/src/workflow/node_kind.rs:12-177`. Discriminant ordering
#[derive(Clone)]
pub enum SpecNodeKind {
    Nop,
    SetConst { value: u32 },
    Copy { source: u32 },
    EvalExpr { expr: u32 },
    BuildObject { field_count: u32 },
    BuildList { item_count: u32 },
    Do { action: u32, input: u32 },
    Choose {
        branch_count: u32,
        has_otherwise: u8,
    },
    ChooseSlot {
        branch_count: u32,
        has_otherwise: u8,
    },
    ForEachStart {
        input: u32,
        item_slot: u32,
        limit: u32,
        body: u32,
        done: u32,
    },
    ForEachNext {
        iterator_slot: u32,
        body: u32,
        done: u32,
    },
    ForEachJoin { output: u32 },
    TogetherStart {
        branch_count: u32,
        join: u32,
    },
    TogetherBranch {
        branch: u32,
        entry: u32,
        join: u32,
        accumulator: u32,
    },
    TogetherJoin {
        branch_count: u32,
        accumulator: u32,
    },
    CollectStart {
        source: u32,
        limit: u32,
        page_size: u32,
        body: u32,
        done: u32,
    },
    CollectPage {
        collector_slot: u32,
        body: u32,
        done: u32,
    },
    CollectNext {
        collector_slot: u32,
        body: u32,
        done: u32,
    },
    CollectFinish { collector_slot: u32 },
    ReduceStart {
        limit: u32,
        input: u32,
        accumulator: u32,
        initial: u32,
        body: u32,
        done: u32,
    },
    ReduceNext {
        iterator_slot: u32,
        accumulator: u32,
        body: u32,
        done: u32,
    },
    ReduceFinish { accumulator: u32 },
    RepeatStart {
        max_attempts: u32,
        body: u32,
        done: u32,
    },
    RepeatAttempt {
        attempt_slot: u32,
        body: u32,
        done: u32,
    },
    RepeatCheck {
        attempt_slot: u32,
        done: u32,
    },
    RepeatFinish { result: u32 },
    WaitUntil { deadline_slot: u32 },
    WaitEvent {
        event: u32,
        has_timeout: u8,
    },
    Ask {
        prompt: u32,
        has_timeout: u8,
    },
    AskResume { answer: u32 },
    RetryCheck {
        policy_slot: u32,
        body: u32,
        exhausted: u32,
    },
    ErrorHandler {
        body: u32,
        handler: u32,
        has_error_slot: u8,
    },
    Jump { target: u32 },
    Finish { result: u32 },
}
// `crates/vb_core/src/workflow/node.rs:8-14`.
#[derive(Clone)]
pub struct SpecNode {
    pub id: u32,
    pub has_output: u8,
    pub has_next: u8,
    pub has_on_error: u8,
    pub has_error_slot: u8,
    pub kind: SpecNodeKind,
}
// (`crates/vb_core/src/workflow/expr_program.rs:34-64`, classified by
// `expr_stack_effect` at workflow/expr_program.rs:125-138): `Push` covers `LoadSlot` /
// `validate_accessor` bound check (workflow/validate_refs.rs:104-117);
#[derive(Clone, Copy)]
pub enum SpecExprOp {
    Push,
    LoadAccessor(u32),
    Unary,
    AppendIf,
    Binary,
}
// `crates/vb_core/src/workflow/expr_program.rs:9-12`. The projection
// (`ExprProgram::try_from_parts`, workflow/expr_program.rs:20-29).
#[derive(Clone)]
pub struct SpecExprProgram {
    pub max_stack: u32,
    pub ops: Vec<SpecExprOp>,
}
// `crates/vb_core/src/workflow/parts.rs:35-38`: `Field` carries the
// (workflow/validate_refs.rs:119-149) and is modelled by
#[derive(Clone, Copy)]
pub enum SpecPathSegment {
    Field(u32),
    Index(u32),
}
// `crates/vb_core/src/workflow/parts.rs:28-31`. The projection
#[derive(Clone)]
pub struct SpecAccessor {
    pub root: u32,
    pub path: Vec<SpecPathSegment>,
}
// `crates/vb_core/src/workflow/input_constraint.rs:8-23`. Only the bounds
// `validate_input_constraint` (workflow/validate.rs:79-105) reads are
#[derive(Clone, Copy)]
pub struct SpecInputConstraint {
    pub has_min: u8,
    pub min: i64,
    pub has_max: u8,
    pub max: i64,
    pub has_min_length: u8,
    pub min_length: i64,
    pub has_max_length: u8,
    pub max_length: i64,
}
// `validate_node_kind` (`crates/vb_core/src/workflow/validate_node_kind.rs:13-152`)
// from `crates/vb_core/src/limits.rs:33-35`); `NonZero(value)` is the
#[derive(Clone, Copy)]
pub enum SpecKindRef {
    Slot(u32),
    Step(u32),
    Const(u32),
    Expr(u32),
    Count(u32, u32),
    NonZero(u32),
}
// `crates/vb_core/src/budget/compute.rs:17-48`: the computed budget
// (budget/compute.rs:54-59). Production `u64` fields stay `u64`;
#[derive(Clone, Copy)]
pub struct SpecComputedBudget {
    pub max_total_steps: u64,
    pub max_total_slots: u64,
    pub max_fanout: u32,
    pub max_nesting_depth: u32,
    pub max_steps_executable: u32,
    pub max_action_tickets: u32,
    pub max_parallel_in_flight: u32,
    pub max_retries_per_action: u32,
    pub max_gather_pages: u32,
    pub max_gather_items: u32,
    pub max_for_each_iterations: u32,
    pub max_together_branches: u32,
    pub max_repeat_attempts: u32,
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
// `crates/vb_core/src/workflow/parts.rs:9-25`. Only the fields
#[derive(Clone)]
pub struct SpecWorkflowParts {
    pub nodes_len: u32,
    pub entry: u32,
    pub slot_count: u32,
    pub symbols_count: u32,
    pub expressions_len: u32,
    pub accessors_len: u32,
    pub constants_len: u32,
    // `validate_node_id` (workflow/validate.rs:126-139).
    pub nodes_meta: Vec<SpecNodeMeta>,
    pub expressions: Vec<SpecExprProgram>,
    pub accessors: Vec<SpecAccessor>,
    pub resource_contract: SpecResourceContract,
    // (workflow/validate.rs:42-77). Each value is the slot index of one
    pub input_slots: Vec<u32>,
    // `validate_input_constraint` (workflow/validate.rs:79-105).
    pub input_constraints: Vec<SpecInputConstraint>,
    // loop_regions/edges.rs:14-39). `kind_targets[i]` is node i's
    // (workflow/traversal.rs:80-156): branch targets then `otherwise`
    // `collect_kind_targets` (crates/vb_core/src/workflow/loop_regions/edges.rs:41-60) has no projection
    pub kind_targets: Vec<Vec<u32>>,
    // repeat_counter_ownership.rs:111-137). `written_slots[i]`
    pub written_slots: Vec<Vec<u32>>,
    // `validate_node_kind` (workflow/validate_node_kind.rs:13-152).
    // workflow/validate_refs.rs:19-28) runs before this inventory, driven
    pub kind_refs: Vec<Vec<SpecKindRef>>,
    // `validate_constants_symbols` (workflow/validate_refs.rs:151-161).
    // (crates/vb_core/src/value/slot.rs:48); non-`Symbol` constants contribute no
    // (workflow/validate_refs.rs:177-183).
    pub constants_symbols: Vec<u32>,
    // `validate_build_object_symbols` (workflow/validate_refs.rs:163-175).
    pub build_object_field_symbols: Vec<Vec<u32>>,
    // (`validate_budget`, workflow/validate.rs:107-113). Production
    // (budget/compute.rs:54-59) and validates it against
    // `BoundednessPolicy::DEFAULT` (budget/validate.rs:33-57); the
    pub computed_budget: SpecComputedBudget,
}
#[derive(Clone, Copy)]
pub struct SpecNodeMeta {
    pub id: u32,
    pub has_output: u8,
    pub out_slot: u32,
    pub has_next: u8,
    pub next_step: u32,
    pub has_on_error: u8,
    pub on_error_step: u32,
    pub has_error_slot: u8,
    pub error_slot: u32,
    pub kind_disc: u32,
    pub has_branch_table_no_otherwise: u8,
    // (`control_shape`, loop_regions/shapes.rs:21-34). RepeatCheck derives its
    pub has_ctrl_shape: u8,
    // `control_shape` body (loop_regions/shapes.rs:21-34).
    pub ctrl_body: u32,
    pub ctrl_done: u32,
    pub ctrl_state_a: u32,
    pub ctrl_state_b: u32,
    // (`start_shape`, loop_regions/shapes.rs:54-67). A start whose shape needs
    pub has_start_shape: u8,
    // `start_shape` body (loop_regions/shapes.rs:54-67).
    pub start_body: u32,
    pub start_done: u32,
    pub start_state_a: u32,
    pub start_state_b: u32,
    pub has_branch_targets: u8,
    // workflow/validate.rs:166-179 / workflow/validate.rs:181-191).
    pub branch_body: u32,
    pub branch_done: u32,
}
// `crates/vb_core/src/workflow/node_kind.rs:12-177`. Used by the
pub const fn spec_node_kind_nop() -> u32 { 0 }
pub const fn spec_node_kind_set_const() -> u32 { 1 }
pub const fn spec_node_kind_copy() -> u32 { 2 }
pub const fn spec_node_kind_eval_expr() -> u32 { 3 }
pub const fn spec_node_kind_build_object() -> u32 { 4 }
pub const fn spec_node_kind_build_list() -> u32 { 5 }
pub const fn spec_node_kind_do() -> u32 { 6 }
pub const fn spec_node_kind_choose() -> u32 { 7 }
pub const fn spec_node_kind_choose_slot() -> u32 { 8 }
pub const fn spec_node_kind_foreach_start() -> u32 { 9 }
pub const fn spec_node_kind_foreach_next() -> u32 { 10 }
pub const fn spec_node_kind_foreach_join() -> u32 { 11 }
pub const fn spec_node_kind_together_start() -> u32 { 12 }
pub const fn spec_node_kind_together_branch() -> u32 { 13 }
pub const fn spec_node_kind_together_join() -> u32 { 14 }
pub const fn spec_node_kind_collect_start() -> u32 { 15 }
pub const fn spec_node_kind_collect_page() -> u32 { 16 }
pub const fn spec_node_kind_collect_next() -> u32 { 17 }
pub const fn spec_node_kind_collect_finish() -> u32 { 18 }
pub const fn spec_node_kind_reduce_start() -> u32 { 19 }
pub const fn spec_node_kind_reduce_next() -> u32 { 20 }
pub const fn spec_node_kind_reduce_finish() -> u32 { 21 }
pub const fn spec_node_kind_repeat_start() -> u32 { 22 }
pub const fn spec_node_kind_repeat_attempt() -> u32 { 23 }
pub const fn spec_node_kind_repeat_check() -> u32 { 24 }
pub const fn spec_node_kind_repeat_finish() -> u32 { 25 }
pub const fn spec_node_kind_wait_until() -> u32 { 26 }
pub const fn spec_node_kind_wait_event() -> u32 { 27 }
pub const fn spec_node_kind_ask() -> u32 { 28 }
pub const fn spec_node_kind_ask_resume() -> u32 { 29 }
pub const fn spec_node_kind_retry_check() -> u32 { 30 }
pub const fn spec_node_kind_error_handler() -> u32 { 31 }
pub const fn spec_node_kind_jump() -> u32 { 32 }
pub const fn spec_node_kind_finish() -> u32 { 33 }
pub const fn spec_ref_none() -> u32 { u32::MAX }
// (`validate_edge`, loop_regions/edges.rs:62-86). The projection
pub const fn spec_loop_edge_origin_next() -> u32 { 0 }
pub const fn spec_loop_edge_origin_error() -> u32 { 1 }
pub const fn spec_loop_edge_origin_kind() -> u32 { 2 }
// (`crates/vb_core/src/workflow/loop_regions.rs:7-12`): the
#[derive(Clone, Copy)]
pub struct SpecLoopRegion {
    pub start: u32,
    pub body: u32,
    pub control: u32,
    pub done: u32,
}
// `CompiledLoopRegion::contains` (loop_regions.rs:61-63): the step lies in the inclusive body /
pub const fn region_contains(region: SpecLoopRegion, step: u32) -> bool {
    region.body <= step && step <= region.control
}
// (loop_regions/pairing.rs:72-77): two regions are properly
pub const fn disjoint_or_nested(first: SpecLoopRegion, second: SpecLoopRegion) -> bool {
    first.control < second.body
        || second.control < first.body
        || (first.body < second.body && second.control < first.control)
        || (second.body < first.body && first.control < second.control)
}
pub const fn spec_validation_result_is_ok(r: SpecValidationResult) -> bool {
    matches!(r, SpecValidationResult::Ok)
}
pub const fn spec_workflow_error_is_bound_violation(e: SpecWorkflowError) -> bool {
    matches!(
        e,
        SpecWorkflowError::RepeatCounterForeignWrite
            | SpecWorkflowError::EmptyNodes
            | SpecWorkflowError::EntryOutOfBounds
            | SpecWorkflowError::StepOutOfBounds
            | SpecWorkflowError::SlotOutOfBounds
            | SpecWorkflowError::ConstOutOfBounds
            | SpecWorkflowError::ExpressionInvalid
            | SpecWorkflowError::SymbolOutOfBounds
            | SpecWorkflowError::AccessorPathTooDeep
            | SpecWorkflowError::InputSlotOutOfBounds
            | SpecWorkflowError::DuplicateInputSlot
            | SpecWorkflowError::NonCanonicalInputSlotOrder
            | SpecWorkflowError::InconsistentInputConstraint
    )
}
// (workflow/validate.rs:166-179) and `validate_for_each_next_targets`
// (workflow/validate.rs:181-191). Returns the alias error when the
#[verifier::external]
pub fn branch_target_alias_error(meta: SpecNodeMeta) -> Option<SpecWorkflowError> {
    if meta.has_branch_targets != 1 || meta.branch_body != meta.branch_done {
        return None;
    }
    match meta.kind_disc {
        19 | 20 => Some(SpecWorkflowError::ReduceBranchTargetAlias),
        10 => Some(SpecWorkflowError::ForEachBranchTargetAlias),
        _ => None,
    }
}

// (workflow/validate.rs:79-105), in production order: min/max range,
#[verifier::external]
pub fn input_constraint_error(constraint: SpecInputConstraint) -> Option<SpecWorkflowError> {
    if constraint.has_min == 1 && constraint.has_max == 1 && constraint.min > constraint.max {
        return Some(SpecWorkflowError::InconsistentInputConstraint);
    }
    if constraint.has_min_length == 1
        && constraint.has_max_length == 1
        && constraint.min_length > constraint.max_length
    {
        return Some(SpecWorkflowError::InconsistentInputConstraint);
    }
    if (constraint.has_min_length == 1 && constraint.min_length < 0)
        || (constraint.has_max_length == 1 && constraint.max_length < 0)
    {
        return Some(SpecWorkflowError::InconsistentInputConstraint);
    }
    None
}

// `validate_node_kind` (`crates/vb_core/src/workflow/validate_node_kind.rs:13-152`)
// `SlotOutOfBounds` (`validate_slot`, crates/vb_core/src/workflow/validate_refs.rs:55-61),
// `StepOutOfBounds` (`validate_step`, crates/vb_core/src/workflow/validate_refs.rs:47-53),
// `ConstOutOfBounds` (`validate_const`, crates/vb_core/src/workflow/validate_refs.rs:63-69),
// `ExpressionInvalid` (`validate_expr`, crates/vb_core/src/workflow/validate_refs.rs:37-45, which
// crates/vb_core/src/workflow/validate_node_kind.rs:161-168 / workflow/validate_node_kind.rs:170-183) or a zero nonzero-checked value
// (`validate_nonzero_u16`, crates/vb_core/src/workflow/validate_node_kind.rs:228-234). Returns `None` when
// (`validate_branch_route`, crates/vb_core/src/workflow/validate_refs.rs:19-28) runs before this
#[verifier::external]
pub fn kind_ref_error(
    refs: &Vec<SpecKindRef>,
    slot_count: u32,
    node_count: u32,
    constants_len: u32,
    expressions_len: u32,
) -> Option<SpecWorkflowError> {
    for r in refs {
        match r {
            SpecKindRef::Slot(value) => {
                if *value >= slot_count {
                    return Some(SpecWorkflowError::SlotOutOfBounds);
                }
            }
            SpecKindRef::Step(value) => {
                if *value >= node_count {
                    return Some(SpecWorkflowError::StepOutOfBounds);
                }
            }
            SpecKindRef::Const(value) => {
                if *value >= constants_len {
                    return Some(SpecWorkflowError::ConstOutOfBounds);
                }
            }
            SpecKindRef::Expr(value) => {
                if *value >= expressions_len {
                    return Some(SpecWorkflowError::ExpressionInvalid);
                }
            }
            SpecKindRef::Count(len, cap) => {
                if *len > *cap {
                    return Some(SpecWorkflowError::ResourceContractExceeded);
                }
            }
            SpecKindRef::NonZero(value) => {
                if *value == 0 {
                    return Some(SpecWorkflowError::ResourceContractExceeded);
                }
            }
        }
    }
    None
}

// (`crates/vb_core/src/budget/validate.rs:59-117`, via
// `validate_extended_budget` at budget/validate.rs:169-186,
// `validate_payload_budget` at budget/validate.rs:188-223, and
// `validate_budget_dimensions` at budget/validate.rs:120-167). Checks the 23
// its `DEFAULT` cap (budget/validate.rs:33-57), or `None` when every
// (`validate_budget_result`, workflow/validate.rs:115-124), so the
#[verifier::external]
pub fn budget_error(budget: SpecComputedBudget) -> Option<SpecWorkflowError> {
    if budget.max_total_steps > 1_000_000 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_total_slots > 65_535 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_fanout > 64 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_nesting_depth > 8 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_action_tickets > 100_000 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_parallel_in_flight > 256 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_run_time_seconds > 2_592_000 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_result_bytes > 262_144 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_steps_executable > 1_000_000 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_timer_entries > 1_000_000 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_trace_events > 1_000_000 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_journal_batch_bytes > 1_048_576 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_queue_depth > 1_024 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_ipc_payload_bytes > 1_048_576 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_blob_bytes > 16_777_216 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_input_bytes > 1_048_576 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_open_gates > 1_000_000 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_signal_subscriptions > 1_000_000 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_incident_emissions > 1_000_000 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_transitions > 10_000_000 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_journal_bytes_total > 1_048_576_000_000 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_value_store_entries > 2_000_000 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    if budget.max_cost_units > 100_000 {
        return Some(SpecWorkflowError::BudgetPolicyExceeded);
    }
    None
}

// (workflow/validate.rs:126-139): returns `Some(NodeIdMismatch)`
#[verifier::external]
pub fn node_id_error(meta: SpecNodeMeta, index: usize) -> Option<SpecWorkflowError> {
    if meta.id as usize == index {
        None
    } else {
        Some(SpecWorkflowError::NodeIdMismatch)
    }
}

// `expr_stack_effect` (workflow/expr_program.rs:125-138): `(pop, push)`.
fn expr_stack_effect(op: SpecExprOp) -> (u32, u32) {
    match op {
        SpecExprOp::Push => (0, 1),
        SpecExprOp::LoadAccessor(_) => (0, 1),
        SpecExprOp::Unary => (1, 1),
        SpecExprOp::AppendIf => (3, 1),
        SpecExprOp::Binary => (2, 1),
    }
}

// (workflow/validate_refs.rs:71-80) for one expression program:
// `ExprProgram::try_from_parts` (workflow/expr_program.rs:20-29) runs
// `check_expr_stack_bound` (workflow/expr_program.rs:66-77), which runs
// `validate_expr_op_count` (workflow/expr_program.rs:79-87), then
// `apply_expr_stack_effect` (workflow/expr_program.rs:89-99) and the
// (workflow/expr_program.rs:101-107) against the claimed `max_stack`,
// then `validate_expr_final_depth` (workflow/expr_program.rs:109-117),
// (workflow/validate_refs.rs:82-92) with `validate_accessor`
// (workflow/validate_refs.rs:104-117). Every failure is a `CoreError`
// (workflow/parts.rs:35-38) to `SpecWorkflowError::ExpressionInvalid`,
// `max_stack <= contract.max_expr_stack <= 64` (crates/vb_core/src/limits.rs:19),
#[verifier::external]
pub fn expr_error(program: &SpecExprProgram, accessors_len: u32) -> Option<SpecWorkflowError> {
    if program.ops.len() > 256 {
        return Some(SpecWorkflowError::ExpressionInvalid);
    }
    let mut depth: u32 = 0;
    let mut required: u32 = 0;
    for op in &program.ops {
        let (pop, push) = expr_stack_effect(*op);
        if depth < pop {
            return Some(SpecWorkflowError::ExpressionInvalid);
        }
        depth = depth - pop + push;
        if depth > required {
            required = depth;
        }
        if required > program.max_stack || required > 64 {
            return Some(SpecWorkflowError::ExpressionInvalid);
        }
    }
    if depth == 0 || depth > 1 {
        return Some(SpecWorkflowError::ExpressionInvalid);
    }
    if required != program.max_stack {
        return Some(SpecWorkflowError::ExpressionInvalid);
    }
    for op in &program.ops {
        if let SpecExprOp::LoadAccessor(index) = op {
            if *index >= accessors_len {
                return Some(SpecWorkflowError::ExpressionInvalid);
            }
        }
    }
    None
}

// (workflow/validate_refs.rs:119-149) for one accessor program, in
// (crates/vb_core/src/limits.rs:27), then each segment in
// (workflow/validate_refs.rs:177-183, `symbol.get() < symbols_count`
#[verifier::external]
pub fn accessor_path_error(
    accessor: &SpecAccessor,
    symbols_count: u32,
) -> Option<SpecWorkflowError> {
    if accessor.path.len() > 16 {
        return Some(SpecWorkflowError::AccessorPathTooDeep);
    }
    for segment in &accessor.path {
        match *segment {
            SpecPathSegment::Field(symbol) => {
                if symbol >= symbols_count {
                    return Some(SpecWorkflowError::SymbolOutOfBounds);
                }
            }
            SpecPathSegment::Index(index) => {
                if index == u32::MAX {
                    return Some(SpecWorkflowError::ExpressionInvalid);
                }
            }
        }
    }
    None
}

// (workflow/validate_refs.rs:151-161): each `ConstValue::Symbol`
// (workflow/validate_refs.rs:177-183, `symbol.get() < symbols_count`
#[verifier::external]
pub fn constants_symbols_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    for symbol in &parts.constants_symbols {
        if *symbol >= parts.symbols_count {
            return Some(SpecWorkflowError::SymbolOutOfBounds);
        }
    }
    None
}

// (workflow/validate_refs.rs:163-175): each `BuildObject` field symbol,
// via `validate_symbol` (workflow/validate_refs.rs:177-183,
#[verifier::external]
pub fn build_object_symbols_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    for fields in &parts.build_object_field_symbols {
        for symbol in fields {
            if *symbol >= parts.symbols_count {
                return Some(SpecWorkflowError::SymbolOutOfBounds);
            }
        }
    }
    None
}

// `crates/vb_core/src/workflow/validate.rs:145-164`, applied to a
#[verifier::external]
pub fn validate_node_pure(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
    slot_count: u32,
    node_count: u32,
    expressions_len: u32,
    accessors_len: u32,
    constants_len: u32,
    symbols_count: u32,
) -> Option<SpecWorkflowError> {
    // 1. validate_node_common (workflow/validate.rs:193-201)
    if meta.has_output == 1 && meta.out_slot >= slot_count {
        return Some(SpecWorkflowError::SlotOutOfBounds);
    }
    if meta.has_next == 1 && meta.next_step >= node_count {
        return Some(SpecWorkflowError::StepOutOfBounds);
    }
    if meta.has_on_error == 1 && meta.on_error_step >= node_count {
        return Some(SpecWorkflowError::StepOutOfBounds);
    }
    if meta.has_error_slot == 1 && meta.error_slot >= slot_count {
        return Some(SpecWorkflowError::SlotOutOfBounds);
    }
    // 2. validate_node_kind (workflow/validate_node_kind.rs:13-152). Choose /
    if (meta.kind_disc == 7 || meta.kind_disc == 8)
        && meta.has_branch_table_no_otherwise == 1
    {
        return Some(SpecWorkflowError::EmptyBranchTable);
    }
    if let Some(err) = kind_ref_error(
        kind_refs,
        slot_count,
        node_count,
        constants_len,
        expressions_len,
    ) {
        return Some(err);
    }
    // 3. validate_reduce_branch_targets (workflow/validate.rs:166-179)
    // + validate_for_each_next_targets (workflow/validate.rs:181-191).
    branch_target_alias_error(meta)
}
// (`start_shape(node) == Some(shape)` in crates/vb_core/src/workflow/loop_regions/pairing.rs:33-50, where
pub const fn loop_shape_matches(control: SpecNodeMeta, start: SpecNodeMeta) -> bool {
    control.ctrl_body == start.start_body
        && control.ctrl_done == start.start_done
        && control.ctrl_state_a == start.start_state_a
        && control.ctrl_state_b == start.start_state_b
}

// (crates/vb_core/src/workflow/loop_regions/pairing.rs:33-50) for one cached control. Returns the unique
#[verifier::external]
pub fn pairing_owner(parts: &SpecWorkflowParts, control: SpecNodeMeta) -> Option<u32> {
    let mut owner: Option<u32> = None;
    for candidate in parts.nodes_meta.iter() {
        if candidate.has_start_shape != 1 || !loop_shape_matches(control, *candidate) {
            continue;
        }
        let ordered = candidate.id < control.ctrl_body
            && control.ctrl_body < control.id
            && control.id < control.ctrl_done;
        if owner.is_some() || !ordered {
            return None;
        }
        owner = Some(candidate.id);
    }
    owner
}

// (`cache_control` + `unique_owner`, crates/vb_core/src/workflow/loop_regions/pairing.rs:8-50), applied to
// id (`shape.body > node.id` skips the control, crates/vb_core/src/workflow/loop_regions/pairing.rs:8-31).
#[verifier::external]
pub fn loop_pairing_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    for meta in parts.nodes_meta.iter() {
        if meta.has_ctrl_shape != 1 || meta.ctrl_body > meta.id {
            continue;
        }
        if pairing_owner(parts, *meta).is_none() {
            return Some(SpecWorkflowError::LoopRegionUnpaired);
        }
    }
    None
}

// (`cache_control`, crates/vb_core/src/workflow/loop_regions/pairing.rs:8-31): one `SpecLoopRegion` per
#[verifier::external]
pub fn loop_regions_table(parts: &SpecWorkflowParts) -> Option<Vec<SpecLoopRegion>> {
    let mut regions = Vec::new();
    for meta in parts.nodes_meta.iter() {
        if meta.has_ctrl_shape != 1 || meta.ctrl_body > meta.id {
            continue;
        }
        match pairing_owner(parts, *meta) {
            Some(start) => regions.push(SpecLoopRegion {
                start,
                body: meta.ctrl_body,
                control: meta.id,
                done: meta.ctrl_done,
            }),
            None => return None,
        }
    }
    Some(regions)
}

// (crates/vb_core/src/workflow/loop_regions/pairing.rs:52-71): every pair of cached regions, first in
#[verifier::external]
pub fn loop_region_relations_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    let regions = match loop_regions_table(parts) {
        Some(regions) => regions,
        None => return None,
    };
    for first in regions.iter() {
        for second in regions.iter() {
            if first.control >= second.control {
                continue;
            }
            if first.start == second.start {
                return Some(SpecWorkflowError::LoopRegionUnpaired);
            }
            if !disjoint_or_nested(*first, *second) {
                return Some(SpecWorkflowError::LoopRegionCrossing);
            }
        }
    }
    None
}

// (`regions.get(node.id)` in crates/vb_core/src/workflow/loop_regions/edges.rs:88-110). The table holds one
#[verifier::external]
fn region_for_control(regions: &[SpecLoopRegion], control: u32) -> Option<SpecLoopRegion> {
    for region in regions.iter() {
        if region.control == control {
            return Some(*region);
        }
    }
    None
}

// Pure projection of `is_finish` (crates/vb_core/src/workflow/loop_regions/edges.rs:128-133): the step
#[verifier::external]
fn is_finish_step(parts: &SpecWorkflowParts, step: u32) -> bool {
    for meta in parts.nodes_meta.iter() {
        if meta.id == step && meta.kind_disc == spec_node_kind_finish() {
            return true;
        }
    }
    false
}

// Pure projection of `owned_backedge` (crates/vb_core/src/workflow/loop_regions/edges.rs:88-110): a
#[verifier::external]
fn owned_backedge(
    regions: &[SpecLoopRegion],
    outer: SpecLoopRegion,
    node: SpecNodeMeta,
    to: u32,
    origin: u32,
) -> bool {
    let expected = if node.kind_disc == spec_node_kind_repeat_check() {
        spec_loop_edge_origin_next()
    } else {
        spec_loop_edge_origin_kind()
    };
    if origin != expected {
        return false;
    }
    match region_for_control(regions, node.id) {
        Some(inner) => {
            inner.body == to && outer.body <= inner.body && inner.control <= outer.control
        }
        None => false,
    }
}

// Pure projection of `validate_edge` (crates/vb_core/src/workflow/loop_regions/edges.rs:62-86) for one edge
#[verifier::external]
fn validate_loop_edge(
    parts: &SpecWorkflowParts,
    region: SpecLoopRegion,
    regions: &[SpecLoopRegion],
    node: SpecNodeMeta,
    to: u32,
    origin: u32,
) -> Option<SpecWorkflowError> {
    let from_in = region_contains(region, node.id);
    let to_in = region_contains(region, to);
    if !from_in && to_in {
        if origin != spec_loop_edge_origin_kind() || node.id != region.start || to != region.body {
            return Some(SpecWorkflowError::LoopRegionCrossing);
        }
    } else if from_in && !to_in {
        if to != region.done && !is_finish_step(parts, to) {
            return Some(SpecWorkflowError::LoopRegionCrossing);
        }
    } else if from_in
        && to_in
        && to <= node.id
        && !owned_backedge(regions, region, node, to, origin)
    {
        return Some(SpecWorkflowError::LoopRegionCrossing);
    }
    None
}

// Pure projection of `validate_region_edges` (crates/vb_core/src/workflow/loop_regions/edges.rs:14-39)
// (`validate_recovery_support`, crates/vb_core/src/workflow/loop_regions/edges.rs:112-126): a node inside
#[verifier::external]
pub fn loop_region_edges_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    let regions = match loop_regions_table(parts) {
        Some(regions) => regions,
        None => return None,
    };
    for region in regions.iter() {
        if region_contains(*region, parts.entry) {
            return Some(SpecWorkflowError::LoopRegionCrossing);
        }
        for (index, meta) in parts.nodes_meta.iter().enumerate() {
            if meta.has_next == 1 {
                if let Some(err) = validate_loop_edge(
                    parts,
                    *region,
                    &regions,
                    *meta,
                    meta.next_step,
                    spec_loop_edge_origin_next(),
                ) {
                    return Some(err);
                }
            }
            if meta.has_on_error == 1 {
                if let Some(err) = validate_loop_edge(
                    parts,
                    *region,
                    &regions,
                    *meta,
                    meta.on_error_step,
                    spec_loop_edge_origin_error(),
                ) {
                    return Some(err);
                }
            }
            if let Some(targets) = parts.kind_targets.get(index) {
                for target in targets.iter() {
                    if let Some(err) = validate_loop_edge(
                        parts,
                        *region,
                        &regions,
                        *meta,
                        *target,
                        spec_loop_edge_origin_kind(),
                    ) {
                        return Some(err);
                    }
                }
            }
            if region_contains(*region, meta.id) {
                let internal_handler = meta.has_on_error == 1
                    && region_contains(*region, meta.on_error_step)
                    && !is_finish_step(parts, meta.on_error_step);
                if internal_handler || meta.kind_disc == spec_node_kind_error_handler() {
                    return Some(SpecWorkflowError::LoopRegionUnsupported);
                }
            }
        }
    }
    None
}
// (repeat_counter_ownership.rs:74-109): the node is the paired
#[verifier::external]
fn is_paired_repeat_check(
    parts: &SpecWorkflowParts,
    node: SpecNodeMeta,
    slot: u32,
    owner: u32,
) -> bool {
    if node.kind_disc != spec_node_kind_repeat_check() {
        return false;
    }
    if node.has_ctrl_shape != 1 || node.ctrl_state_a != slot {
        return false;
    }
    for candidate in parts.nodes_meta.iter() {
        if candidate.id != owner {
            continue;
        }
        if candidate.kind_disc != spec_node_kind_repeat_start()
            || candidate.has_start_shape != 1
        {
            return false;
        }
        return node.ctrl_done == candidate.start_done
            && candidate.start_body < node.id
            && node.id < candidate.start_done
            && node.ctrl_body == candidate.start_body;
    }
    false
}

// (repeat_counter_ownership.rs:111-137) for the node at table
#[verifier::external]
fn node_writes_slot(parts: &SpecWorkflowParts, index: usize, slot: u32) -> bool {
    let meta = match parts.nodes_meta.get(index) {
        Some(meta) => *meta,
        None => return false,
    };
    if meta.has_output == 1 && meta.out_slot == slot {
        return true;
    }
    if meta.has_error_slot == 1 && meta.error_slot == slot {
        return true;
    }
    match parts.written_slots.get(index) {
        Some(slots) => slots.contains(&slot),
        None => false,
    }
}

// (repeat_counter_ownership.rs:6-12), applied to the whole node
// repeat_counter_ownership.rs:14-35) claims one counter slot per
// (`validate_slot_ownership`, repeat_counter_ownership.rs:37-72)
// (`writes_slot`, repeat_counter_ownership.rs:111-137). Returns
#[verifier::external]
pub fn repeat_counter_ownership_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    let mut owners: Vec<(u32, u32)> = Vec::new();
    for meta in parts.nodes_meta.iter() {
        if meta.kind_disc != spec_node_kind_repeat_start() || meta.has_output != 1 {
            continue;
        }
        for (slot, _) in owners.iter() {
            if *slot == meta.out_slot {
                return Some(SpecWorkflowError::RepeatCounterForeignWrite);
            }
        }
        owners.push((meta.out_slot, meta.id));
    }
    for (slot, owner) in owners.iter() {
        for (index, meta) in parts.nodes_meta.iter().enumerate() {
            if meta.id == *owner {
                if meta.has_error_slot == 1 && meta.error_slot == *slot {
                    return Some(SpecWorkflowError::RepeatCounterForeignWrite);
                }
                continue;
            }
            if is_paired_repeat_check(parts, *meta, *slot, *owner) {
                if meta.has_error_slot == 1 && meta.error_slot == *slot {
                    return Some(SpecWorkflowError::RepeatCounterForeignWrite);
                }
                continue;
            }
            if node_writes_slot(parts, index, *slot) {
                return Some(SpecWorkflowError::RepeatCounterForeignWrite);
            }
        }
    }
    None
}
// (workflow/forward_edges.rs:176-185): a target step is strictly forward
#[verifier::external]
fn forward_target_error(target: u32, current: u32) -> Option<SpecWorkflowError> {
    if target > current {
        None
    } else {
        Some(SpecWorkflowError::BackwardEdge)
    }
}

// (workflow/forward_edges.rs:187-232): the `done` step of a loop start
#[verifier::external]
fn loop_span_end(parts: &SpecWorkflowParts, index: usize) -> Option<u32> {
    let meta = match parts.nodes_meta.get(index) {
        Some(meta) => meta,
        None => return None,
    };
    let targets = match parts.kind_targets.get(index) {
        Some(targets) => targets,
        None => return None,
    };
    if meta.kind_disc == spec_node_kind_foreach_start()
        || meta.kind_disc == spec_node_kind_collect_start()
        || meta.kind_disc == spec_node_kind_reduce_start()
        || meta.kind_disc == spec_node_kind_repeat_start()
    {
        targets.get(1).copied()
    } else if meta.kind_disc == spec_node_kind_together_start() {
        targets.last().copied()
    } else {
        None
    }
}

// (workflow/repeat_check_validate.rs:6-24, workflow/repeat_check_validate.rs:26-117) for a `RepeatCheck` node at
// (`nearest_active_owner`, workflow/repeat_check_validate.rs:6-24) must be a
#[verifier::external]
fn repeat_check_owner_error(
    parts: &SpecWorkflowParts,
    check_index: usize,
    back_target: u32,
) -> Option<SpecWorkflowError> {
    let check_meta = match parts.nodes_meta.get(check_index) {
        Some(meta) => *meta,
        None => return Some(SpecWorkflowError::BackwardEdge),
    };
    let mut owner_index: Option<usize> = None;
    let mut j = check_index;
    while j > 0 {
        j -= 1;
        let candidate = match parts.nodes_meta.get(j) {
            Some(meta) => *meta,
            None => continue,
        };
        let is_start = candidate.kind_disc == spec_node_kind_foreach_start()
            || candidate.kind_disc == spec_node_kind_collect_start()
            || candidate.kind_disc == spec_node_kind_reduce_start()
            || candidate.kind_disc == spec_node_kind_repeat_start()
            || candidate.kind_disc == spec_node_kind_together_start();
        if !is_start {
            continue;
        }
        match loop_span_end(parts, j) {
            Some(end) if end > check_meta.id => {
                owner_index = Some(j);
                break;
            }
            _ => continue,
        }
    }
    let owner_index = match owner_index {
        Some(owner_index) => owner_index,
        None => return Some(SpecWorkflowError::BackwardEdge),
    };
    let owner_meta = match parts.nodes_meta.get(owner_index) {
        Some(meta) => *meta,
        None => return Some(SpecWorkflowError::BackwardEdge),
    };
    if owner_meta.kind_disc != spec_node_kind_repeat_start() {
        return Some(SpecWorkflowError::BackwardEdge);
    }
    if owner_meta.has_start_shape != 1 {
        return Some(SpecWorkflowError::BackwardEdge);
    }
    if check_meta.has_ctrl_shape != 1 {
        return Some(SpecWorkflowError::BackwardEdge);
    }
    let owner_targets = match parts.kind_targets.get(owner_index) {
        Some(targets) => targets,
        None => return Some(SpecWorkflowError::BackwardEdge),
    };
    let owner_body = match owner_targets.get(0) {
        Some(body) => *body,
        None => return Some(SpecWorkflowError::BackwardEdge),
    };
    let owner_done = match owner_targets.get(1) {
        Some(done) => *done,
        None => return Some(SpecWorkflowError::BackwardEdge),
    };
    if owner_meta.start_state_a != check_meta.ctrl_state_a {
        return Some(SpecWorkflowError::BackwardEdge);
    }
    if owner_body != back_target {
        return Some(SpecWorkflowError::BackwardEdge);
    }
    if owner_done != check_meta.ctrl_done {
        return Some(SpecWorkflowError::BackwardEdge);
    }
    if owner_meta.id >= check_meta.id {
        return Some(SpecWorkflowError::BackwardEdge);
    }
    if owner_body >= check_meta.id {
        return Some(SpecWorkflowError::BackwardEdge);
    }
    if check_meta.id >= owner_done {
        return Some(SpecWorkflowError::BackwardEdge);
    }
    None
}

// `validate_kind_edges` (workflow/forward_edges.rs:40-108): the target
#[verifier::external]
fn kind_target_forward_error(
    parts: &SpecWorkflowParts,
    index: usize,
    current: u32,
    pos: usize,
) -> Option<SpecWorkflowError> {
    let targets = match parts.kind_targets.get(index) {
        Some(targets) => targets,
        None => return None,
    };
    match targets.get(pos) {
        Some(target) => forward_target_error(*target, current),
        None => None,
    }
}

// `validate_together_start_edges`, workflow/forward_edges.rs:110-123,
// workflow/forward_edges.rs:125-138, workflow/forward_edges.rs:154-164): branch targets in inventory order,
#[verifier::external]
fn kind_targets_forward_error(
    parts: &SpecWorkflowParts,
    index: usize,
    current: u32,
) -> Option<SpecWorkflowError> {
    let targets = match parts.kind_targets.get(index) {
        Some(targets) => targets,
        None => return None,
    };
    for target in targets.iter() {
        if let Some(err) = forward_target_error(*target, current) {
            return Some(err);
        }
    }
    None
}

// (workflow/forward_edges.rs:40-108) for one node: which
#[verifier::external]
fn kind_edges_error(
    parts: &SpecWorkflowParts,
    index: usize,
    meta: SpecNodeMeta,
) -> Option<SpecWorkflowError> {
    let current = meta.id;
    if meta.kind_disc == spec_node_kind_jump() {
        kind_target_forward_error(parts, index, current, 0)
    } else if meta.kind_disc == spec_node_kind_choose()
        || meta.kind_disc == spec_node_kind_choose_slot()
        || meta.kind_disc == spec_node_kind_together_start()
    {
        kind_targets_forward_error(parts, index, current)
    } else if meta.kind_disc == spec_node_kind_foreach_start()
        || meta.kind_disc == spec_node_kind_collect_start()
        || meta.kind_disc == spec_node_kind_reduce_start()
        || meta.kind_disc == spec_node_kind_repeat_start()
        || meta.kind_disc == spec_node_kind_together_branch()
    {
        match kind_target_forward_error(parts, index, current, 0) {
            Some(err) => Some(err),
            None => kind_target_forward_error(parts, index, current, 1),
        }
    } else if meta.kind_disc == spec_node_kind_foreach_next()
        || meta.kind_disc == spec_node_kind_collect_page()
        || meta.kind_disc == spec_node_kind_collect_next()
        || meta.kind_disc == spec_node_kind_reduce_next()
        || meta.kind_disc == spec_node_kind_repeat_attempt()
        || meta.kind_disc == spec_node_kind_retry_check()
        || meta.kind_disc == spec_node_kind_error_handler()
    {
        kind_target_forward_error(parts, index, current, 1)
    } else if meta.kind_disc == spec_node_kind_repeat_check() {
        kind_target_forward_error(parts, index, current, 0)
    } else {
        None
    }
}

// (workflow/forward_edges.rs:10-38): every node in table order must
#[verifier::external]
pub fn forward_edges_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    let mut spans: Vec<(u32, u32)> = Vec::new();
    for (index, meta) in parts.nodes_meta.iter().enumerate() {
        let current = meta.id;
        if meta.has_next == 1 {
            if meta.kind_disc == spec_node_kind_repeat_check() && meta.next_step <= current {
                if let Some(err) = repeat_check_owner_error(parts, index, meta.next_step) {
                    return Some(err);
                }
            } else if let Some(err) = forward_target_error(meta.next_step, current) {
                return Some(err);
            }
        }
        if meta.has_on_error == 1 {
            if let Some(err) = forward_target_error(meta.on_error_step, current) {
                return Some(err);
            }
        }
        if let Some(err) = kind_edges_error(parts, index, *meta) {
            return Some(err);
        }
        if let Some(end) = loop_span_end(parts, index) {
            loop {
                let done = match spans.last() {
                    Some((_, done)) => *done,
                    None => break,
                };
                if done <= current {
                    spans.pop();
                } else {
                    break;
                }
            }
            if let Some((_, outer_done)) = spans.last() {
                if end > *outer_done {
                    return Some(SpecWorkflowError::ImproperLoopNesting);
                }
            }
            spans.push((current, end));
        }
    }
    None
}

// (workflow/traversal.rs:9-78): breadth-first walk from the entry
// workflow/traversal.rs:80-156). Returns the first unreachable node
#[verifier::external]
pub fn reachability_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    let node_count = parts.nodes_len;
    if parts.nodes_meta.is_empty() {
        return None;
    }
    let entry = parts.entry;
    if entry >= node_count {
        return None;
    }
    let mut visited: Vec<bool> = vec![false; node_count as usize];
    let mut queue: Vec<u32> = Vec::new();
    let Some(entry_flag) = visited.get_mut(entry as usize) else {
        return None;
    };
    *entry_flag = true;
    queue.push(entry);
    let mut head = 0usize;
    while head < queue.len() {
        let current = match queue.get(head) {
            Some(&v) => v,
            None => break,
        };
        head = match head.checked_add(1) {
            Some(v) => v,
            None => break,
        };
        let meta = match parts.nodes_meta.get(current as usize) {
            Some(meta) => meta,
            None => break,
        };
        let mut targets: Vec<u32> = Vec::new();
        if meta.has_next == 1 {
            targets.push(meta.next_step);
        }
        if meta.has_on_error == 1 {
            targets.push(meta.on_error_step);
        }
        if let Some(kind_targets) = parts.kind_targets.get(current as usize) {
            for target in kind_targets {
                targets.push(*target);
            }
        }
        for target in targets {
            if target < node_count {
                let Some(flag) = visited.get_mut(target as usize) else {
                    continue;
                };
                if !*flag {
                    *flag = true;
                    queue.push(target);
                }
            }
        }
    }
    for was_visited in visited.iter() {
        if !was_visited {
            return Some(SpecWorkflowError::UnreachableNode);
        }
    }
    None
}

// (engine/validate/nested_together.rs:100-124): follows the routing `next`
#[verifier::external]
fn walk_contains_together_start(
    parts: &SpecWorkflowParts,
    together_starts: &[u32],
    start_idx: u32,
    stop_idx: u32,
    outer: u32,
) -> bool {
    let mut visited: Vec<bool> = vec![false; parts.nodes_len as usize];
    let mut stack: Vec<u32> = vec![start_idx];
    while let Some(idx) = stack.pop() {
        if idx >= parts.nodes_len || idx == stop_idx {
            continue;
        }
        let Some(flag) = visited.get_mut(idx as usize) else {
            continue;
        };
        if *flag {
            continue;
        }
        *flag = true;
        let meta = match parts.nodes_meta.get(idx as usize) {
            Some(meta) => meta,
            None => continue,
        };
        if meta.id != outer && together_starts.contains(&meta.id) {
            return true;
        }
        if meta.has_next == 1 {
            stack.push(meta.next_step);
        }
    }
    false
}

// (engine/validate/nested_together.rs:4-19): a `TogetherStart` whose branch
#[verifier::external]
pub fn nested_together_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    let node_count = parts.nodes_len;
    let mut together_starts: Vec<u32> = Vec::new();
    for meta in &parts.nodes_meta {
        if meta.kind_disc == spec_node_kind_together_start() {
            together_starts.push(meta.id);
        }
    }
    if together_starts.len() < 2 {
        return None;
    }
    for (index, meta) in parts.nodes_meta.iter().enumerate() {
        if meta.kind_disc != spec_node_kind_together_start() {
            continue;
        }
        let outer = meta.id;
        let targets = match parts.kind_targets.get(index) {
            Some(targets) => targets,
            None => continue,
        };
        if targets.is_empty() {
            continue;
        }
        let join = match targets.last() {
            Some(join) => *join,
            None => continue,
        };
        for branch_entry in &targets[..targets.len() - 1] {
            let entry_idx = *branch_entry;
            if entry_idx >= node_count {
                continue;
            }
            if join >= node_count {
                continue;
            }
            if walk_contains_together_start(parts, &together_starts, entry_idx, join, outer) {
                return Some(SpecWorkflowError::NestedTogether);
            }
        }
    }
    None
}
// at `crates/vb_core/src/workflow/compiled.rs:44-46`. The production
//      (workflow/validate.rs:19-40).
//      (loop_regions.rs:71-84). The projection models all four
//      (loop_regions.rs:86-91). The map derives only
//      (workflow/validate.rs:107-113).
//      duplicates, and ordering (workflow/validate.rs:42-77).
//     (repeat_counter_ownership.rs:6-12),
#[verifier::external]
pub fn try_from_parts_pure(parts: &SpecWorkflowParts) -> SpecValidationResult {
    if parts.nodes_meta.len() == 0 {
        return SpecValidationResult::Err(SpecWorkflowError::EmptyNodes);
    }
    let node_count = parts.nodes_len;
    // 1a. resource contract bounds (workflow/resource_limits.rs:114-120).
    // (workflow/resource_limits.rs:23-112): steps (workflow/resource_limits.rs:23-112,
    // MAX_STEPS_PER_WORKFLOW 65535), slots (workflow/resource_limits.rs:23-112,
    // MAX_SLOTS_PER_WORKFLOW 65535), constants (workflow/resource_limits.rs:23-112,
    // MAX_CONSTANTS 65535), accessors (workflow/resource_limits.rs:23-112,
    // MAX_ACCESSORS 8192), expressions (workflow/resource_limits.rs:23-112, MAX_EXPRESSIONS
    // 4096), expr_stack, step_budget (workflow/resource_limits.rs:23-112, MAX_STEP_BUDGET
    // 10000), transitions (workflow/resource_limits.rs:23-112, MAX_STEP_BUDGET 10000),
    // input (workflow/resource_limits.rs:23-112, MAX_INPUT_BYTES 16777216),
    // output (workflow/resource_limits.rs:23-112, MAX_OUTPUT_BYTES 16777216), blob
    // (workflow/resource_limits.rs:23-112, MAX_BLOB_BYTES 67108864), ipc (workflow/resource_limits.rs:23-112,
    // MAX_IPC_PAYLOAD_BYTES 16777216), retry (workflow/resource_limits.rs:23-112,
    // MAX_RETRY_ATTEMPTS 10), fanout (workflow/resource_limits.rs:23-112, MAX_FANOUT 256),
    // collect (workflow/resource_limits.rs:23-112, MAX_COLLECT_ITEMS 1048576), queue
    // (workflow/resource_limits.rs:23-112, MAX_QUEUE_DEPTH 1048576), journal (workflow/resource_limits.rs:23-112,
    // `validate_transitions_nonzero` (workflow/resource_limits.rs:127-129).
    let contract = parts.resource_contract;
    if contract.max_steps > 65535 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if parts.nodes_len > contract.max_steps {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded);
    }
    if contract.max_slots > 65535 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if contract.max_constants > 65535 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if contract.max_accessors > 8192 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if contract.max_expressions > 4096 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if parts.slot_count > contract.max_slots {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded);
    }
    if parts.constants_len > contract.max_constants {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded);
    }
    if parts.accessors_len > contract.max_accessors {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded);
    }
    if parts.expressions_len > contract.max_expressions {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded);
    }
    if contract.max_expr_stack > 64 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if contract.max_step_budget_per_tick > 10000 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if contract.max_transitions_per_tick > 10000 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if contract.max_input_bytes > 16777216 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if contract.max_output_bytes > 16777216 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if contract.max_blob_bytes > 67108864 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if contract.max_ipc_payload_bytes > 16777216 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if contract.max_retry_attempts > 10 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if contract.max_fanout > 256 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if contract.max_collect_items > 1048576 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if contract.max_queue_depth > 1048576 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    if contract.max_journal_batch_bytes > 16777216 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge);
    }
    for expression in &parts.expressions {
        if expression.max_stack > contract.max_expr_stack {
            return SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded);
        }
    }
    if contract.max_transitions_per_tick == 0 {
        return SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded);
    }
    // 1b. entry bounds (workflow/validate.rs:141-143, workflow/validate.rs:19-40).
    if parts.entry >= node_count {
        return SpecValidationResult::Err(SpecWorkflowError::EntryOutOfBounds);
    }
    // 1c. validate_expressions (workflow/validate_refs.rs:71-80).
    // (workflow/expr_program.rs:20-29) then
    // `validate_expression_accessors` (workflow/validate_refs.rs:82-92);
    // workflow/expr_program.rs:79-87, stack simulation at workflow/expr_program.rs:66-77 with
    // effects at workflow/expr_program.rs:125-138, final depth at workflow/expr_program.rs:109-117, max_stack
    // mismatch at 974-983, accessor bounds at workflow/validate_refs.rs:104-117).
    for expression in &parts.expressions {
        if let Some(err) = expr_error(expression, parts.accessors_len) {
            return SpecValidationResult::Err(err);
        }
    }
    // 1d. validate_accessors (workflow/validate_refs.rs:94-102) — root
    for accessor in &parts.accessors {
        if accessor.root >= parts.slot_count {
            return SpecValidationResult::Err(SpecWorkflowError::SlotOutOfBounds);
        }
    }
    let empty_refs: Vec<SpecKindRef> = Vec::new();
    for (index, meta) in parts.nodes_meta.iter().enumerate() {
        // validate_node_id (workflow/validate.rs:126-139), before
        // validate_node for this node (workflow/validate.rs:145-164).
        if let Some(err) = node_id_error(*meta, index) {
            return SpecValidationResult::Err(err);
        }
        let kind_refs = match parts.kind_refs.get(index) {
            Some(refs) => refs,
            None => &empty_refs,
        };
        let per_node_err = validate_node_pure(
            *meta,
            kind_refs,
            parts.slot_count,
            node_count,
            parts.expressions_len,
            parts.accessors_len,
            parts.constants_len,
            parts.symbols_count,
        );
        if let Some(err) = per_node_err {
            return SpecValidationResult::Err(err);
        }
    }
    // 1f. validate_accessor_paths (workflow/validate_refs.rs:119-149) —
    // (crates/vb_core/src/limits.rs:27), then per-segment Field symbol bounds and
    for accessor in &parts.accessors {
        if let Some(err) = accessor_path_error(accessor, parts.symbols_count) {
            return SpecValidationResult::Err(err);
        }
    }
    // (workflow/validate_refs.rs:151-161) — per-symbol detail modelled from
    if let Some(err) = constants_symbols_error(parts) {
        return SpecValidationResult::Err(err);
    }
    if let Some(err) = build_object_symbols_error(parts) {
        return SpecValidationResult::Err(err);
    }
    // 1h. validate_reachability (workflow/traversal.rs:9-78) —
    if let Some(err) = reachability_error(parts) {
        return SpecValidationResult::Err(err);
    }
    // validate_forward_edges (workflow/forward_edges.rs:10-38) —
    if let Some(err) = forward_edges_error(parts) {
        return SpecValidationResult::Err(err);
    }
    // (repeat_counter_ownership.rs:6-12). Production runs this
    if let Some(err) = repeat_counter_ownership_error(parts) {
        return SpecValidationResult::Err(err);
    }
    // validate_no_nested_together (engine/validate/nested_together.rs:4-19) —
    if let Some(err) = nested_together_error(parts) {
        return SpecValidationResult::Err(err);
    }
    // Production calls loop_regions::validate (loop_regions.rs:71-84)
    // `unique_owner`, crates/vb_core/src/workflow/loop_regions/pairing.rs:8-50), region relations
    // (`validate_region_relations`, crates/vb_core/src/workflow/loop_regions/pairing.rs:52-71), then edge
    // crates/vb_core/src/workflow/loop_regions/edges.rs:14-39). The projection models each step here, in
    if let Some(err) = loop_pairing_error(parts) {
        return SpecValidationResult::Err(err);
    }
    if let Some(err) = loop_region_relations_error(parts) {
        return SpecValidationResult::Err(err);
    }
    if let Some(err) = loop_region_edges_error(parts) {
        return SpecValidationResult::Err(err);
    }
    // Production derives nested_activation_map (loop_regions.rs:86-91)
    // Production calls WholeWorkflowBudget::compute (budget/compute.rs:54-59)
    // then BoundednessPolicy::DEFAULT.validate (budget/validate.rs:59-117);
    // validate_budget_result (workflow/validate.rs:115-124) collapses
    if let Some(err) = budget_error(parts.computed_budget) {
        return SpecValidationResult::Err(err);
    }
    // Production calls validate_input_slots(&parts)? (crates/vb_core/src/workflow/compiled.rs:44-46,
    // body at workflow/validate.rs:42-77). The projection checks: all
    // then the per-slot validate_input_constraint (workflow/validate.rs:79-105) from the
    let mut prev_slot: Option<u32> = None;
    for (index, current) in parts.input_slots.iter().enumerate() {
        if *current >= parts.slot_count {
            return SpecValidationResult::Err(SpecWorkflowError::InputSlotOutOfBounds);
        }
        if let Some(prev) = prev_slot {
            if *current == prev {
                return SpecValidationResult::Err(SpecWorkflowError::DuplicateInputSlot);
            }
            if *current < prev {
                return SpecValidationResult::Err(SpecWorkflowError::NonCanonicalInputSlotOrder);
            }
        }
        if let Some(constraint) = parts.input_constraints.get(index) {
            if let Some(err) = input_constraint_error(*constraint) {
                return SpecValidationResult::Err(err);
            }
        }
        prev_slot = Some(*current);
    }
    SpecValidationResult::Ok
}

// (`crates/vb_core/src/workflow/node.rs:8-14`) so a field drift
#[verifier::external]
fn compiled_node_shape_drift_check() {
    let node_step = production_try_from_parts::StepIdx::new(0);
    let node_slot = production_try_from_parts::SlotIdx::new(0);
    let _node = production_try_from_parts::CompiledNode {
        retry: None,
        id: node_step,
        output: production_try_from_parts::NodeOutput::Slot(node_slot),
        routing: production_try_from_parts::NodeRouting {
            next: production_try_from_parts::NodeContinuation::Step(node_step),
            error: production_try_from_parts::ErrorRouting::Handler {
                handler: node_step,
                error_slot: Some(node_slot),
            },
        },
        kind: production_try_from_parts::CompiledNodeKind::Finish { result: node_slot },
    };
    let _node = production_try_from_parts::CompiledNode {
        retry: None,
        id: node_step,
        output: production_try_from_parts::NodeOutput::Discard,
        routing: production_try_from_parts::NodeRouting {
            next: production_try_from_parts::NodeContinuation::End,
            error: production_try_from_parts::ErrorRouting::None,
        },
        kind: production_try_from_parts::CompiledNodeKind::Finish { result: node_slot },
    };
}
