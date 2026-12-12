#![forbid(unsafe_code)]
#![allow(dead_code)]
#[verifier::external]
#[path = "production_inner/try_from_parts_production.rs"]
pub mod production_try_from_parts;
use vstd::prelude::*;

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
#[derive(Clone)]
pub struct SpecNode {
    pub id: u32,
    pub has_output: u8,
    pub has_next: u8,
    pub has_on_error: u8,
    pub has_error_slot: u8,
    pub kind: SpecNodeKind,
}
#[derive(Clone, Copy)]
pub enum SpecExprOp {
    Push,
    LoadAccessor(u32),
    Unary,
    AppendIf,
    Binary,
}
#[derive(Clone)]
pub struct SpecExprProgram {
    pub max_stack: u32,
    pub ops: Vec<SpecExprOp>,
}
#[derive(Clone, Copy)]
pub enum SpecPathSegment {
    Field(u32),
    Index(u32),
}
#[derive(Clone)]
pub struct SpecAccessor {
    pub root: u32,
    pub path: Vec<SpecPathSegment>,
}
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
#[derive(Clone, Copy)]
pub enum SpecKindRef {
    Slot(u32),
    Step(u32),
    Const(u32),
    Expr(u32),
    Count(u32, u32),
    NonZero(u32),
}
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
#[derive(Clone)]
pub struct SpecWorkflowParts {
    pub nodes_len: u32,
    pub entry: u32,
    pub slot_count: u32,
    pub symbols_count: u32,
    pub expressions_len: u32,
    pub accessors_len: u32,
    pub constants_len: u32,
    pub nodes_meta: Vec<SpecNodeMeta>,
    pub expressions: Vec<SpecExprProgram>,
    pub accessors: Vec<SpecAccessor>,
    pub resource_contract: SpecResourceContract,
    pub input_slots: Vec<u32>,
    pub input_constraints: Vec<SpecInputConstraint>,
    pub kind_targets: Vec<Vec<u32>>,
    pub written_slots: Vec<Vec<u32>>,
    pub kind_refs: Vec<Vec<SpecKindRef>>,
    pub constants_symbols: Vec<u32>,
    pub build_object_field_symbols: Vec<Vec<u32>>,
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
    pub has_ctrl_shape: u8,
    pub ctrl_body: u32,
    pub ctrl_done: u32,
    pub ctrl_state_a: u32,
    pub ctrl_state_b: u32,
    pub has_start_shape: u8,
    pub start_body: u32,
    pub start_done: u32,
    pub start_state_a: u32,
    pub start_state_b: u32,
    pub has_branch_targets: u8,
    pub branch_body: u32,
    pub branch_done: u32,
}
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
pub const fn spec_loop_edge_origin_next() -> u32 { 0 }
pub const fn spec_loop_edge_origin_error() -> u32 { 1 }
pub const fn spec_loop_edge_origin_kind() -> u32 { 2 }
#[derive(Clone, Copy)]
pub struct SpecLoopRegion {
    pub start: u32,
    pub body: u32,
    pub control: u32,
    pub done: u32,
}
pub const fn region_contains(region: SpecLoopRegion, step: u32) -> bool {
    region.body <= step && step <= region.control
}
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

#[verifier::external]
pub fn node_id_error(meta: SpecNodeMeta, index: usize) -> Option<SpecWorkflowError> {
    if meta.id as usize == index {
        None
    } else {
        Some(SpecWorkflowError::NodeIdMismatch)
    }
}

fn expr_stack_effect(op: SpecExprOp) -> (u32, u32) {
    match op {
        SpecExprOp::Push => (0, 1),
        SpecExprOp::LoadAccessor(_) => (0, 1),
        SpecExprOp::Unary => (1, 1),
        SpecExprOp::AppendIf => (3, 1),
        SpecExprOp::Binary => (2, 1),
    }
}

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

#[verifier::external]
pub fn constants_symbols_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    for symbol in &parts.constants_symbols {
        if *symbol >= parts.symbols_count {
            return Some(SpecWorkflowError::SymbolOutOfBounds);
        }
    }
    None
}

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
    branch_target_alias_error(meta)
}
pub const fn loop_shape_matches(control: SpecNodeMeta, start: SpecNodeMeta) -> bool {
    control.ctrl_body == start.start_body
        && control.ctrl_done == start.start_done
        && control.ctrl_state_a == start.start_state_a
        && control.ctrl_state_b == start.start_state_b
}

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

#[verifier::external]
fn region_for_control(regions: &[SpecLoopRegion], control: u32) -> Option<SpecLoopRegion> {
    for region in regions.iter() {
        if region.control == control {
            return Some(*region);
        }
    }
    None
}

#[verifier::external]
fn is_finish_step(parts: &SpecWorkflowParts, step: u32) -> bool {
    for meta in parts.nodes_meta.iter() {
        if meta.id == step && meta.kind_disc == spec_node_kind_finish() {
            return true;
        }
    }
    false
}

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
#[verifier::external]
fn forward_target_error(target: u32, current: u32) -> Option<SpecWorkflowError> {
    if target > current {
        None
    } else {
        Some(SpecWorkflowError::BackwardEdge)
    }
}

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
#[verifier::external]
pub fn try_from_parts_pure(parts: &SpecWorkflowParts) -> SpecValidationResult {
    if parts.nodes_meta.len() == 0 {
        return SpecValidationResult::Err(SpecWorkflowError::EmptyNodes);
    }
    let node_count = parts.nodes_len;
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
    if parts.entry >= node_count {
        return SpecValidationResult::Err(SpecWorkflowError::EntryOutOfBounds);
    }
    for expression in &parts.expressions {
        if let Some(err) = expr_error(expression, parts.accessors_len) {
            return SpecValidationResult::Err(err);
        }
    }
    for accessor in &parts.accessors {
        if accessor.root >= parts.slot_count {
            return SpecValidationResult::Err(SpecWorkflowError::SlotOutOfBounds);
        }
    }
    let empty_refs: Vec<SpecKindRef> = Vec::new();
    for (index, meta) in parts.nodes_meta.iter().enumerate() {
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
    for accessor in &parts.accessors {
        if let Some(err) = accessor_path_error(accessor, parts.symbols_count) {
            return SpecValidationResult::Err(err);
        }
    }
    if let Some(err) = constants_symbols_error(parts) {
        return SpecValidationResult::Err(err);
    }
    if let Some(err) = build_object_symbols_error(parts) {
        return SpecValidationResult::Err(err);
    }
    if let Some(err) = reachability_error(parts) {
        return SpecValidationResult::Err(err);
    }
    if let Some(err) = forward_edges_error(parts) {
        return SpecValidationResult::Err(err);
    }
    if let Some(err) = repeat_counter_ownership_error(parts) {
        return SpecValidationResult::Err(err);
    }
    if let Some(err) = nested_together_error(parts) {
        return SpecValidationResult::Err(err);
    }
    if let Some(err) = loop_pairing_error(parts) {
        return SpecValidationResult::Err(err);
    }
    if let Some(err) = loop_region_relations_error(parts) {
        return SpecValidationResult::Err(err);
    }
    if let Some(err) = loop_region_edges_error(parts) {
        return SpecValidationResult::Err(err);
    }
    if let Some(err) = budget_error(parts.computed_budget) {
        return SpecValidationResult::Err(err);
    }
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
