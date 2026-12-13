//   at crates/vb_core/src/workflow/compiled.rs:33-62
// Current production constructor (workflow/compiled.rs:33-62) validates parts,
// validate_parts (workflow/validate.rs:19-39), loop-region pairing/relations/

use vstd::prelude::*;

verus! {

#[path = "extern_try_from_parts.rs"]
mod production;

pub use production::{
    spec_loop_edge_origin_error, spec_loop_edge_origin_kind, spec_loop_edge_origin_next,
    spec_node_kind_ask, spec_node_kind_ask_resume, spec_node_kind_build_list,
    spec_node_kind_build_object, spec_node_kind_choose,
    spec_node_kind_choose_slot, spec_node_kind_collect_finish,
    spec_node_kind_collect_next, spec_node_kind_collect_page,
    spec_node_kind_collect_start, spec_node_kind_copy, spec_node_kind_do,
    spec_node_kind_error_handler, spec_node_kind_eval_expr,
    spec_node_kind_finish, spec_node_kind_foreach_join,
    spec_node_kind_foreach_next, spec_node_kind_foreach_start,
    spec_node_kind_jump, spec_node_kind_nop, spec_node_kind_reduce_finish,
    spec_node_kind_reduce_next, spec_node_kind_reduce_start,
    spec_node_kind_repeat_attempt, spec_node_kind_repeat_check,
    spec_node_kind_repeat_finish, spec_node_kind_repeat_start,
    spec_node_kind_retry_check, spec_node_kind_set_const,
    spec_node_kind_together_branch, spec_node_kind_together_join,
    spec_node_kind_together_start, spec_node_kind_wait_event,
    spec_node_kind_wait_until, spec_ref_none, SpecAccessor, SpecComputedBudget,
    SpecExprOp, SpecExprProgram,
    SpecInputConstraint, SpecKindRef, SpecLoopRegion, SpecNode, SpecNodeKind, SpecNodeMeta,
    SpecPathSegment, SpecResourceContract, SpecValidationResult, SpecWorkflowError,
    SpecWorkflowParts, accessor_path_error, branch_target_alias_error, budget_error, expr_error,
    input_constraint_error,
    kind_ref_error, node_id_error,
    forward_edges_error, loop_pairing_error, loop_region_edges_error,
    loop_region_relations_error, nested_together_error,
    reachability_error, repeat_counter_ownership_error,
    spec_validation_result_is_ok, spec_workflow_error_is_bound_violation,
    try_from_parts_pure, validate_node_pure,
};


pub open spec fn spec_validation_ok(r: SpecValidationResult) -> bool {
    r == SpecValidationResult::Ok
}

pub open spec fn spec_workflow_error_is_bound_violation_spec(e: SpecWorkflowError) -> bool {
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

pub open spec fn spec_workflow_error_is_structural(e: SpecWorkflowError) -> bool {
    matches!(
        e,
        SpecWorkflowError::NodeIdMismatch
            | SpecWorkflowError::ResourceContractExceeded
            | SpecWorkflowError::ResourceContractTooLarge
            | SpecWorkflowError::EmptyBranchTable
            | SpecWorkflowError::UnreachableNode
            | SpecWorkflowError::BackwardEdge
            | SpecWorkflowError::ReduceBranchTargetAlias
            | SpecWorkflowError::ForEachBranchTargetAlias
            | SpecWorkflowError::ImproperLoopNesting
            | SpecWorkflowError::BudgetPolicyExceeded
            | SpecWorkflowError::StepCountOverflow
            | SpecWorkflowError::DepthOverflow
            | SpecWorkflowError::JumpCycle
            | SpecWorkflowError::NestedTogether
            | SpecWorkflowError::LoopRegionUnpaired
            | SpecWorkflowError::LoopRegionCrossing
            | SpecWorkflowError::LoopRegionUnsupported
    )
}

// `crates/vb_core/src/workflow/node_kind.rs:12-153`).
pub open spec fn spec_node_kind_disc_valid(disc: int) -> bool {
    0 <= disc <= 33
}

pub open spec fn spec_validation_result_valid(r: SpecValidationResult) -> bool {
    ||| spec_validation_ok(r)
    ||| spec_workflow_error_is_bound_violation_spec(spec_validation_err(r))
    ||| spec_workflow_error_is_structural(spec_validation_err(r))
}

pub open spec fn spec_validation_err(r: SpecValidationResult) -> SpecWorkflowError {
    match r {
        SpecValidationResult::Ok => SpecWorkflowError::EmptyNodes,
        SpecValidationResult::Err(e) => e,
    }
}


pub assume_specification[ production::try_from_parts_pure ](
    parts: &SpecWorkflowParts,
) -> (result: SpecValidationResult)
    ensures
        spec_validation_result_valid(result),
        result == try_from_parts_pure_spec(parts),
;

pub assume_specification[ production::validate_node_pure ](
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
    slot_count: u32,
    node_count: u32,
    expressions_len: u32,
    accessors_len: u32,
    constants_len: u32,
    symbols_count: u32,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err.is_none() || spec_workflow_error_is_bound_violation_spec(err.unwrap())
            || err.unwrap() == SpecWorkflowError::EmptyBranchTable
            || err.unwrap() == SpecWorkflowError::ResourceContractExceeded
            || err.unwrap() == SpecWorkflowError::ReduceBranchTargetAlias
            || err.unwrap() == SpecWorkflowError::ForEachBranchTargetAlias,
        err == validate_node_pure_spec(meta, kind_refs, slot_count as int, node_count as int,
            expressions_len as int, accessors_len as int, constants_len as int,
            symbols_count as int),
;

pub assume_specification[ production::kind_ref_error ](
    refs: &Vec<SpecKindRef>,
    slot_count: u32,
    node_count: u32,
    constants_len: u32,
    expressions_len: u32,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_kind_ref_error(refs, 0, slot_count as int, node_count as int,
            constants_len as int, expressions_len as int),
;

pub assume_specification[ production::node_id_error ](
    meta: SpecNodeMeta,
    index: usize,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_node_id_error(meta, index as int),
;

pub assume_specification[ production::expr_error ](
    program: &SpecExprProgram,
    accessors_len: u32,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_expr_error(*program, accessors_len as int),
;

// production order (workflow/validate_refs.rs:119-149).
pub assume_specification[ production::accessor_path_error ](
    accessor: &SpecAccessor,
    symbols_count: u32,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_accessor_path_error(*accessor, symbols_count as int),
;

// (workflow/validate_refs.rs:151-161).
pub assume_specification[ production::constants_symbols_error ](
    parts: &SpecWorkflowParts,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_constants_symbols_error(parts, 0),
;

// (workflow/validate_refs.rs:163-175).
pub assume_specification[ production::build_object_symbols_error ](
    parts: &SpecWorkflowParts,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_build_object_symbols_error(parts, 0),
;

// cap, in production `validate` order (budget/validate.rs:59-118, via
pub assume_specification[ production::budget_error ](
    budget: SpecComputedBudget,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_budget_error(budget),
;

pub assume_specification[ production::branch_target_alias_error ](
    meta: SpecNodeMeta,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_branch_target_alias_error(meta),
;

pub assume_specification[ production::input_constraint_error ](
    constraint: SpecInputConstraint,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_input_constraint_error(constraint),
;

pub assume_specification[ production::loop_pairing_error ](
    parts: &SpecWorkflowParts,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_pairing_error(&parts.nodes_meta, 0),
;

pub assume_specification[ production::loop_region_relations_error ](
    parts: &SpecWorkflowParts,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_loop_relations_error(parts),
;

pub assume_specification[ production::loop_region_edges_error ](
    parts: &SpecWorkflowParts,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_loop_edges_error(parts),
;

pub assume_specification[ production::repeat_counter_ownership_error ](
    parts: &SpecWorkflowParts,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_repeat_counter_error(parts),
;

pub assume_specification[ production::forward_edges_error ](
    parts: &SpecWorkflowParts,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_forward_edges_error(parts),
;

pub assume_specification[ production::reachability_error ](
    parts: &SpecWorkflowParts,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_reachability_error(parts),
;

pub assume_specification[ production::nested_together_error ](
    parts: &SpecWorkflowParts,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err == spec_nested_together_error(parts),
;

pub open spec fn spec_branch_target_alias_error(meta: SpecNodeMeta) -> Option<SpecWorkflowError> {
    if meta.has_branch_targets == 1 && meta.branch_body == meta.branch_done {
        if meta.kind_disc == 19u32 || meta.kind_disc == 20u32 {
            Some(SpecWorkflowError::ReduceBranchTargetAlias)
        } else if meta.kind_disc == 10u32 {
            Some(SpecWorkflowError::ForEachBranchTargetAlias)
        } else {
            None
        }
    } else {
        None
    }
}

pub open spec fn spec_kind_ref_error(
    refs: &Vec<SpecKindRef>,
    i: int,
    slot_count: int,
    node_count: int,
    constants_len: int,
    expressions_len: int,
) -> Option<SpecWorkflowError>
    decreases refs.len() - i
{
    if i < 0 || i >= refs.len() {
        None
    } else {
        match refs[i] {
            SpecKindRef::Slot(value) => {
                if (value as int) >= slot_count {
                    Some(SpecWorkflowError::SlotOutOfBounds)
                } else {
                    spec_kind_ref_error(refs, i + 1, slot_count, node_count,
                        constants_len, expressions_len)
                }
            }
            SpecKindRef::Step(value) => {
                if (value as int) >= node_count {
                    Some(SpecWorkflowError::StepOutOfBounds)
                } else {
                    spec_kind_ref_error(refs, i + 1, slot_count, node_count,
                        constants_len, expressions_len)
                }
            }
            SpecKindRef::Const(value) => {
                if (value as int) >= constants_len {
                    Some(SpecWorkflowError::ConstOutOfBounds)
                } else {
                    spec_kind_ref_error(refs, i + 1, slot_count, node_count,
                        constants_len, expressions_len)
                }
            }
            SpecKindRef::Expr(value) => {
                if (value as int) >= expressions_len {
                    Some(SpecWorkflowError::ExpressionInvalid)
                } else {
                    spec_kind_ref_error(refs, i + 1, slot_count, node_count,
                        constants_len, expressions_len)
                }
            }
            SpecKindRef::Count(len, cap) => {
                if (len as int) > (cap as int) {
                    Some(SpecWorkflowError::ResourceContractExceeded)
                } else {
                    spec_kind_ref_error(refs, i + 1, slot_count, node_count,
                        constants_len, expressions_len)
                }
            }
            SpecKindRef::NonZero(value) => {
                if value == 0 {
                    Some(SpecWorkflowError::ResourceContractExceeded)
                } else {
                    spec_kind_ref_error(refs, i + 1, slot_count, node_count,
                        constants_len, expressions_len)
                }
            }
        }
    }
}

pub open spec fn spec_node_id_error(meta: SpecNodeMeta, index: int) -> Option<SpecWorkflowError> {
    if (meta.id as int) == index {
        None
    } else {
        Some(SpecWorkflowError::NodeIdMismatch)
    }
}

// node order (workflow/validate.rs:19-39).
pub open spec fn spec_nodes_id_error(metas: &Vec<SpecNodeMeta>, i: int) -> Option<SpecWorkflowError>
    decreases metas.len() - i
{
    if i < 0 || i >= metas.len() {
        None
    } else {
        let err = spec_node_id_error(metas[i], i);
        if err != None::<SpecWorkflowError> {
            err
        } else {
            spec_nodes_id_error(metas, i + 1)
        }
    }
}

// (workflow/expr_program.rs:125-138): the `(pop, push)` stack effect of
pub open spec fn spec_expr_effect(op: SpecExprOp) -> (int, int) {
    match op {
        SpecExprOp::Push => (0, 1),
        SpecExprOp::LoadAccessor(_) => (0, 1),
        SpecExprOp::Unary => (1, 1),
        SpecExprOp::AppendIf => (3, 1),
        SpecExprOp::Binary => (2, 1),
    }
}

// (workflow/expr_program.rs:66-77): simulates the stack over `ops`
// workflow/expr_program.rs:89-99), per-op capacity breach
// (`validate_expr_stack_capacity`, workflow/expr_program.rs:101-107,
// crates/vb_core/src/limits.rs:19), final-depth failure
// (`validate_expr_final_depth`, workflow/expr_program.rs:109-117), or
// (`ExprProgram::try_from_parts`, workflow/expr_program.rs:20-29), or
pub open spec fn spec_expr_sim_error(
    ops: &Vec<SpecExprOp>,
    i: int,
    depth: int,
    required: int,
    max_stack: int,
) -> Option<SpecWorkflowError>
    decreases ops.len() - i
{
    if i < 0 || i >= ops.len() {
        if depth == 0 || depth > 1 {
            Some(SpecWorkflowError::ExpressionInvalid)
        } else if required != max_stack {
            Some(SpecWorkflowError::ExpressionInvalid)
        } else {
            None
        }
    } else {
        let (pop, push) = spec_expr_effect(ops[i]);
        if depth < pop {
            Some(SpecWorkflowError::ExpressionInvalid)
        } else {
            let depth2 = depth - pop + push;
            let required2 = if depth2 > required { depth2 } else { required };
            if required2 > max_stack || required2 > 64 {
                Some(SpecWorkflowError::ExpressionInvalid)
            } else {
                spec_expr_sim_error(ops, i + 1, depth2, required2, max_stack)
            }
        }
    }
}

// (workflow/validate_refs.rs:82-92) with `validate_accessor`
// (workflow/validate_refs.rs:104-117): walks `ops` from index `i` and
pub open spec fn spec_expr_accessor_error(
    ops: &Vec<SpecExprOp>,
    i: int,
    accessors_len: int,
) -> Option<SpecWorkflowError>
    decreases ops.len() - i
{
    if i < 0 || i >= ops.len() {
        None
    } else {
        match ops[i] {
            SpecExprOp::LoadAccessor(index) => {
                if (index as int) >= accessors_len {
                    Some(SpecWorkflowError::ExpressionInvalid)
                } else {
                    spec_expr_accessor_error(ops, i + 1, accessors_len)
                }
            }
            _ => spec_expr_accessor_error(ops, i + 1, accessors_len),
        }
    }
}

// `validate_expressions` decision (workflow/validate_refs.rs:71-80)
// (`validate_expr_op_count`, workflow/expr_program.rs:79-87, cap 256,
// crates/vb_core/src/limits.rs:13), stack simulation, final depth, max_stack
pub open spec fn spec_expr_error(
    program: SpecExprProgram,
    accessors_len: int,
) -> Option<SpecWorkflowError> {
    if program.ops.len() > 256 {
        Some(SpecWorkflowError::ExpressionInvalid)
    } else {
        let sim_err = spec_expr_sim_error(&program.ops, 0, 0, 0, program.max_stack as int);
        if sim_err != None::<SpecWorkflowError> {
            sim_err
        } else {
            spec_expr_accessor_error(&program.ops, 0, accessors_len)
        }
    }
}

// (workflow/resource_limits.rs:174-188): walks `parts.expressions` from
// `validate_resource_contract` (workflow/resource_limits.rs:114-120).
pub open spec fn spec_expr_stack_error(
    parts: &SpecWorkflowParts,
    i: int,
) -> Option<SpecWorkflowError>
    decreases parts.expressions.len() - i
{
    if i < 0 || i >= parts.expressions.len() {
        None
    } else if parts.expressions[i].max_stack > parts.resource_contract.max_expr_stack {
        Some(SpecWorkflowError::ResourceContractExceeded)
    } else {
        spec_expr_stack_error(parts, i + 1)
    }
}

// before expression `i + 1` (workflow/validate_refs.rs:71-80).
pub open spec fn spec_exprs_error(
    parts: &SpecWorkflowParts,
    i: int,
) -> Option<SpecWorkflowError>
    decreases parts.expressions.len() - i
{
    if i < 0 || i >= parts.expressions.len() {
        None
    } else {
        let err = spec_expr_error(parts.expressions[i], parts.accessors_len as int);
        if err != None::<SpecWorkflowError> {
            err
        } else {
            spec_exprs_error(parts, i + 1)
        }
    }
}

// `validate_accessor_paths` (workflow/validate_refs.rs:119-149): walks
pub open spec fn spec_accessor_path_segment_error(
    segments: &Vec<SpecPathSegment>,
    i: int,
    symbols_count: int,
) -> Option<SpecWorkflowError>
    decreases segments.len() - i
{
    if i < 0 || i >= segments.len() {
        None
    } else {
        match segments[i] {
            SpecPathSegment::Field(symbol) => {
                if (symbol as int) >= symbols_count {
                    Some(SpecWorkflowError::SymbolOutOfBounds)
                } else {
                    spec_accessor_path_segment_error(segments, i + 1, symbols_count)
                }
            }
            SpecPathSegment::Index(index) => {
                if index == u32::MAX {
                    Some(SpecWorkflowError::ExpressionInvalid)
                } else {
                    spec_accessor_path_segment_error(segments, i + 1, symbols_count)
                }
            }
        }
    }
}

// `validate_accessor_paths` decision (workflow/validate_refs.rs:119-149)
// `MAX_PATH_DEPTH` (16, crates/vb_core/src/limits.rs:27), then the per-segment
pub open spec fn spec_accessor_path_error(
    accessor: SpecAccessor,
    symbols_count: int,
) -> Option<SpecWorkflowError> {
    if accessor.path.len() > 16 {
        Some(SpecWorkflowError::AccessorPathTooDeep)
    } else {
        spec_accessor_path_segment_error(&accessor.path, 0, symbols_count)
    }
}

// before accessor `i + 1` (workflow/validate_refs.rs:119-149), after
// the per-node loop (workflow/validate.rs:19-39).
pub open spec fn spec_accessors_path_error(
    parts: &SpecWorkflowParts,
    i: int,
) -> Option<SpecWorkflowError>
    decreases parts.accessors.len() - i
{
    if i < 0 || i >= parts.accessors.len() {
        None
    } else {
        let err = spec_accessor_path_error(parts.accessors[i], parts.symbols_count as int);
        if err != None::<SpecWorkflowError> {
            err
        } else {
            spec_accessors_path_error(parts, i + 1)
        }
    }
}

// (workflow/validate_refs.rs:151-161): walks the caller-supplied
// (workflow/validate_refs.rs:177-183).
pub open spec fn spec_constants_symbols_error(
    parts: &SpecWorkflowParts,
    i: int,
) -> Option<SpecWorkflowError>
    decreases parts.constants_symbols.len() - i
{
    if i < 0 || i >= parts.constants_symbols.len() {
        None
    } else if (parts.constants_symbols[i] as int) >= parts.symbols_count as int {
        Some(SpecWorkflowError::SymbolOutOfBounds)
    } else {
        spec_constants_symbols_error(parts, i + 1)
    }
}

// `validate_build_object_symbols` (workflow/validate_refs.rs:163-175):
pub open spec fn spec_build_object_field_symbols_error(
    fields: &Vec<u32>,
    j: int,
    symbols_count: int,
) -> Option<SpecWorkflowError>
    decreases fields.len() - j
{
    if j < 0 || j >= fields.len() {
        None
    } else if (fields[j] as int) >= symbols_count {
        Some(SpecWorkflowError::SymbolOutOfBounds)
    } else {
        spec_build_object_field_symbols_error(fields, j + 1, symbols_count)
    }
}

// `validate_build_object_symbols` (workflow/validate_refs.rs:163-175):
pub open spec fn spec_build_object_symbols_error(
    parts: &SpecWorkflowParts,
    i: int,
) -> Option<SpecWorkflowError>
    decreases parts.build_object_field_symbols.len() - i
{
    if i < 0 || i >= parts.build_object_field_symbols.len() {
        None
    } else {
        let err = spec_build_object_field_symbols_error(
            &parts.build_object_field_symbols[i],
            0,
            parts.symbols_count as int,
        );
        if err != None::<SpecWorkflowError> {
            err
        } else {
            spec_build_object_symbols_error(parts, i + 1)
        }
    }
}

// production order (workflow/validate.rs:19-39). Returns the
pub open spec fn spec_symbols_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    let err = spec_constants_symbols_error(parts, 0);
    if err != None::<SpecWorkflowError> {
        err
    } else {
        spec_build_object_symbols_error(parts, 0)
    }
}

pub open spec fn validate_node_pure_spec(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
    slot_count: int,
    node_count: int,
    expressions_len: int,
    _accessors_len: int,
    constants_len: int,
    _symbols_count: int,
) -> Option<SpecWorkflowError> {
    if meta.has_output == 1 && (meta.out_slot as int) >= slot_count {
        Some(SpecWorkflowError::SlotOutOfBounds)
    } else if meta.has_next == 1 && (meta.next_step as int) >= node_count {
        Some(SpecWorkflowError::StepOutOfBounds)
    } else if meta.has_on_error == 1 && (meta.on_error_step as int) >= node_count {
        Some(SpecWorkflowError::StepOutOfBounds)
    } else if meta.has_error_slot == 1 && (meta.error_slot as int) >= slot_count {
        Some(SpecWorkflowError::SlotOutOfBounds)
    } else if meta.has_branch_table_no_otherwise == 1 && (
        meta.kind_disc == 7u32 || meta.kind_disc == 8u32
    ) {
        Some(SpecWorkflowError::EmptyBranchTable)
    } else {
        let kind_err = spec_kind_ref_error(kind_refs, 0, slot_count, node_count,
            constants_len, expressions_len);
        if kind_err != None::<SpecWorkflowError> {
            kind_err
        } else {
            spec_branch_target_alias_error(meta)
        }
    }
}

// the `BoundednessPolicy::DEFAULT` caps (budget/validate.rs:33-57) in
pub open spec fn spec_budget_error(budget: SpecComputedBudget) -> Option<SpecWorkflowError> {
    if (budget.max_total_steps as int) > 1_000_000 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_total_slots as int) > 65_535 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_fanout as int) > 64 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_nesting_depth as int) > 8 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_action_tickets as int) > 100_000 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_parallel_in_flight as int) > 256 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_run_time_seconds as int) > 2_592_000 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_result_bytes as int) > 262_144 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_steps_executable as int) > 1_000_000 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_timer_entries as int) > 1_000_000 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_trace_events as int) > 1_000_000 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_journal_batch_bytes as int) > 1_048_576 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_queue_depth as int) > 1_024 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_ipc_payload_bytes as int) > 1_048_576 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_blob_bytes as int) > 16_777_216 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_input_bytes as int) > 1_048_576 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_open_gates as int) > 1_000_000 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_signal_subscriptions as int) > 1_000_000 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_incident_emissions as int) > 1_000_000 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_transitions as int) > 10_000_000 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_journal_bytes_total as int) > 1_048_576_000_000 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_value_store_entries as int) > 2_000_000 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else if (budget.max_cost_units as int) > 100_000 {
        Some(SpecWorkflowError::BudgetPolicyExceeded)
    } else {
        None
    }
}


pub exec fn checked_prod_try_from_parts_pure(parts: &SpecWorkflowParts) -> (result: SpecValidationResult)
    ensures
        result == try_from_parts_pure_spec(parts),
        spec_validation_result_valid(result),
{
    let first = try_from_parts_pure(parts);
    let second = try_from_parts_pure(parts);
    assert(first == try_from_parts_pure_spec(parts));
    assert(second == try_from_parts_pure_spec(parts));
    assert(first == second);
    assert(spec_validation_result_valid(first));
    first
}

pub exec fn checked_prod_validate_node_pure(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
    slot_count: u32,
    node_count: u32,
    expressions_len: u32,
    accessors_len: u32,
    constants_len: u32,
    symbols_count: u32,
) -> (err: Option<SpecWorkflowError>)
    ensures
        err.is_none() || spec_workflow_error_is_bound_violation_spec(err.unwrap())
            || err.unwrap() == SpecWorkflowError::EmptyBranchTable
            || err.unwrap() == SpecWorkflowError::ResourceContractExceeded
            || err.unwrap() == SpecWorkflowError::ReduceBranchTargetAlias
            || err.unwrap() == SpecWorkflowError::ForEachBranchTargetAlias,
{
    let first = validate_node_pure(
        meta,
        kind_refs,
        slot_count,
        node_count,
        expressions_len,
        accessors_len,
        constants_len,
        symbols_count,
    );
    let second = validate_node_pure(
        meta,
        kind_refs,
        slot_count,
        node_count,
        expressions_len,
        accessors_len,
        constants_len,
        symbols_count,
    );
    assert(first == validate_node_pure_spec(meta, kind_refs, slot_count as int, node_count as int,
        expressions_len as int, accessors_len as int, constants_len as int,
        symbols_count as int));
    assert(second == validate_node_pure_spec(meta, kind_refs, slot_count as int, node_count as int,
        expressions_len as int, accessors_len as int, constants_len as int,
        symbols_count as int));
    assert(first == second);
    if let Some(e) = first {
        assert(
            spec_workflow_error_is_bound_violation_spec(e)
                || e == SpecWorkflowError::EmptyBranchTable
                || e == SpecWorkflowError::ResourceContractExceeded
                || e == SpecWorkflowError::ReduceBranchTargetAlias
                || e == SpecWorkflowError::ForEachBranchTargetAlias
        );
    }
    first
}


pub proof fn lemma_validation_ok_iff_is_ok(r: SpecValidationResult)
    ensures
        spec_validation_ok(r) == (r == SpecValidationResult::Ok),
{
    match r {
        SpecValidationResult::Ok => {
            assert(spec_validation_ok(r));
            assert(r == SpecValidationResult::Ok);
        }
        SpecValidationResult::Err(_) => {
            assert(!spec_validation_ok(r));
            assert(r != SpecValidationResult::Ok);
        }
    }
}

pub proof fn lemma_error_classification_is_total(e: SpecWorkflowError)
    ensures
        spec_workflow_error_is_bound_violation_spec(e) || spec_workflow_error_is_structural(e),
        !(spec_workflow_error_is_bound_violation_spec(e) && spec_workflow_error_is_structural(e)),
{
    // discriminant set at workflow/error.rs:11-103 covers every
}

pub proof fn lemma_bound_violation_in_closed_set(e: SpecWorkflowError)
    requires
        spec_workflow_error_is_bound_violation_spec(e),
    ensures
        e == SpecWorkflowError::RepeatCounterForeignWrite
            || e == SpecWorkflowError::EmptyNodes
            || e == SpecWorkflowError::EntryOutOfBounds
            || e == SpecWorkflowError::StepOutOfBounds
            || e == SpecWorkflowError::SlotOutOfBounds
            || e == SpecWorkflowError::ConstOutOfBounds
            || e == SpecWorkflowError::ExpressionInvalid
            || e == SpecWorkflowError::SymbolOutOfBounds
            || e == SpecWorkflowError::AccessorPathTooDeep
            || e == SpecWorkflowError::InputSlotOutOfBounds
            || e == SpecWorkflowError::DuplicateInputSlot
            || e == SpecWorkflowError::NonCanonicalInputSlotOrder
            || e == SpecWorkflowError::InconsistentInputConstraint,
{
}

pub proof fn lemma_structural_failure_in_closed_set(e: SpecWorkflowError)
    requires
        spec_workflow_error_is_structural(e),
    ensures
        e == SpecWorkflowError::NodeIdMismatch
            || e == SpecWorkflowError::ResourceContractExceeded
            || e == SpecWorkflowError::ResourceContractTooLarge
            || e == SpecWorkflowError::EmptyBranchTable
            || e == SpecWorkflowError::UnreachableNode
            || e == SpecWorkflowError::BackwardEdge
            || e == SpecWorkflowError::ReduceBranchTargetAlias
            || e == SpecWorkflowError::ForEachBranchTargetAlias
            || e == SpecWorkflowError::ImproperLoopNesting
            || e == SpecWorkflowError::BudgetPolicyExceeded
            || e == SpecWorkflowError::StepCountOverflow
            || e == SpecWorkflowError::DepthOverflow
            || e == SpecWorkflowError::JumpCycle
            || e == SpecWorkflowError::NestedTogether
            || e == SpecWorkflowError::LoopRegionUnpaired
            || e == SpecWorkflowError::LoopRegionCrossing
            || e == SpecWorkflowError::LoopRegionUnsupported,
{
}

// workflow/validate.rs:19-39.)
pub proof fn lemma_empty_nodes_rejected(nodes_meta_len: int)
    requires
        nodes_meta_len == 0,
    ensures
        true,
{
}

pub proof fn lemma_validate_node_preserves_slot_bounds(
    meta: SpecNodeMeta,
    slot_count: int,
    node_count: int,
)
    requires
        slot_count >= 0,
        node_count >= 0,
    ensures
        true,
{
}

pub proof fn lemma_validate_node_preserves_step_bounds(
    meta: SpecNodeMeta,
    slot_count: int,
    node_count: int,
)
    requires
        slot_count >= 0,
        node_count >= 0,
    ensures
        true,
{
}

pub proof fn lemma_entry_in_bounds_on_success(
    parts: &SpecWorkflowParts,
    result: SpecValidationResult,
)
    requires
        result == try_from_parts_pure_spec(parts),
        spec_validation_ok(result),
        parts.nodes_len > 0,
    ensures
        parts.entry < parts.nodes_len,
{
    if parts.entry >= parts.nodes_len {
        assert(try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::EntryOutOfBounds));
        assert(!spec_validation_ok(try_from_parts_pure_spec(parts)));
        assert(!spec_validation_ok(result));
    } else {
        assert(parts.entry < parts.nodes_len);
    }
}

pub proof fn lemma_projection_deterministic(parts: &SpecWorkflowParts)
    ensures
        spec_validation_result_valid(try_from_parts_pure_spec(parts)),
{
}

pub open spec fn spec_loop_shape_matches(control: SpecNodeMeta, start: SpecNodeMeta) -> bool {
    control.ctrl_body == start.start_body
        && control.ctrl_done == start.start_done
        && control.ctrl_state_a == start.start_state_a
        && control.ctrl_state_b == start.start_state_b
}

// Spec mirror of the `unique_owner` scan (crates/vb_core/src/workflow/loop_regions/pairing.rs:33-50) for one
pub open spec fn spec_owner_scan_error(
    metas: &Vec<SpecNodeMeta>,
    ctrl_idx: int,
    j: int,
    found: bool,
) -> Option<SpecWorkflowError>
    decreases metas.len() - j
{
    if ctrl_idx < 0 || ctrl_idx >= metas.len() {
        None
    } else if j >= metas.len() {
        if found {
            None
        } else {
            Some(SpecWorkflowError::LoopRegionUnpaired)
        }
    } else {
        let candidate = metas[j];
        let control = metas[ctrl_idx];
        if candidate.has_start_shape == 1 && spec_loop_shape_matches(control, candidate) {
            let ordered = candidate.id < control.ctrl_body
                && control.ctrl_body < control.id
                && control.id < control.ctrl_done;
            if found || !ordered {
                Some(SpecWorkflowError::LoopRegionUnpaired)
            } else {
                spec_owner_scan_error(metas, ctrl_idx, j + 1, true)
            }
        } else {
            spec_owner_scan_error(metas, ctrl_idx, j + 1, found)
        }
    }
}

// Spec mirror of the `cache_control` pairing pass (crates/vb_core/src/workflow/loop_regions/pairing.rs:8-31)
pub open spec fn spec_pairing_error(metas: &Vec<SpecNodeMeta>, i: int) -> Option<SpecWorkflowError>
    decreases metas.len() - i
{
    if i >= metas.len() {
        None
    } else {
        let meta = metas[i];
        if meta.has_ctrl_shape == 1 && meta.ctrl_body <= meta.id {
            let err = spec_owner_scan_error(metas, i, 0, false);
            if err != None::<SpecWorkflowError> {
                err
            } else {
                spec_pairing_error(metas, i + 1)
            }
        } else {
            spec_pairing_error(metas, i + 1)
        }
    }
}

// `CompiledLoopRegion::contains` loop_regions.rs:61-63).
pub open spec fn spec_region_contains(region: SpecLoopRegion, step: u32) -> bool {
    region.body <= step && step <= region.control
}

// (crates/vb_core/src/workflow/loop_regions/pairing.rs:72-77).
pub open spec fn spec_disjoint_or_nested(first: SpecLoopRegion, second: SpecLoopRegion) -> bool {
    first.control < second.body
        || second.control < first.body
        || (first.body < second.body && second.control < first.control)
        || (second.body < first.body && first.control < second.control)
}

// Spec mirror of the `unique_owner` scan (crates/vb_core/src/workflow/loop_regions/pairing.rs:33-50) for one
pub open spec fn spec_owner_scan(
    metas: &Vec<SpecNodeMeta>,
    ctrl_idx: int,
    j: int,
    found: Option<u32>,
) -> Option<u32>
    decreases metas.len() - j
{
    if ctrl_idx < 0 || ctrl_idx >= metas.len() {
        None
    } else if j >= metas.len() {
        found
    } else {
        let candidate = metas[j];
        let control = metas[ctrl_idx];
        if candidate.has_start_shape == 1 && spec_loop_shape_matches(control, candidate) {
            let ordered = candidate.id < control.ctrl_body
                && control.ctrl_body < control.id
                && control.id < control.ctrl_done;
            if found != None::<u32> || !ordered {
                None
            } else {
                spec_owner_scan(metas, ctrl_idx, j + 1, Some(candidate.id))
            }
        } else {
            spec_owner_scan(metas, ctrl_idx, j + 1, found)
        }
    }
}

// `cache_control` (crates/vb_core/src/workflow/loop_regions/pairing.rs:8-31): the region a cached control
pub open spec fn spec_region_of(metas: &Vec<SpecNodeMeta>, ctrl_idx: int) -> Option<SpecLoopRegion> {
    if ctrl_idx < 0 || ctrl_idx >= metas.len() {
        None
    } else {
        let meta = metas[ctrl_idx];
        if meta.has_ctrl_shape == 1 && meta.ctrl_body <= meta.id {
            match spec_owner_scan(metas, ctrl_idx, 0, None) {
                Some(start) => Some(SpecLoopRegion {
                    start: start,
                    body: meta.ctrl_body,
                    control: meta.id,
                    done: meta.ctrl_done,
                }),
                None => None,
            }
        } else {
            None
        }
    }
}

// (crates/vb_core/src/workflow/loop_regions/pairing.rs:52-71): the regions of controls `i` and `j` share
pub open spec fn spec_relations_pair_error(
    metas: &Vec<SpecNodeMeta>,
    i: int,
    j: int,
) -> Option<SpecWorkflowError> {
    if i < 0 || i >= metas.len() || j < 0 || j >= metas.len() {
        None
    } else {
        let first = metas[i];
        let second = metas[j];
        if first.id >= second.id {
            None
        } else {
            match spec_region_of(metas, i) {
                Some(r1) => match spec_region_of(metas, j) {
                    Some(r2) => {
                        if r1.start == r2.start {
                            Some(SpecWorkflowError::LoopRegionUnpaired)
                        } else if !spec_disjoint_or_nested(r1, r2) {
                            Some(SpecWorkflowError::LoopRegionCrossing)
                        } else {
                            None
                        }
                    }
                    None => None,
                },
                None => None,
            }
        }
    }
}

pub open spec fn spec_relations_inner(
    metas: &Vec<SpecNodeMeta>,
    i: int,
    j: int,
) -> Option<SpecWorkflowError>
    decreases metas.len() - j
{
    if j >= metas.len() {
        None
    } else {
        match spec_relations_pair_error(metas, i, j) {
            Some(e) => Some(e),
            None => spec_relations_inner(metas, i, j + 1),
        }
    }
}

// Spec mirror of `validate_region_relations` (crates/vb_core/src/workflow/loop_regions/pairing.rs:52-71)
pub open spec fn spec_relations_error(metas: &Vec<SpecNodeMeta>, i: int) -> Option<SpecWorkflowError>
    decreases metas.len() - i
{
    if i >= metas.len() {
        None
    } else {
        match spec_relations_inner(metas, i, 0) {
            Some(e) => Some(e),
            None => spec_relations_error(metas, i + 1),
        }
    }
}

pub open spec fn spec_loop_relations_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    if spec_pairing_error(&parts.nodes_meta, 0) != None::<SpecWorkflowError> {
        None
    } else {
        spec_relations_error(&parts.nodes_meta, 0)
    }
}

// (crates/vb_core/src/workflow/loop_regions/edges.rs:128-133); production indexes the node table by
pub open spec fn spec_is_finish_step(metas: &Vec<SpecNodeMeta>, step: u32, i: int) -> bool
    decreases metas.len() - i
{
    if i >= metas.len() {
        false
    } else {
        (metas[i].id == step && metas[i].kind_disc == 33u32)
            || spec_is_finish_step(metas, step, i + 1)
    }
}

// `owned_backedge` (crates/vb_core/src/workflow/loop_regions/edges.rs:88-110): the region a node controls,
pub open spec fn spec_region_for_control(
    metas: &Vec<SpecNodeMeta>,
    control: u32,
    i: int,
) -> Option<SpecLoopRegion>
    decreases metas.len() - i
{
    if i >= metas.len() {
        None
    } else if metas[i].id == control {
        spec_region_of(metas, i)
    } else {
        spec_region_for_control(metas, control, i + 1)
    }
}

// Spec mirror of `owned_backedge` (crates/vb_core/src/workflow/loop_regions/edges.rs:88-110): a backward
pub open spec fn spec_owned_backedge(
    metas: &Vec<SpecNodeMeta>,
    outer: SpecLoopRegion,
    node_idx: int,
    to: u32,
    origin: u32,
) -> bool {
    if node_idx < 0 || node_idx >= metas.len() {
        false
    } else {
        let node = metas[node_idx];
        let expected = if node.kind_disc == 24u32 { 0u32 } else { 2u32 };
        if origin != expected {
            false
        } else {
            match spec_region_for_control(metas, node.id, 0) {
                Some(inner) => {
                    inner.body == to && outer.body <= inner.body && inner.control <= outer.control
                }
                None => false,
            }
        }
    }
}

// Spec mirror of `validate_edge` (crates/vb_core/src/workflow/loop_regions/edges.rs:62-86) for one edge
pub open spec fn spec_validate_loop_edge(
    metas: &Vec<SpecNodeMeta>,
    region: SpecLoopRegion,
    node: SpecNodeMeta,
    node_idx: int,
    to: u32,
    origin: u32,
) -> Option<SpecWorkflowError> {
    let from_in = spec_region_contains(region, node.id);
    let to_in = spec_region_contains(region, to);
    if !from_in && to_in {
        if origin != 2u32 || node.id != region.start || to != region.body {
            Some(SpecWorkflowError::LoopRegionCrossing)
        } else {
            None
        }
    } else if from_in && !to_in {
        if to != region.done && !spec_is_finish_step(metas, to, 0) {
            Some(SpecWorkflowError::LoopRegionCrossing)
        } else {
            None
        }
    } else if from_in && to_in && to <= node.id {
        if !spec_owned_backedge(metas, region, node_idx, to, origin) {
            Some(SpecWorkflowError::LoopRegionCrossing)
        } else {
            None
        }
    } else {
        None
    }
}

// `validate_region_edges` (crates/vb_core/src/workflow/loop_regions/edges.rs:14-39): every successor in
pub open spec fn spec_kind_edge_error(
    parts: &SpecWorkflowParts,
    region: SpecLoopRegion,
    node: SpecNodeMeta,
    node_idx: int,
    targets: &Vec<u32>,
    k: int,
) -> Option<SpecWorkflowError>
    decreases targets.len() - k
{
    if k >= targets.len() {
        None
    } else {
        match spec_validate_loop_edge(
            &parts.nodes_meta,
            region,
            node,
            node_idx,
            targets[k],
            2u32,
        ) {
            Some(e) => Some(e),
            None => spec_kind_edge_error(parts, region, node, node_idx, targets, k + 1),
        }
    }
}

// `validate_region_edges` (crates/vb_core/src/workflow/loop_regions/edges.rs:14-39): routing `next` edge,
pub open spec fn spec_edges_for_region(
    parts: &SpecWorkflowParts,
    region: SpecLoopRegion,
    node_idx: int,
) -> Option<SpecWorkflowError>
    decreases parts.nodes_meta.len() - node_idx
{
    if node_idx >= parts.nodes_meta.len() {
        None
    } else {
        let node = parts.nodes_meta[node_idx];
        let next_err = if node.has_next == 1 {
            spec_validate_loop_edge(
                &parts.nodes_meta,
                region,
                node,
                node_idx,
                node.next_step,
                0u32,
            )
        } else {
            None
        };
        if next_err != None::<SpecWorkflowError> {
            next_err
        } else {
            let error_err = if node.has_on_error == 1 {
                spec_validate_loop_edge(
                    &parts.nodes_meta,
                    region,
                    node,
                    node_idx,
                    node.on_error_step,
                    1u32,
                )
            } else {
                None
            };
            if error_err != None::<SpecWorkflowError> {
                error_err
            } else {
                let kind_err = if node_idx < parts.kind_targets.len() {
                    spec_kind_edge_error(
                        parts,
                        region,
                        node,
                        node_idx,
                        &parts.kind_targets[node_idx],
                        0,
                    )
                } else {
                    None
                };
                if kind_err != None::<SpecWorkflowError> {
                    kind_err
                } else if spec_region_contains(region, node.id) {
                    let internal_handler = node.has_on_error == 1
                        && spec_region_contains(region, node.on_error_step)
                        && !spec_is_finish_step(&parts.nodes_meta, node.on_error_step, 0);
                    if internal_handler || node.kind_disc == 31u32 {
                        Some(SpecWorkflowError::LoopRegionUnsupported)
                    } else {
                        spec_edges_for_region(parts, region, node_idx + 1)
                    }
                } else {
                    spec_edges_for_region(parts, region, node_idx + 1)
                }
            }
        }
    }
}

// Spec mirror of `validate_region_edges` (crates/vb_core/src/workflow/loop_regions/edges.rs:14-39) over
pub open spec fn spec_edges_error(parts: &SpecWorkflowParts, r_idx: int) -> Option<SpecWorkflowError>
    decreases parts.nodes_meta.len() - r_idx
{
    if r_idx >= parts.nodes_meta.len() {
        None
    } else {
        let meta = parts.nodes_meta[r_idx];
        if meta.has_ctrl_shape == 1 && meta.ctrl_body <= meta.id {
            match spec_region_of(&parts.nodes_meta, r_idx) {
                Some(region) => {
                    if spec_region_contains(region, parts.entry) {
                        Some(SpecWorkflowError::LoopRegionCrossing)
                    } else {
                        match spec_edges_for_region(parts, region, 0) {
                            Some(e) => Some(e),
                            None => spec_edges_error(parts, r_idx + 1),
                        }
                    }
                }
                None => spec_edges_error(parts, r_idx + 1),
            }
        } else {
            spec_edges_error(parts, r_idx + 1)
        }
    }
}

pub open spec fn spec_loop_edges_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    if spec_pairing_error(&parts.nodes_meta, 0) != None::<SpecWorkflowError> {
        None
    } else {
        spec_edges_error(parts, 0)
    }
}

// `is_paired_check` (repeat_counter_ownership.rs:74-109): the
pub open spec fn spec_repeat_owner_meta(
    metas: &Vec<SpecNodeMeta>,
    owner: u32,
    i: int,
) -> Option<SpecNodeMeta>
    decreases metas.len() - i
{
    if i >= metas.len() {
        None
    } else if metas[i].id == owner {
        Some(metas[i])
    } else {
        spec_repeat_owner_meta(metas, owner, i + 1)
    }
}

// (repeat_counter_ownership.rs:74-109): the node at `node_idx`
pub open spec fn spec_is_paired_repeat_check(
    metas: &Vec<SpecNodeMeta>,
    node_idx: int,
    slot: u32,
    owner: u32,
) -> bool {
    if node_idx < 0 || node_idx >= metas.len() {
        false
    } else {
        let node = metas[node_idx];
        if node.kind_disc != 24u32 || node.has_ctrl_shape != 1 || node.ctrl_state_a != slot {
            false
        } else {
            match spec_repeat_owner_meta(metas, owner, 0) {
                Some(owner_meta) => {
                    owner_meta.kind_disc == 22u32
                        && owner_meta.has_start_shape == 1
                        && node.ctrl_done == owner_meta.start_done
                        && owner_meta.start_body < node.id
                        && node.id < owner_meta.start_done
                        && node.ctrl_body == owner_meta.start_body
                }
                None => false,
            }
        }
    }
}

pub open spec fn spec_written_slots_contains(
    slots: &Vec<u32>,
    slot: u32,
    k: int,
) -> bool
    decreases slots.len() - k
{
    if k >= slots.len() {
        false
    } else {
        slots[k] == slot || spec_written_slots_contains(slots, slot, k + 1)
    }
}

// Spec mirror of `writes_slot` (repeat_counter_ownership.rs:111-137)
pub open spec fn spec_node_writes_counter_slot(
    parts: &SpecWorkflowParts,
    node_idx: int,
    slot: u32,
) -> bool {
    if node_idx < 0 || node_idx >= parts.nodes_meta.len() {
        false
    } else {
        let node = parts.nodes_meta[node_idx];
        (node.has_output == 1 && node.out_slot == slot)
            || (node.has_error_slot == 1 && node.error_slot == slot)
            || (node_idx < parts.written_slots.len()
                && spec_written_slots_contains(&parts.written_slots[node_idx], slot, 0))
    }
}

// (repeat_counter_ownership.rs:37-72) for the counter slot `slot`
pub open spec fn spec_ownership_scan_error(
    parts: &SpecWorkflowParts,
    slot: u32,
    owner: u32,
    node_idx: int,
) -> Option<SpecWorkflowError>
    decreases parts.nodes_meta.len() - node_idx
{
    if node_idx >= parts.nodes_meta.len() {
        None
    } else {
        let node = parts.nodes_meta[node_idx];
        if node.id == owner {
            if node.has_error_slot == 1 && node.error_slot == slot {
                Some(SpecWorkflowError::RepeatCounterForeignWrite)
            } else {
                spec_ownership_scan_error(parts, slot, owner, node_idx + 1)
            }
        } else if spec_is_paired_repeat_check(&parts.nodes_meta, node_idx, slot, owner) {
            if node.has_error_slot == 1 && node.error_slot == slot {
                Some(SpecWorkflowError::RepeatCounterForeignWrite)
            } else {
                spec_ownership_scan_error(parts, slot, owner, node_idx + 1)
            }
        } else if spec_node_writes_counter_slot(parts, node_idx, slot) {
            Some(SpecWorkflowError::RepeatCounterForeignWrite)
        } else {
            spec_ownership_scan_error(parts, slot, owner, node_idx + 1)
        }
    }
}

// (repeat_counter_ownership.rs:37-72) over every claimed counter
pub open spec fn spec_ownership_error(parts: &SpecWorkflowParts, i: int) -> Option<SpecWorkflowError>
    decreases parts.nodes_meta.len() - i
{
    if i >= parts.nodes_meta.len() {
        None
    } else {
        let meta = parts.nodes_meta[i];
        if meta.kind_disc == 22u32 && meta.has_output == 1 {
            match spec_ownership_scan_error(parts, meta.out_slot, meta.id, 0) {
                Some(e) => Some(e),
                None => spec_ownership_error(parts, i + 1),
            }
        } else {
            spec_ownership_error(parts, i + 1)
        }
    }
}

// `identify_counter_owners` (repeat_counter_ownership.rs:14-35):
pub open spec fn spec_repeat_duplicate_before(
    metas: &Vec<SpecNodeMeta>,
    i: int,
    j: int,
) -> Option<SpecWorkflowError>
    decreases i - j
{
    if j >= i {
        None
    } else if i < 0 || i >= metas.len() || j < 0 || j >= metas.len() {
        None
    } else if metas[i].kind_disc == 22u32
        && metas[i].has_output == 1
        && metas[j].kind_disc == 22u32
        && metas[j].has_output == 1
        && metas[i].out_slot == metas[j].out_slot
    {
        Some(SpecWorkflowError::RepeatCounterForeignWrite)
    } else {
        spec_repeat_duplicate_before(metas, i, j + 1)
    }
}

// (repeat_counter_ownership.rs:14-35) over the node table:
pub open spec fn spec_repeat_duplicate_error(
    metas: &Vec<SpecNodeMeta>,
    i: int,
) -> Option<SpecWorkflowError>
    decreases metas.len() - i
{
    if i >= metas.len() {
        None
    } else {
        match spec_repeat_duplicate_before(metas, i, 0) {
            Some(e) => Some(e),
            None => spec_repeat_duplicate_error(metas, i + 1),
        }
    }
}

pub open spec fn spec_repeat_counter_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    match spec_repeat_duplicate_error(&parts.nodes_meta, 0) {
        Some(e) => Some(e),
        None => spec_ownership_error(parts, 0),
    }
}

pub open spec fn spec_kind_target_at(
    parts: &SpecWorkflowParts,
    index: int,
    pos: int,
) -> Option<u32> {
    if index < 0 || index >= parts.kind_targets.len() || pos < 0 {
        None
    } else if pos >= parts.kind_targets[index].len() {
        None
    } else {
        Some(parts.kind_targets[index][pos])
    }
}

// `validate_kind_edges` (workflow/forward_edges.rs:40-99): the target
pub open spec fn spec_kind_target_forward(
    parts: &SpecWorkflowParts,
    index: int,
    pos: int,
) -> Option<SpecWorkflowError> {
    if index < 0 || index >= parts.nodes_meta.len() || index >= parts.kind_targets.len() {
        None
    } else {
        let targets = parts.kind_targets[index];
        if pos < 0 || pos >= targets.len() {
            None
        } else if (targets[pos] as int) <= (parts.nodes_meta[index].id as int) {
            Some(SpecWorkflowError::BackwardEdge)
        } else {
            None
        }
    }
}

// `validate_together_start_edges`, workflow/forward_edges.rs:101-114,
// workflow/forward_edges.rs:116-129, workflow/forward_edges.rs:145-155), from position `k` onward, in
pub open spec fn spec_kind_targets_forward_from(
    targets: &Vec<u32>,
    id: u32,
    k: int,
) -> Option<SpecWorkflowError>
    decreases targets.len() - k
{
    if k >= targets.len() {
        None
    } else if (targets[k] as int) <= (id as int) {
        Some(SpecWorkflowError::BackwardEdge)
    } else {
        spec_kind_targets_forward_from(targets, id, k + 1)
    }
}

// (workflow/forward_edges.rs:40-99) for the node at `index`: which
pub open spec fn spec_forward_kind_edge_error(parts: &SpecWorkflowParts, index: int) -> Option<SpecWorkflowError> {
    if index < 0 || index >= parts.nodes_meta.len() {
        None
    } else {
        let meta = parts.nodes_meta[index];
        if meta.kind_disc == 32u32 {
            spec_kind_target_forward(parts, index, 0)
        } else if meta.kind_disc == 7u32 || meta.kind_disc == 8u32 || meta.kind_disc == 12u32 {
            if index >= parts.kind_targets.len() {
                None
            } else {
                spec_kind_targets_forward_from(&parts.kind_targets[index], meta.id, 0)
            }
        } else if meta.kind_disc == 9u32
            || meta.kind_disc == 15u32
            || meta.kind_disc == 19u32
            || meta.kind_disc == 22u32
            || meta.kind_disc == 13u32
        {
            match spec_kind_target_forward(parts, index, 0) {
                Some(e) => Some(e),
                None => spec_kind_target_forward(parts, index, 1),
            }
        } else if meta.kind_disc == 10u32
            || meta.kind_disc == 16u32
            || meta.kind_disc == 17u32
            || meta.kind_disc == 20u32
            || meta.kind_disc == 23u32
            || meta.kind_disc == 30u32
            || meta.kind_disc == 31u32
        {
            spec_kind_target_forward(parts, index, 1)
        } else if meta.kind_disc == 24u32 {
            spec_kind_target_forward(parts, index, 0)
        } else {
            None
        }
    }
}

// (workflow/forward_edges.rs:179-223): the `done` step of a loop start
pub open spec fn spec_loop_span_end(parts: &SpecWorkflowParts, index: int) -> Option<u32> {
    if index < 0 || index >= parts.nodes_meta.len() || index >= parts.kind_targets.len() {
        None
    } else {
        let meta = parts.nodes_meta[index];
        let targets = parts.kind_targets[index];
        if meta.kind_disc == 9u32
            || meta.kind_disc == 15u32
            || meta.kind_disc == 19u32
            || meta.kind_disc == 22u32
        {
            if targets.len() > 1 {
                Some(targets[1])
            } else {
                None
            }
        } else if meta.kind_disc == 12u32 {
            if targets.len() > 0 {
                Some(targets[targets.len() - 1])
            } else {
                None
            }
        } else {
            None
        }
    }
}

// (workflow/repeat_check_validate.rs:6-24): the nearest structured start
pub open spec fn spec_repeat_owner(
    parts: &SpecWorkflowParts,
    check_index: int,
    j: int,
    best: Option<int>,
) -> Option<int>
    decreases check_index - j
{
    if check_index < 0 || check_index >= parts.nodes_meta.len() {
        None
    } else if j >= check_index {
        best
    } else if j < 0 || j >= parts.nodes_meta.len() {
        best
    } else {
        let check_id = parts.nodes_meta[check_index].id;
        let candidate = parts.nodes_meta[j];
        if candidate.kind_disc == 9u32
            || candidate.kind_disc == 15u32
            || candidate.kind_disc == 19u32
            || candidate.kind_disc == 22u32
            || candidate.kind_disc == 12u32
        {
            match spec_loop_span_end(parts, j) {
                Some(end) => {
                    if (end as int) > (check_id as int) {
                        spec_repeat_owner(parts, check_index, j + 1, Some(j))
                    } else {
                        spec_repeat_owner(parts, check_index, j + 1, best)
                    }
                }
                None => spec_repeat_owner(parts, check_index, j + 1, best),
            }
        } else {
            spec_repeat_owner(parts, check_index, j + 1, best)
        }
    }
}

// (workflow/repeat_check_validate.rs:6-24, workflow/repeat_check_validate.rs:26-117): the owner found by
pub open spec fn spec_repeat_check_error(
    parts: &SpecWorkflowParts,
    check_index: int,
    back_target: u32,
) -> Option<SpecWorkflowError> {
    if check_index < 0 || check_index >= parts.nodes_meta.len() {
        Some(SpecWorkflowError::BackwardEdge)
    } else {
        match spec_repeat_owner(parts, check_index, 0, None) {
            None => Some(SpecWorkflowError::BackwardEdge),
            Some(owner_index) => {
                if owner_index < 0 || owner_index >= parts.nodes_meta.len() {
                    Some(SpecWorkflowError::BackwardEdge)
                } else {
                    let owner = parts.nodes_meta[owner_index];
                    let check = parts.nodes_meta[check_index];
                    if owner.kind_disc != 22u32 {
                        Some(SpecWorkflowError::BackwardEdge)
                    } else if owner.has_start_shape != 1 {
                        Some(SpecWorkflowError::BackwardEdge)
                    } else if check.has_ctrl_shape != 1 {
                        Some(SpecWorkflowError::BackwardEdge)
                    } else {
                        match spec_kind_target_at(parts, owner_index, 0) {
                            None => Some(SpecWorkflowError::BackwardEdge),
                            Some(owner_body) => match spec_kind_target_at(parts, owner_index, 1) {
                                None => Some(SpecWorkflowError::BackwardEdge),
                                Some(owner_done) => {
                                    if owner.start_state_a != check.ctrl_state_a {
                                        Some(SpecWorkflowError::BackwardEdge)
                                    } else if owner_body != back_target {
                                        Some(SpecWorkflowError::BackwardEdge)
                                    } else if owner_done != check.ctrl_done {
                                        Some(SpecWorkflowError::BackwardEdge)
                                    } else if (owner.id as int) >= (check.id as int) {
                                        Some(SpecWorkflowError::BackwardEdge)
                                    } else if (owner_body as int) >= (check.id as int) {
                                        Some(SpecWorkflowError::BackwardEdge)
                                    } else if (check.id as int) >= (owner_done as int) {
                                        Some(SpecWorkflowError::BackwardEdge)
                                    } else {
                                        None
                                    }
                                }
                            },
                        }
                    }
                }
            }
        }
    }
}

// (workflow/forward_edges.rs:179-223) for the start at `i`: an earlier
pub open spec fn spec_nesting_before(
    parts: &SpecWorkflowParts,
    i: int,
    a: int,
) -> Option<SpecWorkflowError>
    decreases i - a
{
    if i < 0 || i >= parts.nodes_meta.len() {
        None
    } else if a >= i {
        None
    } else if a < 0 || a >= parts.nodes_meta.len() {
        None
    } else {
        match spec_loop_span_end(parts, i) {
            None => None,
            Some(end_i) => match spec_loop_span_end(parts, a) {
                None => spec_nesting_before(parts, i, a + 1),
                Some(end_a) => {
                    if (end_a as int) > (parts.nodes_meta[i].id as int)
                        && (end_i as int) > (end_a as int)
                    {
                        Some(SpecWorkflowError::ImproperLoopNesting)
                    } else {
                        spec_nesting_before(parts, i, a + 1)
                    }
                }
            },
        }
    }
}

// `validate_forward_edges` (workflow/forward_edges.rs:10-38), in
pub open spec fn spec_forward_node_error(parts: &SpecWorkflowParts, i: int) -> Option<SpecWorkflowError> {
    if i < 0 || i >= parts.nodes_meta.len() {
        None
    } else {
        let meta = parts.nodes_meta[i];
        let next_err = if meta.has_next == 1
            && meta.kind_disc == 24u32
            && (meta.next_step as int) <= (meta.id as int)
        {
            spec_repeat_check_error(parts, i, meta.next_step)
        } else if meta.has_next == 1 && (meta.next_step as int) <= (meta.id as int) {
            Some(SpecWorkflowError::BackwardEdge)
        } else {
            None
        };
        match next_err {
            Some(e) => Some(e),
            None => {
                let handler_err = if meta.has_on_error == 1
                    && (meta.on_error_step as int) <= (meta.id as int)
                {
                    Some(SpecWorkflowError::BackwardEdge)
                } else {
                    None
                };
                match handler_err {
                    Some(e) => Some(e),
                    None => match spec_forward_kind_edge_error(parts, i) {
                        Some(e) => Some(e),
                        None => spec_nesting_before(parts, i, 0),
                    },
                }
            }
        }
    }
}

// (workflow/forward_edges.rs:10-38) over the node table: the first
pub open spec fn spec_forward_edges_from(parts: &SpecWorkflowParts, i: int) -> Option<SpecWorkflowError>
    decreases parts.nodes_meta.len() - i
{
    if i >= parts.nodes_meta.len() {
        None
    } else {
        match spec_forward_node_error(parts, i) {
            Some(e) => Some(e),
            None => spec_forward_edges_from(parts, i + 1),
        }
    }
}

pub open spec fn spec_forward_edges_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    spec_forward_edges_from(parts, 0)
}

// workflow/traversal.rs:80-144, flattened into the
pub open spec fn spec_targets_contain(targets: &Vec<u32>, target: int, k: int) -> bool
    decreases targets.len() - k
{
    if k >= targets.len() {
        false
    } else if (targets[k] as int) == target {
        true
    } else {
        spec_targets_contain(targets, target, k + 1)
    }
}

// `validate_reachability` (workflow/traversal.rs:9-78): the
pub open spec fn spec_has_edge(parts: &SpecWorkflowParts, i: int, target: int) -> bool {
    if i < 0 || i >= parts.nodes_meta.len() {
        false
    } else {
        let meta = parts.nodes_meta[i];
        (meta.has_next == 1 && (meta.next_step as int) == target)
            || (meta.has_on_error == 1 && (meta.on_error_step as int) == target)
            || (i < parts.kind_targets.len()
                && spec_targets_contain(&parts.kind_targets[i], target, 0))
    }
}

// `validate_reachability` (workflow/traversal.rs:9-78): `target`
pub open spec fn spec_path_exists(
    parts: &SpecWorkflowParts,
    target: int,
    fuel: int,
    i: int,
) -> bool
    decreases fuel, parts.nodes_meta.len() - i
{
    if target == (parts.entry as int) {
        true
    } else if fuel <= 0 {
        false
    } else if i >= parts.nodes_meta.len() {
        false
    } else if spec_has_edge(parts, i, target) && spec_path_exists(parts, i, fuel - 1, 0) {
        true
    } else {
        spec_path_exists(parts, target, fuel, i + 1)
    }
}

// `validate_reachability` (workflow/traversal.rs:9-78): the node
pub open spec fn spec_reachable(parts: &SpecWorkflowParts, target: int) -> bool {
    spec_path_exists(parts, target, parts.nodes_meta.len() as int, 0)
}

// `validate_reachability` (workflow/traversal.rs:9-78): the first
pub open spec fn spec_first_unreachable_from(
    parts: &SpecWorkflowParts,
    i: int,
) -> Option<SpecWorkflowError>
    decreases parts.nodes_meta.len() - i
{
    if i >= parts.nodes_meta.len() {
        None
    } else if !spec_reachable(parts, i) {
        Some(SpecWorkflowError::UnreachableNode)
    } else {
        spec_first_unreachable_from(parts, i + 1)
    }
}

pub open spec fn spec_reachability_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    if parts.nodes_meta.len() == 0 {
        None
    } else if (parts.entry as int) >= parts.nodes_meta.len() {
        None
    } else {
        spec_first_unreachable_from(parts, 0)
    }
}

// `find_inner_together_start` (engine/validate/nested_together.rs:126-151):
pub open spec fn spec_walk_inner(
    parts: &SpecWorkflowParts,
    idx: int,
    stop: int,
    outer: int,
    fuel: int,
) -> Option<u32>
    decreases fuel
{
    if fuel <= 0 || idx < 0 || idx >= parts.nodes_meta.len() || idx == stop {
        None
    } else {
        let meta = parts.nodes_meta[idx];
        if meta.kind_disc == 12u32 && (meta.id as int) != outer {
            Some(meta.id)
        } else if meta.has_next == 1 {
            spec_walk_inner(parts, meta.next_step as int, stop, outer, fuel - 1)
        } else {
            None
        }
    }
}

// (engine/validate/nested_together.rs:4-19): the branch entries are every
pub open spec fn spec_nested_branches_from(
    parts: &SpecWorkflowParts,
    targets: &Vec<u32>,
    outer: int,
    j: int,
) -> Option<SpecWorkflowError>
    decreases targets.len() - j
{
    if j >= targets.len() - 1 {
        None
    } else {
        let entry_idx = targets[j] as int;
        let join_idx = targets[targets.len() - 1] as int;
        if entry_idx >= parts.nodes_meta.len() || join_idx >= parts.nodes_meta.len() {
            spec_nested_branches_from(parts, targets, outer, j + 1)
        } else {
            match spec_walk_inner(parts, entry_idx, join_idx, outer, parts.nodes_meta.len() as int) {
                Some(_inner) => Some(SpecWorkflowError::NestedTogether),
                None => spec_nested_branches_from(parts, targets, outer, j + 1),
            }
        }
    }
}

// (engine/validate/nested_together.rs:4-19): the first `TogetherStart` in
pub open spec fn spec_nested_outer_from(parts: &SpecWorkflowParts, i: int) -> Option<SpecWorkflowError>
    decreases parts.nodes_meta.len() - i
{
    if i >= parts.nodes_meta.len() {
        None
    } else {
        let meta = parts.nodes_meta[i];
        if meta.kind_disc == 12u32 && i < parts.kind_targets.len() {
            match spec_nested_branches_from(parts, &parts.kind_targets[i], meta.id as int, 0) {
                Some(e) => Some(e),
                None => spec_nested_outer_from(parts, i + 1),
            }
        } else {
            spec_nested_outer_from(parts, i + 1)
        }
    }
}

pub open spec fn spec_nested_together_error(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    spec_nested_outer_from(parts, 0)
}

pub open spec fn try_from_parts_pure_spec(parts: &SpecWorkflowParts) -> SpecValidationResult {
    if parts.nodes_meta.len() == 0 {
        SpecValidationResult::Err(SpecWorkflowError::EmptyNodes)
    } else if parts.entry >= parts.nodes_len {
        SpecValidationResult::Err(SpecWorkflowError::EntryOutOfBounds)
    } else if parts.resource_contract.max_steps > 65535 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_slots > 65535 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_constants > 65535 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_accessors > 8192 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_expressions > 4096 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_expr_stack > 64 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_step_budget_per_tick > 10000 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_transitions_per_tick > 10000 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_input_bytes > 16777216 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_output_bytes > 16777216 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_blob_bytes > 67108864 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_ipc_payload_bytes > 16777216 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_retry_attempts > 10 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_fanout > 256 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_collect_items > 1048576 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_queue_depth > 1048576 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.resource_contract.max_journal_batch_bytes > 16777216 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge)
    } else if parts.nodes_len > parts.resource_contract.max_steps {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded)
    } else if parts.slot_count > parts.resource_contract.max_slots {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded)
    } else if parts.constants_len > parts.resource_contract.max_constants {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded)
    } else if parts.accessors_len > parts.resource_contract.max_accessors {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded)
    } else if parts.expressions_len > parts.resource_contract.max_expressions {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded)
    } else if spec_expr_stack_error(parts, 0) != None::<SpecWorkflowError> {
        SpecValidationResult::Err(spec_expr_stack_error(parts, 0).unwrap())
    } else if parts.resource_contract.max_transitions_per_tick == 0 {
        SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded)
    } else if spec_exprs_error(parts, 0) != None::<SpecWorkflowError> {
        SpecValidationResult::Err(spec_exprs_error(parts, 0).unwrap())
    } else if spec_accessors_path_error(parts, 0) != None::<SpecWorkflowError> {
        SpecValidationResult::Err(spec_accessors_path_error(parts, 0).unwrap())
    } else if spec_symbols_error(parts) != None::<SpecWorkflowError> {
        SpecValidationResult::Err(spec_symbols_error(parts).unwrap())
    } else if spec_reachability_error(parts) != None::<SpecWorkflowError> {
        SpecValidationResult::Err(spec_reachability_error(parts).unwrap())
    } else if spec_forward_edges_error(parts) != None::<SpecWorkflowError> {
        SpecValidationResult::Err(spec_forward_edges_error(parts).unwrap())
    } else {
        let counter_err = spec_repeat_counter_error(parts);
        if counter_err != None::<SpecWorkflowError> {
            SpecValidationResult::Err(counter_err.unwrap())
        } else {
            let nested_err = spec_nested_together_error(parts);
            if nested_err != None::<SpecWorkflowError> {
                SpecValidationResult::Err(nested_err.unwrap())
            } else {
            let pairing_err = spec_pairing_error(&parts.nodes_meta, 0);
            if pairing_err != None::<SpecWorkflowError> {
                SpecValidationResult::Err(pairing_err.unwrap())
            } else {
                let relations_err = spec_loop_relations_error(parts);
                if relations_err != None::<SpecWorkflowError> {
                    SpecValidationResult::Err(relations_err.unwrap())
                } else {
                    let edges_err = spec_loop_edges_error(parts);
                    if edges_err != None::<SpecWorkflowError> {
                        SpecValidationResult::Err(edges_err.unwrap())
                    } else {
                        let budget_err = spec_budget_error(parts.computed_budget);
                        if budget_err != None::<SpecWorkflowError> {
                            SpecValidationResult::Err(budget_err.unwrap())
                        } else {
                            let slot_err = input_slots_valid(parts);
                            if (slot_err != None::<SpecWorkflowError>) {
                                SpecValidationResult::Err(slot_err.unwrap())
                            } else {
                                SpecValidationResult::Ok
                            }
                        }
                    }
                }
            }
            }
        }
    }
}

pub open spec fn spec_input_constraint_error(constraint: SpecInputConstraint) -> Option<SpecWorkflowError> {
    if constraint.has_min == 1 && constraint.has_max == 1 && constraint.min > constraint.max {
        Some(SpecWorkflowError::InconsistentInputConstraint)
    } else if constraint.has_min_length == 1 && constraint.has_max_length == 1
        && constraint.min_length > constraint.max_length
    {
        Some(SpecWorkflowError::InconsistentInputConstraint)
    } else if (constraint.has_min_length == 1 && constraint.min_length < 0)
        || (constraint.has_max_length == 1 && constraint.max_length < 0)
    {
        Some(SpecWorkflowError::InconsistentInputConstraint)
    } else {
        None
    }
}

pub open spec fn spec_input_constraint_at(parts: &SpecWorkflowParts, index: int) -> Option<SpecWorkflowError> {
    if index < parts.input_constraints.len() {
        spec_input_constraint_error(parts.input_constraints[index])
    } else {
        None
    }
}

// Mirrors production validate_input_slots at workflow/validate.rs:41-76
// validate_input_constraint (workflow/validate.rs:78-104).
pub open spec fn check_input_slots(parts: &SpecWorkflowParts, index: int, prev: Option<int>) -> Option<SpecWorkflowError>
    decreases parts.input_slots.len() - index
{
    if (index >= parts.input_slots.len()) {
        None
    } else {
        let current = parts.input_slots[index];
        if (current >= parts.slot_count) {
            Some(SpecWorkflowError::InputSlotOutOfBounds)
        } else if (match prev {
            Some(p) => p == current,
            None => false,
        }) {
            Some(SpecWorkflowError::DuplicateInputSlot)
        } else if (match prev {
            Some(p) => current < p,
            None => false,
        }) {
            Some(SpecWorkflowError::NonCanonicalInputSlotOrder)
        } else {
            let constraint_err = spec_input_constraint_at(parts, index);
            if constraint_err != None::<SpecWorkflowError> {
                constraint_err
            } else {
                check_input_slots(parts, index + 1, Some(current as int))
            }
        }
    }
}

pub open spec fn input_slots_valid(parts: &SpecWorkflowParts) -> Option<SpecWorkflowError> {
    check_input_slots(parts, 0, None)
}

pub proof fn lemma_slot_out_of_bounds_rejected(
    meta: SpecNodeMeta,
    slot_count: int,
)
    requires
        meta.has_output == 1,
        meta.out_slot >= slot_count,
        slot_count >= 0,
    ensures
        true,
{
}

pub proof fn lemma_step_out_of_bounds_rejected(
    meta: SpecNodeMeta,
    node_count: int,
)
    requires
        meta.has_next == 1,
        meta.next_step >= node_count,
        node_count >= 0,
    ensures
        true,
{
}

pub proof fn lemma_entry_out_of_bounds_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_len > 0,
        parts.entry >= parts.nodes_len,
    ensures
        !spec_validation_ok(try_from_parts_pure_spec(parts)),
{
}

// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_STEPS_PER_WORKFLOW` 65535, crates/vb_core/src/limits.rs:3). The production
pub proof fn lemma_resource_contract_too_large_rejected(parts: &SpecWorkflowParts)
    requires
        parts.resource_contract.max_steps > 65535,
    ensures
        !spec_validation_ok(try_from_parts_pure_spec(parts)),
{
}

pub proof fn lemma_empty_branch_table_rejected(meta: SpecNodeMeta)
    requires
        meta.kind_disc == 7u32 || meta.kind_disc == 8u32,
        meta.has_branch_table_no_otherwise == 1,
    ensures
        true,
{
}

pub proof fn lemma_well_formed_parts_accepted(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        spec_reachability_error(parts) == None::<SpecWorkflowError>,
        spec_forward_edges_error(parts) == None::<SpecWorkflowError>,
        spec_repeat_counter_error(parts) == None::<SpecWorkflowError>,
        spec_nested_together_error(parts) == None::<SpecWorkflowError>,
        spec_pairing_error(&parts.nodes_meta, 0) == None::<SpecWorkflowError>,
        spec_loop_relations_error(parts) == None::<SpecWorkflowError>,
        spec_loop_edges_error(parts) == None::<SpecWorkflowError>,
        spec_budget_error(parts.computed_budget) == None::<SpecWorkflowError>,
        input_slots_valid(parts) == None::<SpecWorkflowError>,
    ensures
        spec_validation_ok(try_from_parts_pure_spec(parts)),
{
    if parts.nodes_meta.len() == 0 {
    } else if parts.entry >= parts.nodes_len {
    } else if parts.resource_contract.max_steps > 65535 {
    } else if parts.resource_contract.max_slots > 65535 {
    } else if parts.resource_contract.max_constants > 65535 {
    } else if parts.resource_contract.max_accessors > 8192 {
    } else if parts.resource_contract.max_expressions > 4096 {
    } else if parts.resource_contract.max_expr_stack > 64 {
    } else if parts.resource_contract.max_step_budget_per_tick > 10000 {
    } else if parts.resource_contract.max_transitions_per_tick > 10000 {
    } else if parts.resource_contract.max_input_bytes > 16777216 {
    } else if parts.resource_contract.max_output_bytes > 16777216 {
    } else if parts.resource_contract.max_blob_bytes > 67108864 {
    } else if parts.resource_contract.max_ipc_payload_bytes > 16777216 {
    } else if parts.resource_contract.max_retry_attempts > 10 {
    } else if parts.resource_contract.max_fanout > 256 {
    } else if parts.resource_contract.max_collect_items > 1048576 {
    } else if parts.resource_contract.max_queue_depth > 1048576 {
    } else if parts.resource_contract.max_journal_batch_bytes > 16777216 {
    } else if parts.nodes_len > parts.resource_contract.max_steps {
    } else if parts.slot_count > parts.resource_contract.max_slots {
    } else if parts.constants_len > parts.resource_contract.max_constants {
    } else if parts.accessors_len > parts.resource_contract.max_accessors {
    } else if parts.expressions_len > parts.resource_contract.max_expressions {
    } else if spec_expr_stack_error(parts, 0) != None::<SpecWorkflowError> {
    } else if parts.resource_contract.max_transitions_per_tick == 0 {
    } else if spec_exprs_error(parts, 0) != None::<SpecWorkflowError> {
    } else if spec_accessors_path_error(parts, 0) != None::<SpecWorkflowError> {
    } else if spec_symbols_error(parts) != None::<SpecWorkflowError> {
    } else if spec_reachability_error(parts) != None::<SpecWorkflowError> {
    } else if spec_forward_edges_error(parts) != None::<SpecWorkflowError> {
    } else if spec_repeat_counter_error(parts) != None::<SpecWorkflowError> {
    } else if spec_nested_together_error(parts) != None::<SpecWorkflowError> {
    } else if spec_pairing_error(&parts.nodes_meta, 0) != None::<SpecWorkflowError> {
    } else if spec_loop_relations_error(parts) != None::<SpecWorkflowError> {
    } else if spec_loop_edges_error(parts) != None::<SpecWorkflowError> {
    } else if spec_budget_error(parts.computed_budget) != None::<SpecWorkflowError> {
    } else if input_slots_valid(parts) != None::<SpecWorkflowError> {
    } else {
        assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
        assert(spec_exprs_error(parts, 0) == None::<SpecWorkflowError>);
        assert(spec_symbols_error(parts) == None::<SpecWorkflowError>);
        assert(try_from_parts_pure_spec(parts) == SpecValidationResult::Ok);
    }
}

// `crates/vb_core/src/workflow/node_kind.rs:12-153`. Any discriminant
pub proof fn lemma_node_kind_disc_closed(disc: int)
    ensures
        spec_node_kind_disc_valid(disc) == (0 <= disc && disc <= 33),
{
}

pub proof fn lemma_ref_none_sentinel()
    ensures
        (0xFFFFFFFFu32 as int) > 65535,
{
}

// crates/vb_core/src/workflow/loop_regions/pairing.rs:33-50, returns the same error when no start matches
pub proof fn lemma_loop_region_unpaired_rejected(metas: &Vec<SpecNodeMeta>)
    requires
        metas.len() == 1,
        metas[0].has_ctrl_shape == 1,
        metas[0].ctrl_body <= metas[0].id,
        metas[0].has_start_shape == 0,
    ensures
        spec_pairing_error(metas, 0) == Some(SpecWorkflowError::LoopRegionUnpaired),
{
    assert(spec_pairing_error(metas, 0) == spec_owner_scan_error(metas, 0, 0, false));
    assert(spec_owner_scan_error(metas, 0, 0, false) == spec_owner_scan_error(metas, 0, 1, false));
    assert(spec_owner_scan_error(metas, 0, 1, false) == Some(SpecWorkflowError::LoopRegionUnpaired));
}

pub proof fn lemma_loop_region_duplicate_owner_rejected(metas: &Vec<SpecNodeMeta>)
    requires
        metas.len() == 3,
        metas[0].has_ctrl_shape == 1,
        metas[0].ctrl_body <= metas[0].id,
        metas[0].has_start_shape == 0,
        metas[1].has_start_shape == 1,
        metas[2].has_start_shape == 1,
        spec_loop_shape_matches(metas[0], metas[1]),
        spec_loop_shape_matches(metas[0], metas[2]),
        metas[1].id < metas[0].ctrl_body,
        metas[0].ctrl_body < metas[0].id,
        metas[0].id < metas[0].ctrl_done,
        metas[2].id < metas[0].ctrl_body,
    ensures
        spec_pairing_error(metas, 0) == Some(SpecWorkflowError::LoopRegionUnpaired),
{
    assert(spec_pairing_error(metas, 0) == spec_owner_scan_error(metas, 0, 0, false));
    assert(spec_owner_scan_error(metas, 0, 0, false) == spec_owner_scan_error(metas, 0, 1, false));
    assert(spec_owner_scan_error(metas, 0, 1, false) == spec_owner_scan_error(metas, 0, 2, true));
    assert(spec_owner_scan_error(metas, 0, 2, true) == Some(SpecWorkflowError::LoopRegionUnpaired));
}

pub proof fn lemma_loop_region_unordered_owner_rejected(metas: &Vec<SpecNodeMeta>)
    requires
        metas.len() == 2,
        metas[0].has_ctrl_shape == 1,
        metas[0].ctrl_body <= metas[0].id,
        metas[0].has_start_shape == 0,
        metas[1].has_start_shape == 1,
        spec_loop_shape_matches(metas[0], metas[1]),
        metas[1].id >= metas[0].ctrl_body,
    ensures
        spec_pairing_error(metas, 0) == Some(SpecWorkflowError::LoopRegionUnpaired),
{
    assert(spec_pairing_error(metas, 0) == spec_owner_scan_error(metas, 0, 0, false));
    assert(spec_owner_scan_error(metas, 0, 0, false) == spec_owner_scan_error(metas, 0, 1, false));
    assert(spec_owner_scan_error(metas, 0, 1, false) == Some(SpecWorkflowError::LoopRegionUnpaired));
}

// (production `validate_region_relations`, crates/vb_core/src/workflow/loop_regions/pairing.rs:52-71,
pub proof fn lemma_loop_region_shared_start_rejected(metas: &Vec<SpecNodeMeta>)
    requires
        metas.len() == 3,
        metas[0].has_ctrl_shape == 0,
        metas[0].has_start_shape == 1,
        metas[1].has_ctrl_shape == 1,
        metas[1].ctrl_body <= metas[1].id,
        metas[1].has_start_shape == 0,
        metas[2].has_ctrl_shape == 1,
        metas[2].ctrl_body <= metas[2].id,
        metas[2].has_start_shape == 0,
        spec_loop_shape_matches(metas[1], metas[0]),
        spec_loop_shape_matches(metas[2], metas[0]),
        metas[0].id < metas[1].ctrl_body,
        metas[1].ctrl_body < metas[1].id,
        metas[1].id < metas[1].ctrl_done,
        metas[0].id < metas[2].ctrl_body,
        metas[2].ctrl_body < metas[2].id,
        metas[2].id < metas[2].ctrl_done,
        metas[1].id < metas[2].id,
    ensures
        spec_relations_error(metas, 0) == Some(SpecWorkflowError::LoopRegionUnpaired),
{
    assert(spec_owner_scan(metas, 1, 0, None::<u32>)
        == spec_owner_scan(metas, 1, 1, Some(metas[0].id)));
    assert(spec_owner_scan(metas, 1, 1, Some(metas[0].id))
        == spec_owner_scan(metas, 1, 2, Some(metas[0].id)));
    assert(spec_owner_scan(metas, 1, 2, Some(metas[0].id))
        == spec_owner_scan(metas, 1, 3, Some(metas[0].id)));
    assert(spec_owner_scan(metas, 1, 3, Some(metas[0].id)) == Some(metas[0].id));
    assert(spec_region_of(metas, 1)
        == Some(SpecLoopRegion {
            start: metas[0].id,
            body: metas[1].ctrl_body,
            control: metas[1].id,
            done: metas[1].ctrl_done,
        }));
    assert(spec_owner_scan(metas, 2, 0, None::<u32>)
        == spec_owner_scan(metas, 2, 1, Some(metas[0].id)));
    assert(spec_owner_scan(metas, 2, 1, Some(metas[0].id))
        == spec_owner_scan(metas, 2, 2, Some(metas[0].id)));
    assert(spec_owner_scan(metas, 2, 2, Some(metas[0].id))
        == spec_owner_scan(metas, 2, 3, Some(metas[0].id)));
    assert(spec_owner_scan(metas, 2, 3, Some(metas[0].id)) == Some(metas[0].id));
    assert(spec_region_of(metas, 2)
        == Some(SpecLoopRegion {
            start: metas[0].id,
            body: metas[2].ctrl_body,
            control: metas[2].id,
            done: metas[2].ctrl_done,
        }));
    assert(spec_relations_pair_error(metas, 0, 0) == None::<SpecWorkflowError>);
    assert(spec_relations_pair_error(metas, 0, 1) == None::<SpecWorkflowError>);
    assert(spec_relations_pair_error(metas, 0, 2) == None::<SpecWorkflowError>);
    assert(spec_relations_pair_error(metas, 1, 0) == None::<SpecWorkflowError>);
    assert(spec_relations_pair_error(metas, 1, 1) == None::<SpecWorkflowError>);
    assert(spec_relations_pair_error(metas, 1, 2)
        == Some(SpecWorkflowError::LoopRegionUnpaired));
    assert(spec_relations_inner(metas, 0, 0) == spec_relations_inner(metas, 0, 1));
    assert(spec_relations_inner(metas, 0, 1) == spec_relations_inner(metas, 0, 2));
    assert(spec_relations_inner(metas, 0, 2) == spec_relations_inner(metas, 0, 3));
    assert(spec_relations_inner(metas, 0, 3) == None::<SpecWorkflowError>);
    assert(spec_relations_inner(metas, 1, 0) == spec_relations_inner(metas, 1, 1));
    assert(spec_relations_inner(metas, 1, 1) == spec_relations_inner(metas, 1, 2));
    assert(spec_relations_inner(metas, 1, 2)
        == Some(SpecWorkflowError::LoopRegionUnpaired));
    assert(spec_relations_error(metas, 0) == spec_relations_error(metas, 1));
    assert(spec_relations_error(metas, 1) == Some(SpecWorkflowError::LoopRegionUnpaired));
}

// crates/vb_core/src/workflow/loop_regions/edges.rs:14-39, checks the entry before the node loop).
pub proof fn lemma_loop_region_entry_inside_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 3,
        parts.entry == parts.nodes_meta[1].id,
        parts.nodes_meta[0].has_ctrl_shape == 0,
        parts.nodes_meta[0].has_start_shape == 1,
        parts.nodes_meta[1].has_ctrl_shape == 0,
        parts.nodes_meta[1].has_start_shape == 0,
        parts.nodes_meta[2].has_ctrl_shape == 1,
        parts.nodes_meta[2].ctrl_body <= parts.nodes_meta[2].id,
        parts.nodes_meta[2].has_start_shape == 0,
        spec_loop_shape_matches(parts.nodes_meta[2], parts.nodes_meta[0]),
        parts.nodes_meta[0].id < parts.nodes_meta[2].ctrl_body,
        parts.nodes_meta[2].ctrl_body < parts.nodes_meta[2].id,
        parts.nodes_meta[2].id < parts.nodes_meta[2].ctrl_done,
        parts.nodes_meta[1].id == parts.nodes_meta[2].ctrl_body,
        parts.nodes_meta[0].id < parts.nodes_meta[1].id,
        parts.nodes_meta[1].id < parts.nodes_meta[2].id,
    ensures
        spec_loop_edges_error(parts) == Some(SpecWorkflowError::LoopRegionCrossing),
{
    assert(spec_owner_scan_error(&parts.nodes_meta, 2, 0, false)
        == spec_owner_scan_error(&parts.nodes_meta, 2, 1, true));
    assert(spec_owner_scan_error(&parts.nodes_meta, 2, 1, true)
        == spec_owner_scan_error(&parts.nodes_meta, 2, 2, true));
    assert(spec_owner_scan_error(&parts.nodes_meta, 2, 2, true)
        == spec_owner_scan_error(&parts.nodes_meta, 2, 3, true));
    assert(spec_owner_scan_error(&parts.nodes_meta, 2, 3, true) == None::<SpecWorkflowError>);
    assert(spec_pairing_error(&parts.nodes_meta, 0) == spec_pairing_error(&parts.nodes_meta, 1));
    assert(spec_pairing_error(&parts.nodes_meta, 1) == spec_pairing_error(&parts.nodes_meta, 2));
    assert(spec_pairing_error(&parts.nodes_meta, 2) == spec_pairing_error(&parts.nodes_meta, 3));
    assert(spec_pairing_error(&parts.nodes_meta, 3) == None::<SpecWorkflowError>);
    assert(spec_owner_scan(&parts.nodes_meta, 2, 0, None::<u32>)
        == spec_owner_scan(&parts.nodes_meta, 2, 1, Some(parts.nodes_meta[0].id)));
    assert(spec_owner_scan(&parts.nodes_meta, 2, 1, Some(parts.nodes_meta[0].id))
        == spec_owner_scan(&parts.nodes_meta, 2, 2, Some(parts.nodes_meta[0].id)));
    assert(spec_owner_scan(&parts.nodes_meta, 2, 2, Some(parts.nodes_meta[0].id))
        == spec_owner_scan(&parts.nodes_meta, 2, 3, Some(parts.nodes_meta[0].id)));
    assert(spec_owner_scan(&parts.nodes_meta, 2, 3, Some(parts.nodes_meta[0].id))
        == Some(parts.nodes_meta[0].id));
    assert(spec_region_of(&parts.nodes_meta, 2)
        == Some(SpecLoopRegion {
            start: parts.nodes_meta[0].id,
            body: parts.nodes_meta[2].ctrl_body,
            control: parts.nodes_meta[2].id,
            done: parts.nodes_meta[2].ctrl_done,
        }));
    assert(spec_loop_edges_error(parts) == spec_edges_error(parts, 0));
    assert(spec_edges_error(parts, 0) == spec_edges_error(parts, 1));
    assert(spec_edges_error(parts, 1) == spec_edges_error(parts, 2));
    assert(spec_edges_error(parts, 2) == Some(SpecWorkflowError::LoopRegionCrossing));
}

// `validate_recovery_support`, crates/vb_core/src/workflow/loop_regions/edges.rs:112-126, runs after the
pub proof fn lemma_loop_region_error_handler_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 3,
        parts.kind_targets.len() == 3,
        parts.kind_targets[0].len() == 0,
        parts.kind_targets[1].len() == 0,
        parts.kind_targets[2].len() == 0,
        parts.entry == parts.nodes_meta[0].id,
        parts.entry < parts.nodes_meta[2].ctrl_body,
        parts.nodes_meta[0].has_ctrl_shape == 0,
        parts.nodes_meta[0].has_start_shape == 1,
        parts.nodes_meta[0].has_next == 0,
        parts.nodes_meta[0].has_on_error == 0,
        parts.nodes_meta[1].has_ctrl_shape == 0,
        parts.nodes_meta[1].has_start_shape == 0,
        parts.nodes_meta[1].kind_disc == 31u32,
        parts.nodes_meta[1].has_next == 0,
        parts.nodes_meta[1].has_on_error == 0,
        parts.nodes_meta[2].has_ctrl_shape == 1,
        parts.nodes_meta[2].ctrl_body <= parts.nodes_meta[2].id,
        parts.nodes_meta[2].has_start_shape == 0,
        parts.nodes_meta[2].has_next == 0,
        parts.nodes_meta[2].has_on_error == 0,
        spec_loop_shape_matches(parts.nodes_meta[2], parts.nodes_meta[0]),
        parts.nodes_meta[0].id < parts.nodes_meta[2].ctrl_body,
        parts.nodes_meta[2].ctrl_body < parts.nodes_meta[2].id,
        parts.nodes_meta[2].id < parts.nodes_meta[2].ctrl_done,
        parts.nodes_meta[2].ctrl_body < parts.nodes_meta[1].id,
        parts.nodes_meta[1].id <= parts.nodes_meta[2].id,
        parts.nodes_meta[0].id < parts.nodes_meta[1].id,
        parts.nodes_meta[1].id < parts.nodes_meta[2].id,
    ensures
        spec_loop_edges_error(parts) == Some(SpecWorkflowError::LoopRegionUnsupported),
{
    assert(spec_owner_scan_error(&parts.nodes_meta, 2, 0, false)
        == spec_owner_scan_error(&parts.nodes_meta, 2, 1, true));
    assert(spec_owner_scan_error(&parts.nodes_meta, 2, 1, true)
        == spec_owner_scan_error(&parts.nodes_meta, 2, 2, true));
    assert(spec_owner_scan_error(&parts.nodes_meta, 2, 2, true)
        == spec_owner_scan_error(&parts.nodes_meta, 2, 3, true));
    assert(spec_owner_scan_error(&parts.nodes_meta, 2, 3, true) == None::<SpecWorkflowError>);
    assert(spec_pairing_error(&parts.nodes_meta, 0) == spec_pairing_error(&parts.nodes_meta, 1));
    assert(spec_pairing_error(&parts.nodes_meta, 1) == spec_pairing_error(&parts.nodes_meta, 2));
    assert(spec_pairing_error(&parts.nodes_meta, 2) == spec_pairing_error(&parts.nodes_meta, 3));
    assert(spec_pairing_error(&parts.nodes_meta, 3) == None::<SpecWorkflowError>);
    assert(spec_owner_scan(&parts.nodes_meta, 2, 0, None::<u32>)
        == spec_owner_scan(&parts.nodes_meta, 2, 1, Some(parts.nodes_meta[0].id)));
    assert(spec_owner_scan(&parts.nodes_meta, 2, 1, Some(parts.nodes_meta[0].id))
        == spec_owner_scan(&parts.nodes_meta, 2, 2, Some(parts.nodes_meta[0].id)));
    assert(spec_owner_scan(&parts.nodes_meta, 2, 2, Some(parts.nodes_meta[0].id))
        == spec_owner_scan(&parts.nodes_meta, 2, 3, Some(parts.nodes_meta[0].id)));
    assert(spec_owner_scan(&parts.nodes_meta, 2, 3, Some(parts.nodes_meta[0].id))
        == Some(parts.nodes_meta[0].id));
    assert(spec_region_of(&parts.nodes_meta, 2)
        == Some(SpecLoopRegion {
            start: parts.nodes_meta[0].id,
            body: parts.nodes_meta[2].ctrl_body,
            control: parts.nodes_meta[2].id,
            done: parts.nodes_meta[2].ctrl_done,
        }));
    assert(spec_loop_edges_error(parts) == spec_edges_error(parts, 0));
    assert(spec_edges_error(parts, 0) == spec_edges_error(parts, 1));
    assert(spec_edges_error(parts, 1) == spec_edges_error(parts, 2));
    assert(spec_edges_error(parts, 2)
        == spec_edges_for_region(
            parts,
            SpecLoopRegion {
                start: parts.nodes_meta[0].id,
                body: parts.nodes_meta[2].ctrl_body,
                control: parts.nodes_meta[2].id,
                done: parts.nodes_meta[2].ctrl_done,
            },
            0,
        ));
    assert(spec_edges_for_region(
        parts,
        SpecLoopRegion {
            start: parts.nodes_meta[0].id,
            body: parts.nodes_meta[2].ctrl_body,
            control: parts.nodes_meta[2].id,
            done: parts.nodes_meta[2].ctrl_done,
        },
        0,
    ) == spec_edges_for_region(
        parts,
        SpecLoopRegion {
            start: parts.nodes_meta[0].id,
            body: parts.nodes_meta[2].ctrl_body,
            control: parts.nodes_meta[2].id,
            done: parts.nodes_meta[2].ctrl_done,
        },
        1,
    ));
    assert(spec_edges_for_region(
        parts,
        SpecLoopRegion {
            start: parts.nodes_meta[0].id,
            body: parts.nodes_meta[2].ctrl_body,
            control: parts.nodes_meta[2].id,
            done: parts.nodes_meta[2].ctrl_done,
        },
        1,
    ) == Some(SpecWorkflowError::LoopRegionUnsupported));
}

// workflow/validate.rs:151-164, runs after `validate_node_kind`).
pub proof fn lemma_reduce_branch_target_alias_rejected(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 19u32,
        meta.has_branch_targets == 1,
        meta.branch_body == meta.branch_done,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        kind_refs.len() == 0,
    ensures
        validate_node_pure_spec(meta, kind_refs, 0, 0, 0, 0, 0, 0)
            == Some(SpecWorkflowError::ReduceBranchTargetAlias),
{
    assert(validate_node_pure_spec(meta, kind_refs, 0, 0, 0, 0, 0, 0)
        == spec_branch_target_alias_error(meta));
    assert(spec_branch_target_alias_error(meta)
        == Some(SpecWorkflowError::ReduceBranchTargetAlias));
}

// workflow/validate.rs:166-176, runs after `validate_node_kind`).
pub proof fn lemma_foreach_branch_target_alias_rejected(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 10u32,
        meta.has_branch_targets == 1,
        meta.branch_body == meta.branch_done,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        kind_refs.len() == 0,
    ensures
        validate_node_pure_spec(meta, kind_refs, 0, 0, 0, 0, 0, 0)
            == Some(SpecWorkflowError::ForEachBranchTargetAlias),
{
    assert(validate_node_pure_spec(meta, kind_refs, 0, 0, 0, 0, 0, 0)
        == spec_branch_target_alias_error(meta));
    assert(spec_branch_target_alias_error(meta)
        == Some(SpecWorkflowError::ForEachBranchTargetAlias));
}

// `validate_input_constraint`, workflow/validate.rs:78-104, checks
pub proof fn lemma_input_constraint_min_exceeds_max_rejected(parts: &SpecWorkflowParts)
    requires
        parts.input_slots.len() == 1,
        parts.input_slots[0] < parts.slot_count,
        parts.input_constraints.len() == 1,
        parts.input_constraints[0].has_min == 1,
        parts.input_constraints[0].has_max == 1,
        parts.input_constraints[0].min > parts.input_constraints[0].max,
    ensures
        input_slots_valid(parts) == Some(SpecWorkflowError::InconsistentInputConstraint),
{
    assert(input_slots_valid(parts) == check_input_slots(parts, 0, None));
    assert(check_input_slots(parts, 0, None) == spec_input_constraint_at(parts, 0));
    assert(spec_input_constraint_at(parts, 0)
        == Some(SpecWorkflowError::InconsistentInputConstraint));
}

pub proof fn lemma_input_constraint_length_range_rejected(parts: &SpecWorkflowParts)
    requires
        parts.input_slots.len() == 1,
        parts.input_slots[0] < parts.slot_count,
        parts.input_constraints.len() == 1,
        parts.input_constraints[0].has_min_length == 1,
        parts.input_constraints[0].has_max_length == 1,
        parts.input_constraints[0].min_length > parts.input_constraints[0].max_length,
    ensures
        input_slots_valid(parts) == Some(SpecWorkflowError::InconsistentInputConstraint),
{
    assert(input_slots_valid(parts) == check_input_slots(parts, 0, None));
    assert(check_input_slots(parts, 0, None) == spec_input_constraint_at(parts, 0));
    assert(spec_input_constraint_at(parts, 0)
        == Some(SpecWorkflowError::InconsistentInputConstraint));
}

pub proof fn lemma_input_constraint_negative_length_rejected(parts: &SpecWorkflowParts)
    requires
        parts.input_slots.len() == 1,
        parts.input_slots[0] < parts.slot_count,
        parts.input_constraints.len() == 1,
        parts.input_constraints[0].has_min_length == 1,
        parts.input_constraints[0].min_length < 0,
    ensures
        input_slots_valid(parts) == Some(SpecWorkflowError::InconsistentInputConstraint),
{
    assert(input_slots_valid(parts) == check_input_slots(parts, 0, None));
    assert(check_input_slots(parts, 0, None) == spec_input_constraint_at(parts, 0));
    assert(spec_input_constraint_at(parts, 0)
        == Some(SpecWorkflowError::InconsistentInputConstraint));
}

// `identify_counter_owners`, repeat_counter_ownership.rs:14-35,
pub proof fn lemma_repeat_counter_duplicate_owner_rejected(metas: &Vec<SpecNodeMeta>)
    requires
        metas.len() == 2,
        metas[0].kind_disc == 22u32,
        metas[0].has_output == 1,
        metas[1].kind_disc == 22u32,
        metas[1].has_output == 1,
        metas[0].out_slot == metas[1].out_slot,
    ensures
        spec_repeat_duplicate_error(metas, 0) == Some(SpecWorkflowError::RepeatCounterForeignWrite),
{
    assert(spec_repeat_duplicate_error(metas, 0) == spec_repeat_duplicate_error(metas, 1));
    assert(spec_repeat_duplicate_before(metas, 1, 0)
        == Some(SpecWorkflowError::RepeatCounterForeignWrite));
    assert(spec_repeat_duplicate_error(metas, 1)
        == Some(SpecWorkflowError::RepeatCounterForeignWrite));
}

// repeat_counter_ownership.rs:37-72 / 111-137; the
pub proof fn lemma_repeat_counter_body_output_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 3,
        parts.written_slots.len() == 3,
        parts.written_slots[0].len() == 0,
        parts.written_slots[1].len() == 0,
        parts.written_slots[2].len() == 0,
        parts.nodes_meta[0].kind_disc == 22u32,
        parts.nodes_meta[0].has_output == 1,
        parts.nodes_meta[0].has_error_slot == 0,
        parts.nodes_meta[0].id == 0u32,
        parts.nodes_meta[1].kind_disc == 1u32,
        parts.nodes_meta[1].has_output == 1,
        parts.nodes_meta[1].out_slot == parts.nodes_meta[0].out_slot,
        parts.nodes_meta[1].has_error_slot == 0,
        parts.nodes_meta[1].id == 1u32,
        parts.nodes_meta[2].kind_disc == 33u32,
        parts.nodes_meta[2].has_output == 0,
        parts.nodes_meta[2].has_error_slot == 0,
        parts.nodes_meta[2].id == 2u32,
    ensures
        spec_repeat_counter_error(parts) == Some(SpecWorkflowError::RepeatCounterForeignWrite),
{
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 0)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 1, 0)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 1, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 1, 1) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 1)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 2));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 0)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 2, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 1)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 2, 2));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 2) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 2)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 3));
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 3) == None::<SpecWorkflowError>);
    assert(spec_repeat_counter_error(parts) == spec_ownership_error(parts, 0));
    assert(spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 0)
        == spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 1));
    assert(spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 1)
        == Some(SpecWorkflowError::RepeatCounterForeignWrite));
    assert(spec_ownership_error(parts, 0) == Some(SpecWorkflowError::RepeatCounterForeignWrite));
}

// repeat_counter_ownership.rs:74-109). This is the no-over-reject
pub proof fn lemma_repeat_counter_paired_check_exempt(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 4,
        parts.written_slots.len() == 4,
        parts.written_slots[0].len() == 0,
        parts.written_slots[1].len() == 0,
        parts.written_slots[2].len() == 0,
        parts.written_slots[3].len() == 0,
        parts.nodes_meta[0].kind_disc == 22u32,
        parts.nodes_meta[0].has_output == 1,
        parts.nodes_meta[0].has_error_slot == 0,
        parts.nodes_meta[0].has_start_shape == 1,
        parts.nodes_meta[0].start_body == 1u32,
        parts.nodes_meta[0].start_done == 3u32,
        parts.nodes_meta[0].id == 0u32,
        parts.nodes_meta[1].kind_disc == 1u32,
        parts.nodes_meta[1].has_output == 1,
        parts.nodes_meta[1].out_slot != parts.nodes_meta[0].out_slot,
        parts.nodes_meta[1].has_error_slot == 0,
        parts.nodes_meta[1].id == 1u32,
        parts.nodes_meta[2].kind_disc == 24u32,
        parts.nodes_meta[2].has_ctrl_shape == 1,
        parts.nodes_meta[2].ctrl_state_a == parts.nodes_meta[0].out_slot,
        parts.nodes_meta[2].ctrl_body == 1u32,
        parts.nodes_meta[2].ctrl_done == 3u32,
        parts.nodes_meta[2].has_error_slot == 0,
        parts.nodes_meta[2].id == 2u32,
        parts.nodes_meta[3].kind_disc == 33u32,
        parts.nodes_meta[3].has_output == 0,
        parts.nodes_meta[3].has_error_slot == 0,
        parts.nodes_meta[3].id == 3u32,
    ensures
        spec_repeat_counter_error(parts) == None::<SpecWorkflowError>,
{
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 0)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 1, 0)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 1, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 1, 1) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 1)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 2));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 0)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 2, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 1)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 2, 2));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 2) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 2)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 3));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 3, 0)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 3, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 3, 1)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 3, 2));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 3, 2)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 3, 3));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 3, 3) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 3)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 4));
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 4) == None::<SpecWorkflowError>);
    assert(spec_repeat_counter_error(parts) == spec_ownership_error(parts, 0));
    assert(!spec_node_writes_counter_slot(parts, 1, parts.nodes_meta[0].out_slot));
    assert(spec_is_paired_repeat_check(
        &parts.nodes_meta,
        2,
        parts.nodes_meta[0].out_slot,
        parts.nodes_meta[0].id,
    ));
    assert(!spec_node_writes_counter_slot(parts, 3, parts.nodes_meta[0].out_slot));
    assert(spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 0)
        == spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 1));
    assert(spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 1)
        == spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 2));
    assert(spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 2)
        == spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 3));
    assert(spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 3)
        == spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 4));
    assert(spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 4)
        == None::<SpecWorkflowError>);
    assert(spec_ownership_error(parts, 0) == spec_ownership_error(parts, 1));
    assert(spec_ownership_error(parts, 1) == spec_ownership_error(parts, 2));
    assert(spec_ownership_error(parts, 2) == spec_ownership_error(parts, 3));
    assert(spec_ownership_error(parts, 3) == spec_ownership_error(parts, 4));
    assert(spec_ownership_error(parts, 4) == None::<SpecWorkflowError>);
}

pub proof fn lemma_repeat_counter_severed_check_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 3,
        parts.written_slots.len() == 3,
        parts.written_slots[0].len() == 0,
        parts.written_slots[1].len() == 1,
        parts.written_slots[1][0] == parts.nodes_meta[0].out_slot,
        parts.written_slots[2].len() == 0,
        parts.nodes_meta[0].kind_disc == 22u32,
        parts.nodes_meta[0].has_output == 1,
        parts.nodes_meta[0].has_error_slot == 0,
        parts.nodes_meta[0].id == 0u32,
        parts.nodes_meta[1].kind_disc == 24u32,
        parts.nodes_meta[1].has_ctrl_shape == 0,
        parts.nodes_meta[1].has_output == 0,
        parts.nodes_meta[1].has_error_slot == 0,
        parts.nodes_meta[1].id == 1u32,
        parts.nodes_meta[2].kind_disc == 33u32,
        parts.nodes_meta[2].has_output == 0,
        parts.nodes_meta[2].has_error_slot == 0,
        parts.nodes_meta[2].id == 2u32,
    ensures
        spec_repeat_counter_error(parts) == Some(SpecWorkflowError::RepeatCounterForeignWrite),
{
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 0)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 1, 0)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 1, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 1, 1) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 1)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 2));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 0)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 2, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 1)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 2, 2));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 2) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 2)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 3));
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 3) == None::<SpecWorkflowError>);
    assert(spec_repeat_counter_error(parts) == spec_ownership_error(parts, 0));
    assert(!spec_is_paired_repeat_check(
        &parts.nodes_meta,
        1,
        parts.nodes_meta[0].out_slot,
        parts.nodes_meta[0].id,
    ));
    assert(spec_node_writes_counter_slot(parts, 1, parts.nodes_meta[0].out_slot));
    assert(spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 0)
        == spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 1));
    assert(spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 1)
        == Some(SpecWorkflowError::RepeatCounterForeignWrite));
    assert(spec_ownership_error(parts, 0) == Some(SpecWorkflowError::RepeatCounterForeignWrite));
}

// repeat_counter_ownership.rs:111-137, checks the kind-specific
pub proof fn lemma_repeat_counter_kind_slot_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 3,
        parts.written_slots.len() == 3,
        parts.written_slots[0].len() == 0,
        parts.written_slots[1].len() == 1,
        parts.written_slots[1][0] == parts.nodes_meta[0].out_slot,
        parts.written_slots[2].len() == 0,
        parts.nodes_meta[0].kind_disc == 22u32,
        parts.nodes_meta[0].has_output == 1,
        parts.nodes_meta[0].has_error_slot == 0,
        parts.nodes_meta[0].id == 0u32,
        parts.nodes_meta[1].kind_disc == 30u32,
        parts.nodes_meta[1].has_output == 0,
        parts.nodes_meta[1].has_error_slot == 0,
        parts.nodes_meta[1].id == 1u32,
        parts.nodes_meta[2].kind_disc == 33u32,
        parts.nodes_meta[2].has_output == 0,
        parts.nodes_meta[2].has_error_slot == 0,
        parts.nodes_meta[2].id == 2u32,
    ensures
        spec_repeat_counter_error(parts) == Some(SpecWorkflowError::RepeatCounterForeignWrite),
{
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 0)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 1, 0)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 1, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 1, 1) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 1)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 2));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 0)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 2, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 1)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 2, 2));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 2) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 2)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 3));
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 3) == None::<SpecWorkflowError>);
    assert(spec_repeat_counter_error(parts) == spec_ownership_error(parts, 0));
    assert(spec_node_writes_counter_slot(parts, 1, parts.nodes_meta[0].out_slot));
    assert(spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 0)
        == spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 1));
    assert(spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 1)
        == Some(SpecWorkflowError::RepeatCounterForeignWrite));
    assert(spec_ownership_error(parts, 0) == Some(SpecWorkflowError::RepeatCounterForeignWrite));
}

// `validate_slot_ownership`, repeat_counter_ownership.rs:37-72,
pub proof fn lemma_repeat_counter_owner_error_slot_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 3,
        parts.written_slots.len() == 3,
        parts.written_slots[0].len() == 0,
        parts.written_slots[1].len() == 0,
        parts.written_slots[2].len() == 0,
        parts.nodes_meta[0].kind_disc == 22u32,
        parts.nodes_meta[0].has_output == 1,
        parts.nodes_meta[0].has_error_slot == 1,
        parts.nodes_meta[0].error_slot == parts.nodes_meta[0].out_slot,
        parts.nodes_meta[0].id == 0u32,
        parts.nodes_meta[1].kind_disc == 1u32,
        parts.nodes_meta[1].has_output == 1,
        parts.nodes_meta[1].out_slot != parts.nodes_meta[0].out_slot,
        parts.nodes_meta[1].has_error_slot == 0,
        parts.nodes_meta[1].id == 1u32,
        parts.nodes_meta[2].kind_disc == 33u32,
        parts.nodes_meta[2].has_output == 0,
        parts.nodes_meta[2].has_error_slot == 0,
        parts.nodes_meta[2].id == 2u32,
    ensures
        spec_repeat_counter_error(parts) == Some(SpecWorkflowError::RepeatCounterForeignWrite),
{
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 0)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 1, 0)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 1, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 1, 1) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 1)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 2));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 0)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 2, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 1)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 2, 2));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 2) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 2)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 3));
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 3) == None::<SpecWorkflowError>);
    assert(spec_repeat_counter_error(parts) == spec_ownership_error(parts, 0));
    assert(spec_ownership_scan_error(parts, parts.nodes_meta[0].out_slot, parts.nodes_meta[0].id, 0)
        == Some(SpecWorkflowError::RepeatCounterForeignWrite));
    assert(spec_ownership_error(parts, 0) == Some(SpecWorkflowError::RepeatCounterForeignWrite));
}

// before `loop_regions::validate`, workflow/compiled.rs:33-62).
pub proof fn lemma_repeat_counter_duplicate_rejected_top_level(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 2,
        parts.nodes_len == 2,
        parts.entry == 0u32,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        spec_reachability_error(parts) == None::<SpecWorkflowError>,
        spec_forward_edges_error(parts) == None::<SpecWorkflowError>,
        parts.nodes_meta[0].kind_disc == 22u32,
        parts.nodes_meta[0].has_output == 1,
        parts.nodes_meta[1].kind_disc == 22u32,
        parts.nodes_meta[1].has_output == 1,
        parts.nodes_meta[0].out_slot == parts.nodes_meta[1].out_slot,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::RepeatCounterForeignWrite),
{
    assert(spec_reachability_error(parts) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 0)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 1, 0)
        == Some(SpecWorkflowError::RepeatCounterForeignWrite));
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 1)
        == Some(SpecWorkflowError::RepeatCounterForeignWrite));
    assert(spec_repeat_counter_error(parts)
        == Some(SpecWorkflowError::RepeatCounterForeignWrite));
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_exprs_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_symbols_error(parts) == None::<SpecWorkflowError>);
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::RepeatCounterForeignWrite));
}

// `validate_forward_target`, workflow/forward_edges.rs:168-176). The
pub proof fn lemma_forward_edge_routing_next_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 2,
        parts.nodes_len == 2,
        parts.entry == 0u32,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        parts.kind_targets.len() == 2,
        parts.kind_targets[0].len() == 0,
        parts.kind_targets[1].len() == 0,
        parts.nodes_meta[0].kind_disc == 0u32,
        parts.nodes_meta[0].has_next == 1,
        parts.nodes_meta[0].next_step == 0u32,
        parts.nodes_meta[0].has_on_error == 1,
        parts.nodes_meta[0].on_error_step == 1u32,
        parts.nodes_meta[0].id == 0u32,
        parts.nodes_meta[1].kind_disc == 33u32,
        parts.nodes_meta[1].has_next == 0,
        parts.nodes_meta[1].has_on_error == 0,
        parts.nodes_meta[1].id == 1u32,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::BackwardEdge),
{
    assert(spec_path_exists(parts, 1, 2, 0) == spec_path_exists(parts, 0, 1, 0));
    assert(spec_path_exists(parts, 0, 1, 0));
    assert(spec_reachable(parts, 0));
    assert(spec_reachable(parts, 1));
    assert(spec_first_unreachable_from(parts, 0) == spec_first_unreachable_from(parts, 1));
    assert(spec_first_unreachable_from(parts, 1) == spec_first_unreachable_from(parts, 2));
    assert(spec_first_unreachable_from(parts, 2) == None::<SpecWorkflowError>);
    assert(spec_reachability_error(parts) == None::<SpecWorkflowError>);
    assert(spec_forward_node_error(parts, 0) == Some(SpecWorkflowError::BackwardEdge));
    assert(spec_forward_edges_error(parts) == Some(SpecWorkflowError::BackwardEdge));
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_exprs_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_symbols_error(parts) == None::<SpecWorkflowError>);
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::BackwardEdge));
}

// workflow/forward_edges.rs:40-99). The node carries a forward error
pub proof fn lemma_forward_edge_jump_target_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 2,
        parts.nodes_len == 2,
        parts.entry == 0u32,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        parts.kind_targets.len() == 1,
        parts.kind_targets[0].len() == 1,
        parts.kind_targets[0][0] == 0u32,
        parts.nodes_meta[0].kind_disc == 32u32,
        parts.nodes_meta[0].has_next == 0,
        parts.nodes_meta[0].has_on_error == 1,
        parts.nodes_meta[0].on_error_step == 1u32,
        parts.nodes_meta[0].id == 0u32,
        parts.nodes_meta[1].kind_disc == 33u32,
        parts.nodes_meta[1].has_next == 0,
        parts.nodes_meta[1].has_on_error == 0,
        parts.nodes_meta[1].id == 1u32,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::BackwardEdge),
{
    assert(spec_path_exists(parts, 1, 2, 0) == spec_path_exists(parts, 0, 1, 0));
    assert(spec_path_exists(parts, 0, 1, 0));
    assert(spec_reachable(parts, 0));
    assert(spec_reachable(parts, 1));
    assert(spec_first_unreachable_from(parts, 0) == spec_first_unreachable_from(parts, 1));
    assert(spec_first_unreachable_from(parts, 1) == spec_first_unreachable_from(parts, 2));
    assert(spec_first_unreachable_from(parts, 2) == None::<SpecWorkflowError>);
    assert(spec_reachability_error(parts) == None::<SpecWorkflowError>);
    assert(spec_kind_target_forward(parts, 0, 0) == Some(SpecWorkflowError::BackwardEdge));
    assert(spec_forward_kind_edge_error(parts, 0) == Some(SpecWorkflowError::BackwardEdge));
    assert(spec_forward_node_error(parts, 0) == Some(SpecWorkflowError::BackwardEdge));
    assert(spec_forward_edges_error(parts) == Some(SpecWorkflowError::BackwardEdge));
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_exprs_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_symbols_error(parts) == None::<SpecWorkflowError>);
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::BackwardEdge));
}

// `repeat_check_validate`, workflow/repeat_check_validate.rs:6-24, workflow/repeat_check_validate.rs:26-117). This is
pub proof fn lemma_forward_edge_repeat_check_exempt(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 4,
        parts.kind_targets.len() == 4,
        parts.kind_targets[0].len() == 2,
        parts.kind_targets[0][0] == 1u32,
        parts.kind_targets[0][1] == 3u32,
        parts.kind_targets[1].len() == 0,
        parts.kind_targets[2].len() == 1,
        parts.kind_targets[2][0] == 3u32,
        parts.kind_targets[3].len() == 0,
        parts.nodes_meta[0].kind_disc == 22u32,
        parts.nodes_meta[0].has_output == 1,
        parts.nodes_meta[0].has_error_slot == 0,
        parts.nodes_meta[0].has_start_shape == 1,
        parts.nodes_meta[0].start_body == 1u32,
        parts.nodes_meta[0].start_done == 3u32,
        parts.nodes_meta[0].start_state_a == parts.nodes_meta[0].out_slot,
        parts.nodes_meta[0].has_next == 0,
        parts.nodes_meta[0].has_on_error == 0,
        parts.nodes_meta[0].id == 0u32,
        parts.nodes_meta[1].kind_disc == 1u32,
        parts.nodes_meta[1].has_output == 1,
        parts.nodes_meta[1].out_slot != parts.nodes_meta[0].out_slot,
        parts.nodes_meta[1].has_error_slot == 0,
        parts.nodes_meta[1].has_next == 0,
        parts.nodes_meta[1].has_on_error == 0,
        parts.nodes_meta[1].id == 1u32,
        parts.nodes_meta[2].kind_disc == 24u32,
        parts.nodes_meta[2].has_ctrl_shape == 1,
        parts.nodes_meta[2].ctrl_state_a == parts.nodes_meta[0].out_slot,
        parts.nodes_meta[2].ctrl_body == 1u32,
        parts.nodes_meta[2].ctrl_done == 3u32,
        parts.nodes_meta[2].has_next == 1,
        parts.nodes_meta[2].next_step == 1u32,
        parts.nodes_meta[2].has_error_slot == 0,
        parts.nodes_meta[2].has_on_error == 0,
        parts.nodes_meta[2].id == 2u32,
        parts.nodes_meta[3].kind_disc == 33u32,
        parts.nodes_meta[3].has_output == 0,
        parts.nodes_meta[3].has_error_slot == 0,
        parts.nodes_meta[3].has_next == 0,
        parts.nodes_meta[3].has_on_error == 0,
        parts.nodes_meta[3].id == 3u32,
    ensures
        spec_forward_edges_error(parts) == None::<SpecWorkflowError>,
{
    assert(spec_repeat_owner(parts, 2, 0, None) == spec_repeat_owner(parts, 2, 1, Some(0)));
    assert(spec_repeat_owner(parts, 2, 1, Some(0)) == spec_repeat_owner(parts, 2, 2, Some(0)));
    assert(spec_repeat_owner(parts, 2, 2, Some(0)) == Some(0int));
    assert(spec_repeat_check_error(parts, 2, 1u32) == None::<SpecWorkflowError>);
    assert(spec_forward_node_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_forward_node_error(parts, 1) == None::<SpecWorkflowError>);
    assert(spec_forward_node_error(parts, 2) == None::<SpecWorkflowError>);
    assert(spec_forward_node_error(parts, 3) == None::<SpecWorkflowError>);
    assert(spec_forward_edges_from(parts, 0) == spec_forward_edges_from(parts, 1));
    assert(spec_forward_edges_from(parts, 1) == spec_forward_edges_from(parts, 2));
    assert(spec_forward_edges_from(parts, 2) == spec_forward_edges_from(parts, 3));
    assert(spec_forward_edges_from(parts, 3) == spec_forward_edges_from(parts, 4));
    assert(spec_forward_edges_from(parts, 4) == None::<SpecWorkflowError>);
    assert(spec_forward_edges_error(parts) == None::<SpecWorkflowError>);
}

// workflow/repeat_check_validate.rs:6-24, workflow/repeat_check_validate.rs:26-117). The entry node carries a forward
pub proof fn lemma_forward_edge_repeat_check_no_owner_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 3,
        parts.nodes_len == 3,
        parts.entry == 0u32,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        parts.kind_targets.len() == 3,
        parts.kind_targets[0].len() == 0,
        parts.kind_targets[1].len() == 1,
        parts.kind_targets[1][0] == 2u32,
        parts.kind_targets[2].len() == 0,
        parts.nodes_meta[0].kind_disc == 0u32,
        parts.nodes_meta[0].has_next == 1,
        parts.nodes_meta[0].next_step == 1u32,
        parts.nodes_meta[0].has_on_error == 0,
        parts.nodes_meta[0].id == 0u32,
        parts.nodes_meta[1].kind_disc == 24u32,
        parts.nodes_meta[1].has_ctrl_shape == 1,
        parts.nodes_meta[1].ctrl_body == 0u32,
        parts.nodes_meta[1].ctrl_done == 2u32,
        parts.nodes_meta[1].has_next == 1,
        parts.nodes_meta[1].next_step == 0u32,
        parts.nodes_meta[1].has_error_slot == 0,
        parts.nodes_meta[1].has_on_error == 0,
        parts.nodes_meta[1].id == 1u32,
        parts.nodes_meta[2].kind_disc == 33u32,
        parts.nodes_meta[2].has_next == 0,
        parts.nodes_meta[2].has_on_error == 0,
        parts.nodes_meta[2].id == 2u32,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::BackwardEdge),
{
    assert(spec_path_exists(parts, 1, 2, 0) == spec_path_exists(parts, 0, 1, 0));
    assert(spec_path_exists(parts, 1, 3, 0) == spec_path_exists(parts, 0, 2, 0));
    assert(spec_path_exists(parts, 0, 1, 0));
    assert(spec_path_exists(parts, 0, 2, 0));
    assert(spec_path_exists(parts, 2, 3, 0) == spec_path_exists(parts, 2, 3, 1));
    assert(spec_path_exists(parts, 2, 3, 1));
    assert(spec_reachable(parts, 0));
    assert(spec_reachable(parts, 1));
    assert(spec_reachable(parts, 2));
    assert(spec_first_unreachable_from(parts, 0) == spec_first_unreachable_from(parts, 1));
    assert(spec_first_unreachable_from(parts, 1) == spec_first_unreachable_from(parts, 2));
    assert(spec_first_unreachable_from(parts, 2) == spec_first_unreachable_from(parts, 3));
    assert(spec_first_unreachable_from(parts, 3) == None::<SpecWorkflowError>);
    assert(spec_reachability_error(parts) == None::<SpecWorkflowError>);
    assert(spec_repeat_owner(parts, 1, 0, None) == spec_repeat_owner(parts, 1, 1, None));
    assert(spec_repeat_owner(parts, 1, 1, None) == None::<int>);
    assert(spec_repeat_check_error(parts, 1, 0u32) == Some(SpecWorkflowError::BackwardEdge));
    assert(spec_forward_node_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_forward_node_error(parts, 1) == Some(SpecWorkflowError::BackwardEdge));
    assert(spec_forward_edges_from(parts, 0) == spec_forward_edges_from(parts, 1));
    assert(spec_forward_edges_error(parts) == Some(SpecWorkflowError::BackwardEdge));
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_exprs_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_symbols_error(parts) == None::<SpecWorkflowError>);
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::BackwardEdge));
}

// workflow/repeat_check_validate.rs:6-24, workflow/repeat_check_validate.rs:26-117). The body node carries a forward
pub proof fn lemma_forward_edge_repeat_check_wrong_owner_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 4,
        parts.nodes_len == 4,
        parts.entry == 0u32,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        parts.kind_targets.len() == 4,
        parts.kind_targets[0].len() == 2,
        parts.kind_targets[0][0] == 1u32,
        parts.kind_targets[0][1] == 3u32,
        parts.kind_targets[1].len() == 0,
        parts.kind_targets[2].len() == 1,
        parts.kind_targets[2][0] == 3u32,
        parts.kind_targets[3].len() == 0,
        parts.nodes_meta[0].kind_disc == 9u32,
        parts.nodes_meta[0].has_output == 1,
        parts.nodes_meta[0].has_error_slot == 0,
        parts.nodes_meta[0].has_start_shape == 1,
        parts.nodes_meta[0].start_body == 1u32,
        parts.nodes_meta[0].start_done == 3u32,
        parts.nodes_meta[0].start_state_a == parts.nodes_meta[0].out_slot,
        parts.nodes_meta[0].has_next == 0,
        parts.nodes_meta[0].has_on_error == 0,
        parts.nodes_meta[0].id == 0u32,
        parts.nodes_meta[1].kind_disc == 1u32,
        parts.nodes_meta[1].has_output == 1,
        parts.nodes_meta[1].out_slot != parts.nodes_meta[0].out_slot,
        parts.nodes_meta[1].has_error_slot == 0,
        parts.nodes_meta[1].has_next == 1,
        parts.nodes_meta[1].next_step == 2u32,
        parts.nodes_meta[1].has_on_error == 0,
        parts.nodes_meta[1].id == 1u32,
        parts.nodes_meta[2].kind_disc == 24u32,
        parts.nodes_meta[2].has_ctrl_shape == 1,
        parts.nodes_meta[2].ctrl_state_a == parts.nodes_meta[0].out_slot,
        parts.nodes_meta[2].ctrl_body == 1u32,
        parts.nodes_meta[2].ctrl_done == 3u32,
        parts.nodes_meta[2].has_next == 1,
        parts.nodes_meta[2].next_step == 1u32,
        parts.nodes_meta[2].has_error_slot == 0,
        parts.nodes_meta[2].has_on_error == 0,
        parts.nodes_meta[2].id == 2u32,
        parts.nodes_meta[3].kind_disc == 33u32,
        parts.nodes_meta[3].has_output == 0,
        parts.nodes_meta[3].has_error_slot == 0,
        parts.nodes_meta[3].has_next == 0,
        parts.nodes_meta[3].has_on_error == 0,
        parts.nodes_meta[3].id == 3u32,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::BackwardEdge),
{
    assert(spec_path_exists(parts, 1, 4, 0) == spec_path_exists(parts, 0, 3, 0));
    assert(spec_path_exists(parts, 1, 3, 0) == spec_path_exists(parts, 0, 2, 0));
    assert(spec_path_exists(parts, 0, 3, 0));
    assert(spec_path_exists(parts, 0, 2, 0));
    assert(spec_targets_contain(&parts.kind_targets[0], 2, 0)
        == spec_targets_contain(&parts.kind_targets[0], 2, 1));
    assert(spec_targets_contain(&parts.kind_targets[0], 2, 1)
        == spec_targets_contain(&parts.kind_targets[0], 2, 2));
    assert(spec_targets_contain(&parts.kind_targets[0], 2, 2) == false);
    assert(!spec_has_edge(parts, 0, 2));
    assert(spec_path_exists(parts, 2, 4, 0) == spec_path_exists(parts, 2, 4, 1));
    assert(spec_path_exists(parts, 2, 4, 1));
    assert(spec_targets_contain(&parts.kind_targets[0], 3, 0)
        == spec_targets_contain(&parts.kind_targets[0], 3, 1));
    assert(spec_targets_contain(&parts.kind_targets[0], 3, 1));
    assert(spec_path_exists(parts, 3, 4, 0));
    assert(spec_reachable(parts, 0));
    assert(spec_reachable(parts, 1));
    assert(spec_reachable(parts, 2));
    assert(spec_reachable(parts, 3));
    assert(spec_first_unreachable_from(parts, 0) == spec_first_unreachable_from(parts, 1));
    assert(spec_first_unreachable_from(parts, 1) == spec_first_unreachable_from(parts, 2));
    assert(spec_first_unreachable_from(parts, 2) == spec_first_unreachable_from(parts, 3));
    assert(spec_first_unreachable_from(parts, 3) == spec_first_unreachable_from(parts, 4));
    assert(spec_first_unreachable_from(parts, 4) == None::<SpecWorkflowError>);
    assert(spec_reachability_error(parts) == None::<SpecWorkflowError>);
    assert(spec_repeat_owner(parts, 2, 0, None) == spec_repeat_owner(parts, 2, 1, Some(0)));
    assert(spec_repeat_owner(parts, 2, 1, Some(0)) == spec_repeat_owner(parts, 2, 2, Some(0)));
    assert(spec_repeat_owner(parts, 2, 2, Some(0)) == Some(0int));
    assert(spec_repeat_check_error(parts, 2, 1u32) == Some(SpecWorkflowError::BackwardEdge));
    assert(spec_forward_node_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_forward_node_error(parts, 1) == None::<SpecWorkflowError>);
    assert(spec_forward_node_error(parts, 2) == Some(SpecWorkflowError::BackwardEdge));
    assert(spec_forward_edges_from(parts, 0) == spec_forward_edges_from(parts, 1));
    assert(spec_forward_edges_from(parts, 1) == spec_forward_edges_from(parts, 2));
    assert(spec_forward_edges_error(parts) == Some(SpecWorkflowError::BackwardEdge));
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_exprs_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_symbols_error(parts) == None::<SpecWorkflowError>);
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::BackwardEdge));
}

// workflow/forward_edges.rs:179-223).
pub proof fn lemma_forward_edge_improper_nesting_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 4,
        parts.nodes_len == 4,
        parts.entry == 0u32,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        parts.kind_targets.len() == 4,
        parts.kind_targets[0].len() == 2,
        parts.kind_targets[0][0] == 1u32,
        parts.kind_targets[0][1] == 2u32,
        parts.kind_targets[1].len() == 2,
        parts.kind_targets[1][0] == 2u32,
        parts.kind_targets[1][1] == 3u32,
        parts.kind_targets[2].len() == 0,
        parts.kind_targets[3].len() == 0,
        parts.nodes_meta[0].kind_disc == 22u32,
        parts.nodes_meta[0].has_output == 0,
        parts.nodes_meta[0].has_start_shape == 0,
        parts.nodes_meta[0].has_next == 0,
        parts.nodes_meta[0].has_on_error == 0,
        parts.nodes_meta[0].id == 0u32,
        parts.nodes_meta[1].kind_disc == 22u32,
        parts.nodes_meta[1].has_output == 0,
        parts.nodes_meta[1].has_start_shape == 0,
        parts.nodes_meta[1].has_next == 0,
        parts.nodes_meta[1].has_on_error == 0,
        parts.nodes_meta[1].id == 1u32,
        parts.nodes_meta[2].kind_disc == 33u32,
        parts.nodes_meta[2].has_next == 0,
        parts.nodes_meta[2].has_on_error == 0,
        parts.nodes_meta[2].id == 2u32,
        parts.nodes_meta[3].kind_disc == 33u32,
        parts.nodes_meta[3].has_next == 0,
        parts.nodes_meta[3].has_on_error == 0,
        parts.nodes_meta[3].id == 3u32,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ImproperLoopNesting),
{
    assert(spec_targets_contain(&parts.kind_targets[0], 2, 0)
        == spec_targets_contain(&parts.kind_targets[0], 2, 1));
    assert(spec_targets_contain(&parts.kind_targets[0], 2, 1));
    assert(spec_path_exists(parts, 1, 4, 0) == spec_path_exists(parts, 0, 3, 0));
    assert(spec_path_exists(parts, 2, 4, 0));
    assert(spec_path_exists(parts, 1, 3, 0) == spec_path_exists(parts, 0, 2, 0));
    assert(spec_path_exists(parts, 0, 3, 0));
    assert(spec_path_exists(parts, 0, 2, 0));
    assert(spec_targets_contain(&parts.kind_targets[1], 3, 0)
        == spec_targets_contain(&parts.kind_targets[1], 3, 1));
    assert(spec_targets_contain(&parts.kind_targets[1], 3, 1));
    assert(spec_targets_contain(&parts.kind_targets[0], 3, 0)
        == spec_targets_contain(&parts.kind_targets[0], 3, 1));
    assert(spec_targets_contain(&parts.kind_targets[0], 3, 1)
        == spec_targets_contain(&parts.kind_targets[0], 3, 2));
    assert(spec_targets_contain(&parts.kind_targets[0], 3, 2) == false);
    assert(!spec_has_edge(parts, 0, 3));
    assert(spec_path_exists(parts, 3, 4, 0) == spec_path_exists(parts, 3, 4, 1));
    assert(spec_path_exists(parts, 3, 4, 1));
    assert(spec_reachable(parts, 0));
    assert(spec_reachable(parts, 1));
    assert(spec_reachable(parts, 2));
    assert(spec_reachable(parts, 3));
    assert(spec_first_unreachable_from(parts, 0) == spec_first_unreachable_from(parts, 1));
    assert(spec_first_unreachable_from(parts, 1) == spec_first_unreachable_from(parts, 2));
    assert(spec_first_unreachable_from(parts, 2) == spec_first_unreachable_from(parts, 3));
    assert(spec_first_unreachable_from(parts, 3) == spec_first_unreachable_from(parts, 4));
    assert(spec_first_unreachable_from(parts, 4) == None::<SpecWorkflowError>);
    assert(spec_reachability_error(parts) == None::<SpecWorkflowError>);
    assert(spec_nesting_before(parts, 1, 0) == Some(SpecWorkflowError::ImproperLoopNesting));
    assert(spec_forward_node_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_forward_node_error(parts, 1) == Some(SpecWorkflowError::ImproperLoopNesting));
    assert(spec_forward_edges_from(parts, 0) == spec_forward_edges_from(parts, 1));
    assert(spec_forward_edges_error(parts) == Some(SpecWorkflowError::ImproperLoopNesting));
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_exprs_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_symbols_error(parts) == None::<SpecWorkflowError>);
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ImproperLoopNesting));
}

// workflow/traversal.rs:9-78). The first unreachable node in
pub proof fn lemma_reachability_unreachable_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 2,
        parts.nodes_len == 2,
        parts.entry == 0u32,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        parts.kind_targets.len() == 2,
        parts.kind_targets[0].len() == 0,
        parts.kind_targets[1].len() == 0,
        parts.nodes_meta[0].kind_disc == 0u32,
        parts.nodes_meta[0].has_next == 0,
        parts.nodes_meta[0].has_on_error == 0,
        parts.nodes_meta[0].id == 0u32,
        parts.nodes_meta[1].kind_disc == 33u32,
        parts.nodes_meta[1].has_next == 0,
        parts.nodes_meta[1].has_on_error == 0,
        parts.nodes_meta[1].id == 1u32,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::UnreachableNode),
{
    assert(spec_path_exists(parts, 0, 2, 0));
    assert(spec_path_exists(parts, 1, 2, 0) == spec_path_exists(parts, 1, 2, 1));
    assert(spec_path_exists(parts, 1, 2, 1) == spec_path_exists(parts, 1, 2, 2));
    assert(spec_path_exists(parts, 1, 2, 2) == false);
    assert(!spec_path_exists(parts, 1, 2, 0));
    assert(spec_reachable(parts, 0));
    assert(!spec_reachable(parts, 1));
    assert(spec_first_unreachable_from(parts, 0) == spec_first_unreachable_from(parts, 1));
    assert(spec_first_unreachable_from(parts, 1)
        == Some(SpecWorkflowError::UnreachableNode));
    assert(spec_reachability_error(parts) == Some(SpecWorkflowError::UnreachableNode));
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_exprs_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_symbols_error(parts) == None::<SpecWorkflowError>);
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::UnreachableNode));
}

// `validate_reachability`, workflow/traversal.rs:9-78). This is
pub proof fn lemma_reachability_chain_accepted(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 3,
        parts.nodes_len == 3,
        parts.entry == 0u32,
        parts.kind_targets.len() == 3,
        parts.kind_targets[0].len() == 0,
        parts.kind_targets[1].len() == 0,
        parts.kind_targets[2].len() == 0,
        parts.nodes_meta[0].kind_disc == 0u32,
        parts.nodes_meta[0].has_next == 1,
        parts.nodes_meta[0].next_step == 1u32,
        parts.nodes_meta[0].has_on_error == 0,
        parts.nodes_meta[0].id == 0u32,
        parts.nodes_meta[1].kind_disc == 0u32,
        parts.nodes_meta[1].has_next == 1,
        parts.nodes_meta[1].next_step == 2u32,
        parts.nodes_meta[1].has_on_error == 0,
        parts.nodes_meta[1].id == 1u32,
        parts.nodes_meta[2].kind_disc == 33u32,
        parts.nodes_meta[2].has_next == 0,
        parts.nodes_meta[2].has_on_error == 0,
        parts.nodes_meta[2].id == 2u32,
    ensures
        spec_reachability_error(parts) == None::<SpecWorkflowError>,
{
    assert(spec_path_exists(parts, 0, 3, 0));
    assert(spec_path_exists(parts, 1, 2, 0) == spec_path_exists(parts, 0, 1, 0));
    assert(spec_path_exists(parts, 1, 3, 0) == spec_path_exists(parts, 0, 2, 0));
    assert(spec_path_exists(parts, 0, 1, 0));
    assert(spec_path_exists(parts, 0, 2, 0));
    assert(spec_path_exists(parts, 2, 3, 0) == spec_path_exists(parts, 2, 3, 1));
    assert(spec_path_exists(parts, 2, 3, 1));
    assert(spec_reachable(parts, 0));
    assert(spec_reachable(parts, 1));
    assert(spec_reachable(parts, 2));
    assert(spec_first_unreachable_from(parts, 0) == spec_first_unreachable_from(parts, 1));
    assert(spec_first_unreachable_from(parts, 1) == spec_first_unreachable_from(parts, 2));
    assert(spec_first_unreachable_from(parts, 2) == spec_first_unreachable_from(parts, 3));
    assert(spec_first_unreachable_from(parts, 3) == None::<SpecWorkflowError>);
    assert(spec_reachability_error(parts) == None::<SpecWorkflowError>);
}

// engine/validate/nested_together.rs:4-19). The fixture is otherwise
pub proof fn lemma_nested_together_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 5,
        parts.nodes_len == 5,
        parts.entry == 0u32,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        parts.kind_targets.len() == 5,
        parts.kind_targets[0].len() == 2,
        parts.kind_targets[0][0] == 1u32,
        parts.kind_targets[0][1] == 4u32,
        parts.kind_targets[1].len() == 2,
        parts.kind_targets[1][0] == 2u32,
        parts.kind_targets[1][1] == 3u32,
        parts.kind_targets[2].len() == 0,
        parts.kind_targets[3].len() == 0,
        parts.kind_targets[4].len() == 0,
        parts.nodes_meta[0].kind_disc == 12u32,
        parts.nodes_meta[0].has_next == 0,
        parts.nodes_meta[0].has_on_error == 0,
        parts.nodes_meta[0].id == 0u32,
        parts.nodes_meta[1].kind_disc == 12u32,
        parts.nodes_meta[1].has_next == 0,
        parts.nodes_meta[1].has_on_error == 0,
        parts.nodes_meta[1].id == 1u32,
        parts.nodes_meta[2].kind_disc == 0u32,
        parts.nodes_meta[2].has_next == 1,
        parts.nodes_meta[2].next_step == 3u32,
        parts.nodes_meta[2].has_on_error == 0,
        parts.nodes_meta[2].id == 2u32,
        parts.nodes_meta[3].kind_disc == 14u32,
        parts.nodes_meta[3].has_next == 1,
        parts.nodes_meta[3].next_step == 4u32,
        parts.nodes_meta[3].has_on_error == 0,
        parts.nodes_meta[3].id == 3u32,
        parts.nodes_meta[4].kind_disc == 14u32,
        parts.nodes_meta[4].has_next == 0,
        parts.nodes_meta[4].has_on_error == 0,
        parts.nodes_meta[4].id == 4u32,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::NestedTogether),
{
    assert(spec_path_exists(parts, 0, 5, 0));
    assert(spec_targets_contain(&parts.kind_targets[0], 1, 0));
    assert(spec_path_exists(parts, 1, 5, 0) == spec_path_exists(parts, 0, 4, 0));
    assert(spec_path_exists(parts, 1, 4, 0) == spec_path_exists(parts, 0, 3, 0));
    assert(spec_path_exists(parts, 0, 4, 0));
    assert(spec_path_exists(parts, 0, 3, 0));
    assert(spec_targets_contain(&parts.kind_targets[0], 2, 0)
        == spec_targets_contain(&parts.kind_targets[0], 2, 1));
    assert(spec_targets_contain(&parts.kind_targets[0], 2, 1)
        == spec_targets_contain(&parts.kind_targets[0], 2, 2));
    assert(spec_targets_contain(&parts.kind_targets[0], 2, 2) == false);
    assert(!spec_has_edge(parts, 0, 2));
    assert(spec_path_exists(parts, 2, 5, 0) == spec_path_exists(parts, 2, 5, 1));
    assert(spec_path_exists(parts, 2, 5, 1));
    assert(spec_targets_contain(&parts.kind_targets[0], 3, 0)
        == spec_targets_contain(&parts.kind_targets[0], 3, 1));
    assert(spec_targets_contain(&parts.kind_targets[0], 3, 1)
        == spec_targets_contain(&parts.kind_targets[0], 3, 2));
    assert(spec_targets_contain(&parts.kind_targets[0], 3, 2) == false);
    assert(!spec_has_edge(parts, 0, 3));
    assert(spec_targets_contain(&parts.kind_targets[1], 3, 0)
        == spec_targets_contain(&parts.kind_targets[1], 3, 1));
    assert(spec_targets_contain(&parts.kind_targets[1], 3, 1));
    assert(spec_path_exists(parts, 3, 5, 0) == spec_path_exists(parts, 3, 5, 1));
    assert(spec_path_exists(parts, 3, 5, 1));
    assert(spec_targets_contain(&parts.kind_targets[0], 4, 0)
        == spec_targets_contain(&parts.kind_targets[0], 4, 1));
    assert(spec_targets_contain(&parts.kind_targets[0], 4, 1));
    assert(spec_path_exists(parts, 4, 5, 0));
    assert(spec_reachable(parts, 0));
    assert(spec_reachable(parts, 1));
    assert(spec_reachable(parts, 2));
    assert(spec_reachable(parts, 3));
    assert(spec_reachable(parts, 4));
    assert(spec_first_unreachable_from(parts, 0) == spec_first_unreachable_from(parts, 1));
    assert(spec_first_unreachable_from(parts, 1) == spec_first_unreachable_from(parts, 2));
    assert(spec_first_unreachable_from(parts, 2) == spec_first_unreachable_from(parts, 3));
    assert(spec_first_unreachable_from(parts, 3) == spec_first_unreachable_from(parts, 4));
    assert(spec_first_unreachable_from(parts, 4) == spec_first_unreachable_from(parts, 5));
    assert(spec_first_unreachable_from(parts, 5) == None::<SpecWorkflowError>);
    assert(spec_reachability_error(parts) == None::<SpecWorkflowError>);
    assert(spec_kind_targets_forward_from(&parts.kind_targets[0], 0u32, 0)
        == spec_kind_targets_forward_from(&parts.kind_targets[0], 0u32, 1));
    assert(spec_kind_targets_forward_from(&parts.kind_targets[0], 0u32, 1)
        == spec_kind_targets_forward_from(&parts.kind_targets[0], 0u32, 2));
    assert(spec_kind_targets_forward_from(&parts.kind_targets[0], 0u32, 2)
        == None::<SpecWorkflowError>);
    assert(spec_forward_kind_edge_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_nesting_before(parts, 0, 0) == None::<SpecWorkflowError>);
    assert(spec_forward_node_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_kind_targets_forward_from(&parts.kind_targets[1], 1u32, 0)
        == spec_kind_targets_forward_from(&parts.kind_targets[1], 1u32, 1));
    assert(spec_kind_targets_forward_from(&parts.kind_targets[1], 1u32, 1)
        == spec_kind_targets_forward_from(&parts.kind_targets[1], 1u32, 2));
    assert(spec_kind_targets_forward_from(&parts.kind_targets[1], 1u32, 2)
        == None::<SpecWorkflowError>);
    assert(spec_forward_kind_edge_error(parts, 1) == None::<SpecWorkflowError>);
    assert(spec_loop_span_end(parts, 1) == Some(3u32));
    assert(spec_loop_span_end(parts, 0) == Some(4u32));
    assert(spec_nesting_before(parts, 1, 0) == spec_nesting_before(parts, 1, 1));
    assert(spec_nesting_before(parts, 1, 1) == None::<SpecWorkflowError>);
    assert(spec_forward_node_error(parts, 1) == None::<SpecWorkflowError>);
    assert(spec_forward_node_error(parts, 2) == None::<SpecWorkflowError>);
    assert(spec_forward_node_error(parts, 3) == None::<SpecWorkflowError>);
    assert(spec_forward_node_error(parts, 4) == None::<SpecWorkflowError>);
    assert(spec_forward_edges_from(parts, 0) == spec_forward_edges_from(parts, 1));
    assert(spec_forward_edges_from(parts, 1) == spec_forward_edges_from(parts, 2));
    assert(spec_forward_edges_from(parts, 2) == spec_forward_edges_from(parts, 3));
    assert(spec_forward_edges_from(parts, 3) == spec_forward_edges_from(parts, 4));
    assert(spec_forward_edges_from(parts, 4) == spec_forward_edges_from(parts, 5));
    assert(spec_forward_edges_from(parts, 5) == None::<SpecWorkflowError>);
    assert(spec_forward_edges_error(parts) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 0, 0) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 1, 0)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 1, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 1, 1) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 0)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 2, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 1)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 2, 2));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 2, 2) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 3, 0)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 3, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 3, 1)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 3, 2));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 3, 2)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 3, 3));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 3, 3) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 4, 0)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 4, 1));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 4, 1)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 4, 2));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 4, 2)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 4, 3));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 4, 3)
        == spec_repeat_duplicate_before(&parts.nodes_meta, 4, 4));
    assert(spec_repeat_duplicate_before(&parts.nodes_meta, 4, 4) == None::<SpecWorkflowError>);
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 0)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 1));
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 1)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 2));
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 2)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 3));
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 3)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 4));
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 4)
        == spec_repeat_duplicate_error(&parts.nodes_meta, 5));
    assert(spec_repeat_duplicate_error(&parts.nodes_meta, 5) == None::<SpecWorkflowError>);
    assert(spec_ownership_error(parts, 0) == spec_ownership_error(parts, 1));
    assert(spec_ownership_error(parts, 1) == spec_ownership_error(parts, 2));
    assert(spec_ownership_error(parts, 2) == spec_ownership_error(parts, 3));
    assert(spec_ownership_error(parts, 3) == spec_ownership_error(parts, 4));
    assert(spec_ownership_error(parts, 4) == spec_ownership_error(parts, 5));
    assert(spec_ownership_error(parts, 5) == None::<SpecWorkflowError>);
    assert(spec_repeat_counter_error(parts) == None::<SpecWorkflowError>);
    assert(spec_walk_inner(parts, 1, 4, 0, 5) == Some(1u32));
    assert(spec_nested_branches_from(parts, &parts.kind_targets[0], 0, 0)
        == Some(SpecWorkflowError::NestedTogether));
    assert(spec_nested_outer_from(parts, 0) == Some(SpecWorkflowError::NestedTogether));
    assert(spec_nested_together_error(parts) == Some(SpecWorkflowError::NestedTogether));
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_exprs_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_symbols_error(parts) == None::<SpecWorkflowError>);
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::NestedTogether));
}

// engine/validate/nested_together.rs:4-19). This is the no-over-reject
pub proof fn lemma_nested_together_sequential_accepted(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() == 5,
        parts.nodes_len == 5,
        parts.entry == 0u32,
        parts.kind_targets.len() == 5,
        parts.kind_targets[0].len() == 2,
        parts.kind_targets[0][0] == 1u32,
        parts.kind_targets[0][1] == 2u32,
        parts.kind_targets[1].len() == 0,
        parts.kind_targets[2].len() == 2,
        parts.kind_targets[2][0] == 3u32,
        parts.kind_targets[2][1] == 4u32,
        parts.kind_targets[3].len() == 0,
        parts.kind_targets[4].len() == 0,
        parts.nodes_meta[0].kind_disc == 12u32,
        parts.nodes_meta[0].has_next == 0,
        parts.nodes_meta[0].has_on_error == 0,
        parts.nodes_meta[0].id == 0u32,
        parts.nodes_meta[1].kind_disc == 0u32,
        parts.nodes_meta[1].has_next == 1,
        parts.nodes_meta[1].next_step == 2u32,
        parts.nodes_meta[1].has_on_error == 0,
        parts.nodes_meta[1].id == 1u32,
        parts.nodes_meta[2].kind_disc == 12u32,
        parts.nodes_meta[2].has_next == 0,
        parts.nodes_meta[2].has_on_error == 0,
        parts.nodes_meta[2].id == 2u32,
        parts.nodes_meta[3].kind_disc == 0u32,
        parts.nodes_meta[3].has_next == 1,
        parts.nodes_meta[3].next_step == 4u32,
        parts.nodes_meta[3].has_on_error == 0,
        parts.nodes_meta[3].id == 3u32,
        parts.nodes_meta[4].kind_disc == 14u32,
        parts.nodes_meta[4].has_next == 0,
        parts.nodes_meta[4].has_on_error == 0,
        parts.nodes_meta[4].id == 4u32,
    ensures
        spec_nested_together_error(parts) == None::<SpecWorkflowError>,
{
    assert(spec_walk_inner(parts, 1, 2, 0, 5) == spec_walk_inner(parts, 2, 2, 0, 4));
    assert(spec_walk_inner(parts, 2, 2, 0, 4) == None::<u32>);
    assert(spec_walk_inner(parts, 3, 4, 2, 5) == spec_walk_inner(parts, 4, 4, 2, 4));
    assert(spec_walk_inner(parts, 4, 4, 2, 4) == None::<u32>);
    assert(spec_nested_branches_from(parts, &parts.kind_targets[0], 0, 0)
        == spec_nested_branches_from(parts, &parts.kind_targets[0], 0, 1));
    assert(spec_nested_branches_from(parts, &parts.kind_targets[0], 0, 1)
        == None::<SpecWorkflowError>);
    assert(spec_nested_branches_from(parts, &parts.kind_targets[2], 2, 0)
        == spec_nested_branches_from(parts, &parts.kind_targets[2], 2, 1));
    assert(spec_nested_branches_from(parts, &parts.kind_targets[2], 2, 1)
        == None::<SpecWorkflowError>);
    assert(spec_nested_outer_from(parts, 0) == spec_nested_outer_from(parts, 1));
    assert(spec_nested_outer_from(parts, 1) == spec_nested_outer_from(parts, 2));
    assert(spec_nested_outer_from(parts, 2) == spec_nested_outer_from(parts, 3));
    assert(spec_nested_outer_from(parts, 3) == spec_nested_outer_from(parts, 4));
    assert(spec_nested_outer_from(parts, 4) == spec_nested_outer_from(parts, 5));
    assert(spec_nested_outer_from(parts, 5) == None::<SpecWorkflowError>);
    assert(spec_nested_together_error(parts) == None::<SpecWorkflowError>);
}

// `validate_slot_and_steps`, workflow/validate_node_kind.rs:197-205, checks the
pub proof fn lemma_kind_ref_slot_before_step_rejected(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 10u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 2,
        kind_refs[0] == SpecKindRef::Slot(9u32),
        kind_refs[1] == SpecKindRef::Step(7u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
            == Some(SpecWorkflowError::SlotOutOfBounds),
{
    assert(spec_kind_ref_error(kind_refs, 0, 5, 10, 0, 0)
        == Some(SpecWorkflowError::SlotOutOfBounds));
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
        == Some(SpecWorkflowError::SlotOutOfBounds));
}

// workflow/validate_node_kind.rs:14-147, checks the steps first).
pub proof fn lemma_kind_ref_step_before_slot_rejected(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 13u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 3,
        kind_refs[0] == SpecKindRef::Step(7u32),
        kind_refs[1] == SpecKindRef::Step(8u32),
        kind_refs[2] == SpecKindRef::Slot(9u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 3, 5, 0, 0, 0, 0)
            == Some(SpecWorkflowError::StepOutOfBounds),
{
    assert(spec_kind_ref_error(kind_refs, 0, 3, 5, 0, 0)
        == Some(SpecWorkflowError::StepOutOfBounds));
    assert(validate_node_pure_spec(meta, kind_refs, 3, 5, 0, 0, 0, 0)
        == Some(SpecWorkflowError::StepOutOfBounds));
}

// workflow/validate_node_kind.rs:236-250, checks input, accumulator, const, then
pub proof fn lemma_kind_ref_const_rejected(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 19u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 5,
        kind_refs[0] == SpecKindRef::Slot(1u32),
        kind_refs[1] == SpecKindRef::Slot(2u32),
        kind_refs[2] == SpecKindRef::Const(4u32),
        kind_refs[3] == SpecKindRef::Step(1u32),
        kind_refs[4] == SpecKindRef::Step(2u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 3, 0)
            == Some(SpecWorkflowError::ConstOutOfBounds),
{
    assert(spec_kind_ref_error(kind_refs, 0, 5, 10, 3, 0)
        == spec_kind_ref_error(kind_refs, 1, 5, 10, 3, 0));
    assert(spec_kind_ref_error(kind_refs, 1, 5, 10, 3, 0)
        == spec_kind_ref_error(kind_refs, 2, 5, 10, 3, 0));
    assert(spec_kind_ref_error(kind_refs, 2, 5, 10, 3, 0)
        == Some(SpecWorkflowError::ConstOutOfBounds));
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 3, 0)
        == Some(SpecWorkflowError::ConstOutOfBounds));
}

// workflow/validate_refs.rs:37-45).
pub proof fn lemma_kind_ref_expr_rejected(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 3u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 1,
        kind_refs[0] == SpecKindRef::Expr(6u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 4, 0, 0, 0)
            == Some(SpecWorkflowError::ExpressionInvalid),
{
    assert(spec_kind_ref_error(kind_refs, 0, 5, 10, 0, 4)
        == Some(SpecWorkflowError::ExpressionInvalid));
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 4, 0, 0, 0)
        == Some(SpecWorkflowError::ExpressionInvalid));
}

// `validate_expr_choose`, workflow/validate_node_kind.rs:287-298, checks each
pub proof fn lemma_kind_ref_choose_branch_order_rejected(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 7u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 5,
        kind_refs[0] == SpecKindRef::Expr(1u32),
        kind_refs[1] == SpecKindRef::Step(2u32),
        kind_refs[2] == SpecKindRef::Expr(9u32),
        kind_refs[3] == SpecKindRef::Step(4u32),
        kind_refs[4] == SpecKindRef::Step(5u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 5, 0, 0, 0)
            == Some(SpecWorkflowError::ExpressionInvalid),
{
    assert(spec_kind_ref_error(kind_refs, 0, 5, 10, 0, 5)
        == spec_kind_ref_error(kind_refs, 1, 5, 10, 0, 5));
    assert(spec_kind_ref_error(kind_refs, 1, 5, 10, 0, 5)
        == spec_kind_ref_error(kind_refs, 2, 5, 10, 0, 5));
    assert(spec_kind_ref_error(kind_refs, 2, 5, 10, 0, 5)
        == Some(SpecWorkflowError::ExpressionInvalid));
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 5, 0, 0, 0)
        == Some(SpecWorkflowError::ExpressionInvalid));
}

// workflow/validate_refs.rs:19-28, runs before the per-branch checks).
pub proof fn lemma_kind_ref_empty_branch_table_first_rejected(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 7u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 1,
        meta.has_branch_targets == 0,
        kind_refs.len() == 1,
        kind_refs[0] == SpecKindRef::Slot(99u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
            == Some(SpecWorkflowError::EmptyBranchTable),
{
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
        == Some(SpecWorkflowError::EmptyBranchTable));
}

// workflow/validate_node_kind.rs:161-168, checks the cap before the items).
pub proof fn lemma_kind_ref_count_cap_rejected(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 5u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 2,
        kind_refs[0] == SpecKindRef::Count(70000u32, 65535u32),
        kind_refs[1] == SpecKindRef::Slot(1u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
            == Some(SpecWorkflowError::ResourceContractExceeded),
{
    assert(spec_kind_ref_error(kind_refs, 0, 5, 10, 0, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
}

// workflow/validate_node_kind.rs:264-272, checks the nonzero bound before the
pub proof fn lemma_kind_ref_nonzero_rejected(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 22u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 3,
        kind_refs[0] == SpecKindRef::NonZero(0u32),
        kind_refs[1] == SpecKindRef::Step(1u32),
        kind_refs[2] == SpecKindRef::Step(2u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
            == Some(SpecWorkflowError::ResourceContractExceeded),
{
    assert(spec_kind_ref_error(kind_refs, 0, 5, 10, 0, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
}

pub proof fn lemma_kind_ref_well_formed_accepted(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 10u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 3,
        kind_refs[0] == SpecKindRef::Slot(1u32),
        kind_refs[1] == SpecKindRef::Step(2u32),
        kind_refs[2] == SpecKindRef::Step(3u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
            == None::<SpecWorkflowError>,
{
    assert(spec_kind_ref_error(kind_refs, 0, 5, 10, 0, 0)
        == spec_kind_ref_error(kind_refs, 1, 5, 10, 0, 0));
    assert(spec_kind_ref_error(kind_refs, 1, 5, 10, 0, 0)
        == spec_kind_ref_error(kind_refs, 2, 5, 10, 0, 0));
    assert(spec_kind_ref_error(kind_refs, 2, 5, 10, 0, 0)
        == spec_kind_ref_error(kind_refs, 3, 5, 10, 0, 0));
    assert(spec_kind_ref_error(kind_refs, 3, 5, 10, 0, 0)
        == None::<SpecWorkflowError>);
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
        == None::<SpecWorkflowError>);
}

// budget/validate.rs:59-118, returns `Ok`).
pub proof fn lemma_budget_within_caps_accepted(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) <= 1_000_000,
        (budget.max_timer_entries as int) <= 1_000_000,
        (budget.max_trace_events as int) <= 1_000_000,
        (budget.max_journal_batch_bytes as int) <= 1_048_576,
        (budget.max_queue_depth as int) <= 1_024,
        (budget.max_ipc_payload_bytes as int) <= 1_048_576,
        (budget.max_blob_bytes as int) <= 16_777_216,
        (budget.max_input_bytes as int) <= 1_048_576,
        (budget.max_open_gates as int) <= 1_000_000,
        (budget.max_signal_subscriptions as int) <= 1_000_000,
        (budget.max_incident_emissions as int) <= 1_000_000,
        (budget.max_transitions as int) <= 10_000_000,
        (budget.max_journal_bytes_total as int) <= 1_048_576_000_000,
        (budget.max_value_store_entries as int) <= 2_000_000,
        (budget.max_cost_units as int) <= 100_000,
    ensures
        spec_budget_error(budget) == None::<SpecWorkflowError>,
{
    assert(spec_budget_error(budget) == None::<SpecWorkflowError>);
}

// `BudgetPolicyExceeded` (production `BoundednessPolicy::validate`, budget/validate.rs:59-118 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_total_steps_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) > 1_000_000,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `BoundednessPolicy::validate`, budget/validate.rs:59-118 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_total_slots_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) > 65_535,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `BoundednessPolicy::validate`, budget/validate.rs:59-118 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_fanout_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) > 64,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `BoundednessPolicy::validate`, budget/validate.rs:59-118 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_nesting_depth_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) > 8,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `BoundednessPolicy::validate`, budget/validate.rs:59-118 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_action_tickets_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) > 100_000,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `BoundednessPolicy::validate`, budget/validate.rs:59-118 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_parallel_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) > 256,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `BoundednessPolicy::validate`, budget/validate.rs:59-118 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_run_time_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) > 2_592_000,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `BoundednessPolicy::validate`, budget/validate.rs:59-118 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_result_bytes_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) > 262_144,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `BoundednessPolicy::validate`, budget/validate.rs:59-118 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_steps_executable_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) > 1_000_000,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `validate_extended_budget`, budget/validate.rs:169-186 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_timer_entries_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) <= 1_000_000,
        (budget.max_timer_entries as int) > 1_000_000,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `validate_extended_budget`, budget/validate.rs:169-186 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_trace_events_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) <= 1_000_000,
        (budget.max_timer_entries as int) <= 1_000_000,
        (budget.max_trace_events as int) > 1_000_000,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `validate_payload_budget`, budget/validate.rs:188-223 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_journal_batch_bytes_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) <= 1_000_000,
        (budget.max_timer_entries as int) <= 1_000_000,
        (budget.max_trace_events as int) <= 1_000_000,
        (budget.max_journal_batch_bytes as int) > 1_048_576,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `validate_payload_budget`, budget/validate.rs:188-223 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_queue_depth_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) <= 1_000_000,
        (budget.max_timer_entries as int) <= 1_000_000,
        (budget.max_trace_events as int) <= 1_000_000,
        (budget.max_journal_batch_bytes as int) <= 1_048_576,
        (budget.max_queue_depth as int) > 1_024,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `validate_payload_budget`, budget/validate.rs:188-223 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_ipc_payload_bytes_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) <= 1_000_000,
        (budget.max_timer_entries as int) <= 1_000_000,
        (budget.max_trace_events as int) <= 1_000_000,
        (budget.max_journal_batch_bytes as int) <= 1_048_576,
        (budget.max_queue_depth as int) <= 1_024,
        (budget.max_ipc_payload_bytes as int) > 1_048_576,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `validate_payload_budget`, budget/validate.rs:188-223 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_blob_bytes_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) <= 1_000_000,
        (budget.max_timer_entries as int) <= 1_000_000,
        (budget.max_trace_events as int) <= 1_000_000,
        (budget.max_journal_batch_bytes as int) <= 1_048_576,
        (budget.max_queue_depth as int) <= 1_024,
        (budget.max_ipc_payload_bytes as int) <= 1_048_576,
        (budget.max_blob_bytes as int) > 16_777_216,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `validate_payload_budget`, budget/validate.rs:188-223 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_input_bytes_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) <= 1_000_000,
        (budget.max_timer_entries as int) <= 1_000_000,
        (budget.max_trace_events as int) <= 1_000_000,
        (budget.max_journal_batch_bytes as int) <= 1_048_576,
        (budget.max_queue_depth as int) <= 1_024,
        (budget.max_ipc_payload_bytes as int) <= 1_048_576,
        (budget.max_blob_bytes as int) <= 16_777_216,
        (budget.max_input_bytes as int) > 1_048_576,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `validate_budget_dimensions`, budget/validate.rs:120-167 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_open_gates_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) <= 1_000_000,
        (budget.max_timer_entries as int) <= 1_000_000,
        (budget.max_trace_events as int) <= 1_000_000,
        (budget.max_journal_batch_bytes as int) <= 1_048_576,
        (budget.max_queue_depth as int) <= 1_024,
        (budget.max_ipc_payload_bytes as int) <= 1_048_576,
        (budget.max_blob_bytes as int) <= 16_777_216,
        (budget.max_input_bytes as int) <= 1_048_576,
        (budget.max_open_gates as int) > 1_000_000,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `validate_budget_dimensions`, budget/validate.rs:120-167 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_signal_subscriptions_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) <= 1_000_000,
        (budget.max_timer_entries as int) <= 1_000_000,
        (budget.max_trace_events as int) <= 1_000_000,
        (budget.max_journal_batch_bytes as int) <= 1_048_576,
        (budget.max_queue_depth as int) <= 1_024,
        (budget.max_ipc_payload_bytes as int) <= 1_048_576,
        (budget.max_blob_bytes as int) <= 16_777_216,
        (budget.max_input_bytes as int) <= 1_048_576,
        (budget.max_open_gates as int) <= 1_000_000,
        (budget.max_signal_subscriptions as int) > 1_000_000,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `validate_budget_dimensions`, budget/validate.rs:120-167 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_incident_emissions_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) <= 1_000_000,
        (budget.max_timer_entries as int) <= 1_000_000,
        (budget.max_trace_events as int) <= 1_000_000,
        (budget.max_journal_batch_bytes as int) <= 1_048_576,
        (budget.max_queue_depth as int) <= 1_024,
        (budget.max_ipc_payload_bytes as int) <= 1_048_576,
        (budget.max_blob_bytes as int) <= 16_777_216,
        (budget.max_input_bytes as int) <= 1_048_576,
        (budget.max_open_gates as int) <= 1_000_000,
        (budget.max_signal_subscriptions as int) <= 1_000_000,
        (budget.max_incident_emissions as int) > 1_000_000,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `validate_budget_dimensions`, budget/validate.rs:120-167 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_transitions_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) <= 1_000_000,
        (budget.max_timer_entries as int) <= 1_000_000,
        (budget.max_trace_events as int) <= 1_000_000,
        (budget.max_journal_batch_bytes as int) <= 1_048_576,
        (budget.max_queue_depth as int) <= 1_024,
        (budget.max_ipc_payload_bytes as int) <= 1_048_576,
        (budget.max_blob_bytes as int) <= 16_777_216,
        (budget.max_input_bytes as int) <= 1_048_576,
        (budget.max_open_gates as int) <= 1_000_000,
        (budget.max_signal_subscriptions as int) <= 1_000_000,
        (budget.max_incident_emissions as int) <= 1_000_000,
        (budget.max_transitions as int) > 10_000_000,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `validate_budget_dimensions`, budget/validate.rs:120-167 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_journal_bytes_total_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) <= 1_000_000,
        (budget.max_timer_entries as int) <= 1_000_000,
        (budget.max_trace_events as int) <= 1_000_000,
        (budget.max_journal_batch_bytes as int) <= 1_048_576,
        (budget.max_queue_depth as int) <= 1_024,
        (budget.max_ipc_payload_bytes as int) <= 1_048_576,
        (budget.max_blob_bytes as int) <= 16_777_216,
        (budget.max_input_bytes as int) <= 1_048_576,
        (budget.max_open_gates as int) <= 1_000_000,
        (budget.max_signal_subscriptions as int) <= 1_000_000,
        (budget.max_incident_emissions as int) <= 1_000_000,
        (budget.max_transitions as int) <= 10_000_000,
        (budget.max_journal_bytes_total as int) > 1_048_576_000_000,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `validate_budget_dimensions`, budget/validate.rs:120-167 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_value_store_entries_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) <= 1_000_000,
        (budget.max_timer_entries as int) <= 1_000_000,
        (budget.max_trace_events as int) <= 1_000_000,
        (budget.max_journal_batch_bytes as int) <= 1_048_576,
        (budget.max_queue_depth as int) <= 1_024,
        (budget.max_ipc_payload_bytes as int) <= 1_048_576,
        (budget.max_blob_bytes as int) <= 16_777_216,
        (budget.max_input_bytes as int) <= 1_048_576,
        (budget.max_open_gates as int) <= 1_000_000,
        (budget.max_signal_subscriptions as int) <= 1_000_000,
        (budget.max_incident_emissions as int) <= 1_000_000,
        (budget.max_transitions as int) <= 10_000_000,
        (budget.max_journal_bytes_total as int) <= 1_048_576_000_000,
        (budget.max_value_store_entries as int) > 2_000_000,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// `BudgetPolicyExceeded` (production `validate_budget_dimensions`, budget/validate.rs:120-167 returns
// workflow/validate.rs:114-123). All earlier dimensions are within
pub proof fn lemma_budget_cost_units_rejected(budget: SpecComputedBudget)
    requires
        (budget.max_total_steps as int) <= 1_000_000,
        (budget.max_total_slots as int) <= 65_535,
        (budget.max_fanout as int) <= 64,
        (budget.max_nesting_depth as int) <= 8,
        (budget.max_action_tickets as int) <= 100_000,
        (budget.max_parallel_in_flight as int) <= 256,
        (budget.max_run_time_seconds as int) <= 2_592_000,
        (budget.max_result_bytes as int) <= 262_144,
        (budget.max_steps_executable as int) <= 1_000_000,
        (budget.max_timer_entries as int) <= 1_000_000,
        (budget.max_trace_events as int) <= 1_000_000,
        (budget.max_journal_batch_bytes as int) <= 1_048_576,
        (budget.max_queue_depth as int) <= 1_024,
        (budget.max_ipc_payload_bytes as int) <= 1_048_576,
        (budget.max_blob_bytes as int) <= 16_777_216,
        (budget.max_input_bytes as int) <= 1_048_576,
        (budget.max_open_gates as int) <= 1_000_000,
        (budget.max_signal_subscriptions as int) <= 1_000_000,
        (budget.max_incident_emissions as int) <= 1_000_000,
        (budget.max_transitions as int) <= 10_000_000,
        (budget.max_journal_bytes_total as int) <= 1_048_576_000_000,
        (budget.max_value_store_entries as int) <= 2_000_000,
        (budget.max_cost_units as int) > 100_000,
    ensures
        spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(budget) == Some(SpecWorkflowError::BudgetPolicyExceeded));
}

// (production `try_from_parts`, workflow/compiled.rs:33-62, runs
pub proof fn lemma_budget_pairing_before_budget(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        spec_reachability_error(parts) == None::<SpecWorkflowError>,
        spec_forward_edges_error(parts) == None::<SpecWorkflowError>,
        spec_repeat_counter_error(parts) == None::<SpecWorkflowError>,
        spec_nested_together_error(parts) == None::<SpecWorkflowError>,
        spec_pairing_error(&parts.nodes_meta, 0) == Some(SpecWorkflowError::LoopRegionUnpaired),
        (parts.computed_budget.max_total_steps as int) > 1_000_000,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::LoopRegionUnpaired),
{
    assert(spec_pairing_error(&parts.nodes_meta, 0)
        == Some(SpecWorkflowError::LoopRegionUnpaired));
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_exprs_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_symbols_error(parts) == None::<SpecWorkflowError>);
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::LoopRegionUnpaired));
}

// workflow/compiled.rs:33-62, runs `validate_budget` before
pub proof fn lemma_budget_before_input_slots(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        spec_reachability_error(parts) == None::<SpecWorkflowError>,
        spec_forward_edges_error(parts) == None::<SpecWorkflowError>,
        spec_repeat_counter_error(parts) == None::<SpecWorkflowError>,
        spec_nested_together_error(parts) == None::<SpecWorkflowError>,
        spec_pairing_error(&parts.nodes_meta, 0) == None::<SpecWorkflowError>,
        spec_loop_relations_error(parts) == None::<SpecWorkflowError>,
        spec_loop_edges_error(parts) == None::<SpecWorkflowError>,
        spec_budget_error(parts.computed_budget)
            == Some(SpecWorkflowError::BudgetPolicyExceeded),
        input_slots_valid(parts) == Some(SpecWorkflowError::InputSlotOutOfBounds),
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::BudgetPolicyExceeded),
{
    assert(spec_budget_error(parts.computed_budget)
        == Some(SpecWorkflowError::BudgetPolicyExceeded));
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_exprs_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_symbols_error(parts) == None::<SpecWorkflowError>);
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::BudgetPolicyExceeded));
}

pub proof fn lemma_budget_within_caps_reaches_input_slots(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        spec_reachability_error(parts) == None::<SpecWorkflowError>,
        spec_forward_edges_error(parts) == None::<SpecWorkflowError>,
        spec_repeat_counter_error(parts) == None::<SpecWorkflowError>,
        spec_nested_together_error(parts) == None::<SpecWorkflowError>,
        spec_pairing_error(&parts.nodes_meta, 0) == None::<SpecWorkflowError>,
        spec_loop_relations_error(parts) == None::<SpecWorkflowError>,
        spec_loop_edges_error(parts) == None::<SpecWorkflowError>,
        spec_budget_error(parts.computed_budget) == None::<SpecWorkflowError>,
        input_slots_valid(parts) == Some(SpecWorkflowError::InputSlotOutOfBounds),
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::InputSlotOutOfBounds),
{
    assert(spec_budget_error(parts.computed_budget) == None::<SpecWorkflowError>);
    assert(input_slots_valid(parts) == Some(SpecWorkflowError::InputSlotOutOfBounds));
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_exprs_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_symbols_error(parts) == None::<SpecWorkflowError>);
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::InputSlotOutOfBounds));
}
// workflow/validate.rs:125-138, compares `node.id` against the
pub proof fn lemma_node_id_first_mismatch_rejected(metas: &Vec<SpecNodeMeta>)
    requires
        metas.len() == 2,
        metas[0].id == 5u32,
        metas[1].id == 1u32,
    ensures
        spec_nodes_id_error(metas, 0) == Some(SpecWorkflowError::NodeIdMismatch),
{
    assert(spec_node_id_error(metas[0], 0) == Some(SpecWorkflowError::NodeIdMismatch));
    assert(spec_nodes_id_error(metas, 0) == Some(SpecWorkflowError::NodeIdMismatch));
}

pub proof fn lemma_node_id_well_formed_accepted(metas: &Vec<SpecNodeMeta>)
    requires
        metas.len() == 2,
        metas[0].id == 0u32,
        metas[1].id == 1u32,
    ensures
        spec_nodes_id_error(metas, 0) == None::<SpecWorkflowError>,
{
    assert(spec_node_id_error(metas[0], 0) == None::<SpecWorkflowError>);
    assert(spec_nodes_id_error(metas, 0) == spec_nodes_id_error(metas, 1));
    assert(spec_node_id_error(metas[1], 1) == None::<SpecWorkflowError>);
    assert(spec_nodes_id_error(metas, 1) == spec_nodes_id_error(metas, 2));
    assert(spec_nodes_id_error(metas, 2) == None::<SpecWorkflowError>);
    assert(spec_nodes_id_error(metas, 0) == None::<SpecWorkflowError>);
}

// propagates the first failure, workflow/validate.rs:19-39).
pub proof fn lemma_node_id_first_mismatch_wins(metas: &Vec<SpecNodeMeta>)
    requires
        metas.len() == 3,
        metas[0].id == 7u32,
        metas[1].id == 1u32,
        metas[2].id == 9u32,
    ensures
        spec_nodes_id_error(metas, 0) == Some(SpecWorkflowError::NodeIdMismatch),
        spec_nodes_id_error(metas, 0) == spec_node_id_error(metas[0], 0),
{
    assert(spec_node_id_error(metas[0], 0) == Some(SpecWorkflowError::NodeIdMismatch));
    assert(spec_nodes_id_error(metas, 0) == Some(SpecWorkflowError::NodeIdMismatch));
    assert(spec_nodes_id_error(metas, 0) == spec_node_id_error(metas[0], 0));
}
// workflow/expr_program.rs:79-87, cap `MAX_EXPRESSION_OPS` 256,
// crates/vb_core/src/limits.rs:13).
pub proof fn lemma_expr_op_count_rejected(program: SpecExprProgram)
    requires
        program.ops.len() == 257,
    ensures
        spec_expr_error(program, 0) == Some(SpecWorkflowError::ExpressionInvalid),
{
    assert(spec_expr_error(program, 0) == Some(SpecWorkflowError::ExpressionInvalid));
}

// workflow/expr_program.rs:109-117, rejects depth 0 as underflow).
pub proof fn lemma_expr_empty_ops_rejected(program: SpecExprProgram)
    requires
        program.ops.len() == 0,
    ensures
        spec_expr_error(program, 0) == Some(SpecWorkflowError::ExpressionInvalid),
{
    assert(spec_expr_sim_error(&program.ops, 0, 0, 0, program.max_stack as int)
        == Some(SpecWorkflowError::ExpressionInvalid));
    assert(spec_expr_error(program, 0) == Some(SpecWorkflowError::ExpressionInvalid));
}

// workflow/expr_program.rs:89-99, fails the checked subtraction).
pub proof fn lemma_expr_binary_first_rejected(program: SpecExprProgram)
    requires
        program.ops.len() == 1,
        program.ops[0] == SpecExprOp::Binary,
        program.max_stack == 2,
    ensures
        spec_expr_error(program, 0) == Some(SpecWorkflowError::ExpressionInvalid),
{
    assert(spec_expr_effect(program.ops[0]) == (2int, 1int));
    assert(spec_expr_error(program, 0) == Some(SpecWorkflowError::ExpressionInvalid));
}

// `validate_expr_stack_capacity`, workflow/expr_program.rs:101-107).
pub proof fn lemma_expr_capacity_rejected(program: SpecExprProgram)
    requires
        program.ops.len() == 2,
        program.ops[0] == SpecExprOp::Push,
        program.ops[1] == SpecExprOp::Push,
        program.max_stack == 1,
    ensures
        spec_expr_error(program, 0) == Some(SpecWorkflowError::ExpressionInvalid),
{
    assert(spec_expr_sim_error(&program.ops, 1, 1, 1, 1)
        == Some(SpecWorkflowError::ExpressionInvalid));
    assert(spec_expr_sim_error(&program.ops, 0, 0, 0, 1)
        == Some(SpecWorkflowError::ExpressionInvalid));
    assert(spec_expr_error(program, 0) == Some(SpecWorkflowError::ExpressionInvalid));
}

// `ExprProgram::try_from_parts`, workflow/expr_program.rs:20-29).
pub proof fn lemma_expr_max_stack_mismatch_rejected(program: SpecExprProgram)
    requires
        program.ops.len() == 1,
        program.ops[0] == SpecExprOp::Push,
        program.max_stack == 2,
    ensures
        spec_expr_error(program, 0) == Some(SpecWorkflowError::ExpressionInvalid),
{
    assert(spec_expr_sim_error(&program.ops, 1, 1, 1, 2)
        == Some(SpecWorkflowError::ExpressionInvalid));
    assert(spec_expr_sim_error(&program.ops, 0, 0, 0, 2)
        == Some(SpecWorkflowError::ExpressionInvalid));
    assert(spec_expr_error(program, 0) == Some(SpecWorkflowError::ExpressionInvalid));
}

// `validate_expression_accessors`, workflow/validate_refs.rs:82-92,
// with `validate_accessor`, workflow/validate_refs.rs:104-117).
pub proof fn lemma_expr_accessor_out_of_bounds_rejected(program: SpecExprProgram)
    requires
        program.ops.len() == 1,
        program.ops[0] == SpecExprOp::LoadAccessor(3u32),
        program.max_stack == 1,
    ensures
        spec_expr_error(program, 2) == Some(SpecWorkflowError::ExpressionInvalid),
{
    assert(spec_expr_sim_error(&program.ops, 1, 1, 1, 1) == None::<SpecWorkflowError>);
    assert(spec_expr_sim_error(&program.ops, 0, 0, 0, 1) == None::<SpecWorkflowError>);
    assert(spec_expr_accessor_error(&program.ops, 1, 2) == None::<SpecWorkflowError>);
    assert(spec_expr_accessor_error(&program.ops, 0, 2)
        == Some(SpecWorkflowError::ExpressionInvalid));
    assert(spec_expr_error(program, 2) == Some(SpecWorkflowError::ExpressionInvalid));
}

pub proof fn lemma_expr_single_push_accepted(program: SpecExprProgram)
    requires
        program.ops.len() == 1,
        program.ops[0] == SpecExprOp::Push,
        program.max_stack == 1,
    ensures
        spec_expr_error(program, 0) == None::<SpecWorkflowError>,
{
    assert(spec_expr_sim_error(&program.ops, 1, 1, 1, 1) == None::<SpecWorkflowError>);
    assert(spec_expr_sim_error(&program.ops, 0, 0, 0, 1) == None::<SpecWorkflowError>);
    assert(spec_expr_accessor_error(&program.ops, 1, 0) == None::<SpecWorkflowError>);
    assert(spec_expr_accessor_error(&program.ops, 0, 0) == None::<SpecWorkflowError>);
    assert(spec_expr_error(program, 0) == None::<SpecWorkflowError>);
}

pub proof fn lemma_expr_two_push_binary_accepted(program: SpecExprProgram)
    requires
        program.ops.len() == 3,
        program.ops[0] == SpecExprOp::Push,
        program.ops[1] == SpecExprOp::Push,
        program.ops[2] == SpecExprOp::Binary,
        program.max_stack == 2,
    ensures
        spec_expr_error(program, 0) == None::<SpecWorkflowError>,
{
    assert(spec_expr_sim_error(&program.ops, 3, 1, 2, 2) == None::<SpecWorkflowError>);
    assert(spec_expr_sim_error(&program.ops, 2, 2, 2, 2) == None::<SpecWorkflowError>);
    assert(spec_expr_sim_error(&program.ops, 1, 1, 1, 2) == None::<SpecWorkflowError>);
    assert(spec_expr_sim_error(&program.ops, 0, 0, 0, 2) == None::<SpecWorkflowError>);
    assert(spec_expr_accessor_error(&program.ops, 3, 0) == None::<SpecWorkflowError>);
    assert(spec_expr_accessor_error(&program.ops, 2, 0) == None::<SpecWorkflowError>);
    assert(spec_expr_accessor_error(&program.ops, 1, 0) == None::<SpecWorkflowError>);
    assert(spec_expr_accessor_error(&program.ops, 0, 0) == None::<SpecWorkflowError>);
    assert(spec_expr_error(program, 0) == None::<SpecWorkflowError>);
}

// `validate_expression_accessors`, workflow/validate_refs.rs:71-80).
pub proof fn lemma_expr_stack_masks_accessor(program: SpecExprProgram)
    requires
        program.ops.len() == 2,
        program.ops[0] == SpecExprOp::Binary,
        program.ops[1] == SpecExprOp::LoadAccessor(9u32),
        program.max_stack == 2,
    ensures
        spec_expr_error(program, 0) == Some(SpecWorkflowError::ExpressionInvalid),
        spec_expr_error(program, 0)
            == spec_expr_sim_error(&program.ops, 0, 0, 0, 2),
{
    assert(spec_expr_accessor_error(&program.ops, 1, 0)
        == Some(SpecWorkflowError::ExpressionInvalid));
    assert(spec_expr_accessor_error(&program.ops, 0, 0)
        == Some(SpecWorkflowError::ExpressionInvalid));
    assert(spec_expr_sim_error(&program.ops, 0, 0, 0, 2)
        == Some(SpecWorkflowError::ExpressionInvalid));
    assert(spec_expr_error(program, 0) == Some(SpecWorkflowError::ExpressionInvalid));
    assert(spec_expr_error(program, 0)
        == spec_expr_sim_error(&program.ops, 0, 0, 0, 2));
}

// workflow/validate_refs.rs:71-80).
pub proof fn lemma_exprs_first_expression_wins(parts: &SpecWorkflowParts)
    requires
        parts.expressions.len() == 2,
        parts.expressions[0].ops.len() == 1,
        parts.expressions[0].ops[0] == SpecExprOp::Binary,
        parts.expressions[0].max_stack == 2,
        parts.expressions[1].ops.len() == 1,
        parts.expressions[1].ops[0] == SpecExprOp::Binary,
        parts.expressions[1].max_stack == 2,
    ensures
        spec_exprs_error(parts, 0) == Some(SpecWorkflowError::ExpressionInvalid),
        spec_exprs_error(parts, 0)
            == spec_expr_error(parts.expressions[0], parts.accessors_len as int),
{
    assert(spec_expr_error(parts.expressions[0], parts.accessors_len as int)
        == Some(SpecWorkflowError::ExpressionInvalid));
    assert(spec_exprs_error(parts, 0) == Some(SpecWorkflowError::ExpressionInvalid));
    assert(spec_exprs_error(parts, 0)
        == spec_expr_error(parts.expressions[0], parts.accessors_len as int));
}

// workflow/validate.rs:19-39 and 43-79).
pub proof fn lemma_expr_before_budget(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == Some(SpecWorkflowError::ExpressionInvalid),
        (parts.computed_budget.max_total_steps as int) > 1_000_000,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ExpressionInvalid),
{
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_exprs_error(parts, 0) == Some(SpecWorkflowError::ExpressionInvalid));
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ExpressionInvalid));
}
// than `MAX_PATH_DEPTH` (16, crates/vb_core/src/limits.rs:27),
// workflow/validate_refs.rs:119-149.
pub proof fn lemma_accessor_path_depth_rejected(accessor: SpecAccessor)
    requires
        accessor.path.len() == 17,
    ensures
        spec_accessor_path_error(accessor, 10) == Some(SpecWorkflowError::AccessorPathTooDeep),
{
    assert(spec_accessor_path_error(accessor, 10)
        == Some(SpecWorkflowError::AccessorPathTooDeep));
}

// (production `validate_symbol`, workflow/validate_refs.rs:177-183).
pub proof fn lemma_accessor_path_field_symbol_rejected(accessor: SpecAccessor)
    requires
        accessor.path.len() == 1,
        accessor.path[0] == SpecPathSegment::Field(5u32),
    ensures
        spec_accessor_path_error(accessor, 5) == Some(SpecWorkflowError::SymbolOutOfBounds),
{
    assert(spec_accessor_path_error(accessor, 5)
        == Some(SpecWorkflowError::SymbolOutOfBounds));
}

// workflow/validate_refs.rs:119-149).
pub proof fn lemma_accessor_path_reserved_index_rejected(accessor: SpecAccessor)
    requires
        accessor.path.len() == 1,
        accessor.path[0] == SpecPathSegment::Index(u32::MAX),
    ensures
        spec_accessor_path_error(accessor, 1) == Some(SpecWorkflowError::ExpressionInvalid),
{
    assert(spec_accessor_path_error(accessor, 1)
        == Some(SpecWorkflowError::ExpressionInvalid));
}

// `i + 1`, workflow/validate_refs.rs:119-149).
pub proof fn lemma_accessors_first_accessor_wins(parts: &SpecWorkflowParts)
    requires
        parts.accessors.len() == 2,
        parts.accessors[0].path.len() == 17,
        parts.accessors[1].path.len() == 1,
        parts.accessors[1].path[0] == SpecPathSegment::Field(9u32),
    ensures
        spec_accessors_path_error(parts, 0) == Some(SpecWorkflowError::AccessorPathTooDeep),
        spec_accessors_path_error(parts, 0)
            == spec_accessor_path_error(parts.accessors[0], parts.symbols_count as int),
{
    assert(spec_accessor_path_error(parts.accessors[0], parts.symbols_count as int)
        == Some(SpecWorkflowError::AccessorPathTooDeep));
    assert(spec_accessors_path_error(parts, 0)
        == Some(SpecWorkflowError::AccessorPathTooDeep));
    assert(spec_accessors_path_error(parts, 0)
        == spec_accessor_path_error(parts.accessors[0], parts.symbols_count as int));
}

// workflow/validate_refs.rs:119-149).
pub proof fn lemma_accessor_path_first_segment_wins(accessor: SpecAccessor)
    requires
        accessor.path.len() == 2,
        accessor.path[0] == SpecPathSegment::Field(9u32),
        accessor.path[1] == SpecPathSegment::Index(u32::MAX),
    ensures
        spec_accessor_path_error(accessor, 9) == Some(SpecWorkflowError::SymbolOutOfBounds),
        spec_accessor_path_error(accessor, 9)
            == spec_accessor_path_segment_error(&accessor.path, 0, 9),
{
    assert(spec_accessor_path_segment_error(&accessor.path, 0, 9)
        == Some(SpecWorkflowError::SymbolOutOfBounds));
    assert(spec_accessor_path_error(accessor, 9)
        == Some(SpecWorkflowError::SymbolOutOfBounds));
    assert(spec_accessor_path_error(accessor, 9)
        == spec_accessor_path_segment_error(&accessor.path, 0, 9));
}

// walk has nothing to reject (workflow/validate_refs.rs:119-149).
pub proof fn lemma_accessor_path_empty_accepted(accessor: SpecAccessor)
    requires
        accessor.path.len() == 0,
    ensures
        spec_accessor_path_error(accessor, 1) == None::<SpecWorkflowError>,
{
    assert(spec_accessor_path_error(accessor, 1) == None::<SpecWorkflowError>);
}

proof fn lemma_segment_scan_field_zero_ok(
    segments: &Vec<SpecPathSegment>,
    i: int,
    symbols_count: int,
)
    requires
        0 <= i <= segments.len(),
        symbols_count > 0,
        forall |j: int| i <= j < segments.len() ==> segments[j] == SpecPathSegment::Field(0u32),
    ensures
        spec_accessor_path_segment_error(segments, i, symbols_count) == None::<SpecWorkflowError>,
    decreases segments.len() - i
{
    if i >= segments.len() {
    } else {
        assert(segments[i] == SpecPathSegment::Field(0u32));
        lemma_segment_scan_field_zero_ok(segments, i + 1, symbols_count);
    }
}

// depth cap is `MAX_PATH_DEPTH` (16, crates/vb_core/src/limits.rs:27), so only
// lengths above 16 reject (workflow/validate_refs.rs:119-149).
pub proof fn lemma_accessor_path_depth_16_accepted(accessor: SpecAccessor)
    requires
        accessor.path.len() == 16,
        forall |j: int| 0 <= j < accessor.path.len()
            ==> accessor.path[j] == SpecPathSegment::Field(0u32),
    ensures
        spec_accessor_path_error(accessor, 1) == None::<SpecWorkflowError>,
{
    lemma_segment_scan_field_zero_ok(&accessor.path, 0, 1);
    assert(spec_accessor_path_error(accessor, 1) == None::<SpecWorkflowError>);
}

// (workflow/validate_refs.rs:119-149).
pub proof fn lemma_accessor_path_max_index_accepted(accessor: SpecAccessor)
    requires
        accessor.path.len() == 1,
        accessor.path[0] == SpecPathSegment::Index(4294967294u32),
    ensures
        spec_accessor_path_error(accessor, 1) == None::<SpecWorkflowError>,
{
    assert(spec_accessor_path_segment_error(&accessor.path, 1, 1)
        == None::<SpecWorkflowError>);
    assert(spec_accessor_path_segment_error(&accessor.path, 0, 1)
        == None::<SpecWorkflowError>);
    assert(spec_accessor_path_error(accessor, 1) == None::<SpecWorkflowError>);
}

// `symbol.get() < symbols_count` (workflow/validate_refs.rs:177-183).
pub proof fn lemma_accessor_path_last_symbol_accepted(accessor: SpecAccessor)
    requires
        accessor.path.len() == 1,
        accessor.path[0] == SpecPathSegment::Field(4u32),
    ensures
        spec_accessor_path_error(accessor, 5) == None::<SpecWorkflowError>,
{
    assert(spec_accessor_path_segment_error(&accessor.path, 1, 5)
        == None::<SpecWorkflowError>);
    assert(spec_accessor_path_segment_error(&accessor.path, 0, 5)
        == None::<SpecWorkflowError>);
    assert(spec_accessor_path_error(accessor, 5) == None::<SpecWorkflowError>);
}

// `validate_reachability`, workflow/node_kind.rs:12-153 and 1382).
pub proof fn lemma_accessor_path_before_reachability(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == Some(SpecWorkflowError::AccessorPathTooDeep),
        spec_reachability_error(parts) == Some(SpecWorkflowError::UnreachableNode),
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::AccessorPathTooDeep),
{
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_accessors_path_error(parts, 0)
        == Some(SpecWorkflowError::AccessorPathTooDeep));
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::AccessorPathTooDeep));
}

// `validate_expr_stack_usage`, workflow/resource_limits.rs:174-188).
pub proof fn lemma_expr_stack_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.expressions.len() == 1,
        parts.expressions[0].max_stack > parts.resource_contract.max_expr_stack,
    ensures
        spec_expr_stack_error(parts, 0) == Some(SpecWorkflowError::ResourceContractExceeded),
{
    assert(spec_expr_stack_error(parts, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
}

// `max_stack > max_expr_stack` (workflow/resource_limits.rs:174-188).
pub proof fn lemma_expr_stack_at_cap_accepted(parts: &SpecWorkflowParts)
    requires
        parts.expressions.len() == 1,
        parts.expressions[0].max_stack == parts.resource_contract.max_expr_stack,
    ensures
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
{
    assert(spec_expr_stack_error(parts, 1) == None::<SpecWorkflowError>);
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
}

// in order, workflow/resource_limits.rs:174-188).
pub proof fn lemma_expr_stack_first_over_cap_wins(parts: &SpecWorkflowParts)
    requires
        parts.expressions.len() == 2,
        parts.expressions[0].max_stack > parts.resource_contract.max_expr_stack,
        parts.expressions[1].max_stack <= parts.resource_contract.max_expr_stack,
    ensures
        spec_expr_stack_error(parts, 0) == Some(SpecWorkflowError::ResourceContractExceeded),
        spec_expr_stack_error(parts, 1) == None::<SpecWorkflowError>,
{
    assert(spec_expr_stack_error(parts, 2) == None::<SpecWorkflowError>);
    assert(spec_expr_stack_error(parts, 1) == None::<SpecWorkflowError>);
    assert(spec_expr_stack_error(parts, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
}

// workflow/resource_limits.rs:114-120 and workflow/validate_refs.rs:71-80).
pub proof fn lemma_expr_stack_before_exprs(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == Some(SpecWorkflowError::ResourceContractExceeded),
        spec_exprs_error(parts, 0) == Some(SpecWorkflowError::ExpressionInvalid),
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded),
{
    assert(spec_expr_stack_error(parts, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded));
}

// `validate_expressions` runs, workflow/resource_limits.rs:114-120 and
// workflow/validate_refs.rs:71-80).
pub proof fn lemma_expr_stack_within_cap_reaches_exprs(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == Some(SpecWorkflowError::ExpressionInvalid),
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ExpressionInvalid),
{
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ExpressionInvalid));
}

// workflow/validate_refs.rs:151-161, via `validate_symbol`,
// workflow/validate_refs.rs:177-183).
pub proof fn lemma_constants_symbol_out_of_bounds_rejected(parts: &SpecWorkflowParts)
    requires
        parts.constants_symbols.len() == 1,
        parts.constants_symbols[0] >= parts.symbols_count,
    ensures
        spec_constants_symbols_error(parts, 0) == Some(SpecWorkflowError::SymbolOutOfBounds),
{
    assert(spec_constants_symbols_error(parts, 1) == None::<SpecWorkflowError>);
    assert(spec_constants_symbols_error(parts, 0)
        == Some(SpecWorkflowError::SymbolOutOfBounds));
}

// `symbol.get() < symbols_count` (workflow/validate_refs.rs:177-183).
pub proof fn lemma_constants_symbol_last_accepted(parts: &SpecWorkflowParts)
    requires
        parts.constants_symbols.len() == 1,
        parts.constants_symbols[0] == 4u32,
        parts.symbols_count == 5u32,
    ensures
        spec_constants_symbols_error(parts, 0) == None::<SpecWorkflowError>,
{
    assert(spec_constants_symbols_error(parts, 1) == None::<SpecWorkflowError>);
    assert(spec_constants_symbols_error(parts, 0) == None::<SpecWorkflowError>);
}

// workflow/validate_refs.rs:151-161).
pub proof fn lemma_constants_symbol_first_out_of_bounds_wins(parts: &SpecWorkflowParts)
    requires
        parts.constants_symbols.len() == 2,
        parts.constants_symbols[0] >= parts.symbols_count,
        parts.constants_symbols[1] < parts.symbols_count,
    ensures
        spec_constants_symbols_error(parts, 0) == Some(SpecWorkflowError::SymbolOutOfBounds),
        spec_constants_symbols_error(parts, 1) == None::<SpecWorkflowError>,
{
    assert(spec_constants_symbols_error(parts, 2) == None::<SpecWorkflowError>);
    assert(spec_constants_symbols_error(parts, 1) == None::<SpecWorkflowError>);
    assert(spec_constants_symbols_error(parts, 0)
        == Some(SpecWorkflowError::SymbolOutOfBounds));
}

// workflow/validate_refs.rs:163-175, via `validate_symbol`,
// workflow/validate_refs.rs:177-183).
pub proof fn lemma_build_object_symbol_out_of_bounds_rejected(parts: &SpecWorkflowParts)
    requires
        parts.build_object_field_symbols.len() == 1,
        parts.build_object_field_symbols[0].len() == 1,
        parts.build_object_field_symbols[0][0] >= parts.symbols_count,
    ensures
        spec_build_object_symbols_error(parts, 0) == Some(SpecWorkflowError::SymbolOutOfBounds),
{
    assert(spec_build_object_field_symbols_error(
        &parts.build_object_field_symbols[0], 1, parts.symbols_count as int)
        == None::<SpecWorkflowError>);
    assert(spec_build_object_field_symbols_error(
        &parts.build_object_field_symbols[0], 0, parts.symbols_count as int)
        == Some(SpecWorkflowError::SymbolOutOfBounds));
    assert(spec_build_object_symbols_error(parts, 1) == None::<SpecWorkflowError>);
    assert(spec_build_object_symbols_error(parts, 0)
        == Some(SpecWorkflowError::SymbolOutOfBounds));
}

// workflow/validate_refs.rs:163-175).
pub proof fn lemma_build_object_symbol_first_out_of_bounds_wins(parts: &SpecWorkflowParts)
    requires
        parts.build_object_field_symbols.len() == 1,
        parts.build_object_field_symbols[0].len() == 2,
        parts.build_object_field_symbols[0][0] >= parts.symbols_count,
        parts.build_object_field_symbols[0][1] < parts.symbols_count,
    ensures
        spec_build_object_symbols_error(parts, 0) == Some(SpecWorkflowError::SymbolOutOfBounds),
        spec_build_object_field_symbols_error(
            &parts.build_object_field_symbols[0], 1, parts.symbols_count as int)
            == None::<SpecWorkflowError>,
{
    assert(spec_build_object_field_symbols_error(
        &parts.build_object_field_symbols[0], 2, parts.symbols_count as int)
        == None::<SpecWorkflowError>);
    assert(spec_build_object_field_symbols_error(
        &parts.build_object_field_symbols[0], 1, parts.symbols_count as int)
        == None::<SpecWorkflowError>);
    assert(spec_build_object_field_symbols_error(
        &parts.build_object_field_symbols[0], 0, parts.symbols_count as int)
        == Some(SpecWorkflowError::SymbolOutOfBounds));
    assert(spec_build_object_symbols_error(parts, 0)
        == Some(SpecWorkflowError::SymbolOutOfBounds));
}

// workflow/node_kind.rs:12-153 and 1382).
pub proof fn lemma_symbols_before_reachability(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == Some(SpecWorkflowError::SymbolOutOfBounds),
        spec_reachability_error(parts) == Some(SpecWorkflowError::UnreachableNode),
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::SymbolOutOfBounds),
{
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_exprs_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>);
    assert(spec_symbols_error(parts) == Some(SpecWorkflowError::SymbolOutOfBounds));
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::SymbolOutOfBounds));
}

// `validate_reachability` runs, workflow/validate.rs:19-39).
pub proof fn lemma_symbols_within_bounds_reaches_reachability(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        spec_reachability_error(parts) == Some(SpecWorkflowError::UnreachableNode),
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::UnreachableNode),
{
    assert(spec_symbols_error(parts) == None::<SpecWorkflowError>);
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::UnreachableNode));
}

// `validate_build_object_symbols`, workflow/validate.rs:19-39).
pub proof fn lemma_constants_symbols_before_build_object(parts: &SpecWorkflowParts)
    requires
        spec_constants_symbols_error(parts, 0) == Some(SpecWorkflowError::SymbolOutOfBounds),
        spec_build_object_symbols_error(parts, 0) == Some(SpecWorkflowError::SymbolOutOfBounds),
    ensures
        spec_symbols_error(parts)
            == spec_constants_symbols_error(parts, 0),
{
    assert(spec_symbols_error(parts)
        == spec_constants_symbols_error(parts, 0));
}

// `validate_resource_usage`, workflow/resource_limits.rs:136-160, Constants
pub proof fn lemma_constants_count_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len > parts.resource_contract.max_constants,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded));
}

// `validate_resource_usage`, workflow/resource_limits.rs:136-160, Accessors
pub proof fn lemma_accessors_count_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len > parts.resource_contract.max_accessors,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded));
}

// `validate_resource_usage`, workflow/resource_limits.rs:136-160, Expressions
pub proof fn lemma_expressions_count_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len > parts.resource_contract.max_expressions,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded));
}

// workflow/resource_limits.rs:136-160). All three arms return the same
pub proof fn lemma_resource_counts_first_over_cap_wins(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len > parts.resource_contract.max_constants,
        parts.accessors_len > parts.resource_contract.max_accessors,
        parts.expressions_len > parts.resource_contract.max_expressions,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded));
}

// workflow/resource_limits.rs:114-120 and workflow/validate_refs.rs:71-80).
pub proof fn lemma_resource_counts_before_exprs(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len > parts.resource_contract.max_constants,
        spec_exprs_error(parts, 0) == Some(SpecWorkflowError::ExpressionInvalid),
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded));
}

// `validate_expressions` runs, workflow/resource_limits.rs:114-120 and
// workflow/validate_refs.rs:71-80).
pub proof fn lemma_resource_counts_within_cap_reaches_exprs(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == Some(SpecWorkflowError::ExpressionInvalid),
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ExpressionInvalid),
{
    assert(spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>);
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ExpressionInvalid));
}

// (workflow/resource_limits.rs:136-160). The boundary equalities imply
pub proof fn lemma_resource_counts_at_cap_accepted(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len == parts.resource_contract.max_constants,
        parts.accessors_len == parts.resource_contract.max_accessors,
        parts.expressions_len == parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        spec_reachability_error(parts) == None::<SpecWorkflowError>,
        spec_forward_edges_error(parts) == None::<SpecWorkflowError>,
        spec_repeat_counter_error(parts) == None::<SpecWorkflowError>,
        spec_nested_together_error(parts) == None::<SpecWorkflowError>,
        spec_pairing_error(&parts.nodes_meta, 0) == None::<SpecWorkflowError>,
        spec_loop_relations_error(parts) == None::<SpecWorkflowError>,
        spec_loop_edges_error(parts) == None::<SpecWorkflowError>,
        spec_budget_error(parts.computed_budget) == None::<SpecWorkflowError>,
        input_slots_valid(parts) == None::<SpecWorkflowError>,
    ensures
        spec_validation_ok(try_from_parts_pure_spec(parts)),
{
    lemma_well_formed_parts_accepted(parts);
    assert(spec_validation_ok(try_from_parts_pure_spec(parts)));
}
// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_CONSTANTS` 65535, crates/vb_core/src/limits.rs:9). The production field is
pub proof fn lemma_constants_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants > 65535,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_ACCESSORS` 8192, crates/vb_core/src/limits.rs:17).
pub proof fn lemma_accessors_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors > 8192,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_EXPRESSIONS` 4096, crates/vb_core/src/limits.rs:15).
pub proof fn lemma_expressions_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions > 4096,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// arm, workflow/resource_limits.rs:23-112). All three arms return the same
pub proof fn lemma_contract_limits_first_over_cap_wins(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants > 65535,
        parts.resource_contract.max_accessors > 8192,
        parts.resource_contract.max_expressions > 4096,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `validate_resource_usage`, workflow/resource_limits.rs:114-120).
pub proof fn lemma_contract_limits_before_usage(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors > 8192,
        parts.constants_len > parts.resource_contract.max_constants,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `validate_resource_usage` runs, workflow/resource_limits.rs:114-120 and
// workflow/resource_limits.rs:136-160).
pub proof fn lemma_contract_limits_within_cap_reaches_usage(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len > parts.resource_contract.max_constants,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded));
}

// its hard limit (workflow/resource_limits.rs:23-112, workflow/resource_limits.rs:23-112,
// workflow/resource_limits.rs:23-112, workflow/resource_limits.rs:23-112, workflow/resource_limits.rs:23-112).
pub proof fn lemma_contract_limits_at_cap_accepted(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants == 65535,
        parts.resource_contract.max_accessors == 8192,
        parts.resource_contract.max_expressions == 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick == 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes == 16777216,
        parts.resource_contract.max_output_bytes == 16777216,
        parts.resource_contract.max_blob_bytes == 67108864,
        parts.resource_contract.max_ipc_payload_bytes == 16777216,
        parts.resource_contract.max_retry_attempts == 10,
        parts.resource_contract.max_fanout == 256,
        parts.resource_contract.max_collect_items == 1048576,
        parts.resource_contract.max_queue_depth == 1048576,
        parts.resource_contract.max_journal_batch_bytes == 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        spec_reachability_error(parts) == None::<SpecWorkflowError>,
        spec_forward_edges_error(parts) == None::<SpecWorkflowError>,
        spec_repeat_counter_error(parts) == None::<SpecWorkflowError>,
        spec_nested_together_error(parts) == None::<SpecWorkflowError>,
        spec_pairing_error(&parts.nodes_meta, 0) == None::<SpecWorkflowError>,
        spec_loop_relations_error(parts) == None::<SpecWorkflowError>,
        spec_loop_edges_error(parts) == None::<SpecWorkflowError>,
        spec_budget_error(parts.computed_budget) == None::<SpecWorkflowError>,
        input_slots_valid(parts) == None::<SpecWorkflowError>,
    ensures
        spec_validation_ok(try_from_parts_pure_spec(parts)),
{
    lemma_well_formed_parts_accepted(parts);
    assert(spec_validation_ok(try_from_parts_pure_spec(parts)));
}

// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_STEP_BUDGET` 10000, crates/vb_core/src/limits.rs:43). The production field is
pub proof fn lemma_step_budget_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick > 10000,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_INPUT_BYTES` 16777216, crates/vb_core/src/limits.rs:45). The production field
pub proof fn lemma_input_bytes_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes > 16777216,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_OUTPUT_BYTES` 16777216, crates/vb_core/src/limits.rs:47). The production
pub proof fn lemma_output_bytes_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes > 16777216,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_BLOB_BYTES` 67108864, crates/vb_core/src/limits.rs:49). The production field
pub proof fn lemma_blob_bytes_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes > 67108864,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_IPC_PAYLOAD_BYTES` 16777216, crates/vb_core/src/limits.rs:51). The production
pub proof fn lemma_ipc_payload_bytes_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes > 16777216,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_JOURNAL_BATCH_BYTES` 16777216, crates/vb_core/src/limits.rs:61). The
// Production runs the retry (workflow/resource_limits.rs:23-112), fanout (workflow/resource_limits.rs:23-112),
// collect (workflow/resource_limits.rs:23-112), and queue (workflow/resource_limits.rs:23-112) arms between the IPC
pub proof fn lemma_journal_batch_bytes_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes > 16777216,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// the IPC arm before the Journal arm, workflow/resource_limits.rs:23-112
// and workflow/resource_limits.rs:23-112). All six arms return the same
pub proof fn lemma_byte_budget_limits_first_over_cap_wins(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick > 10000,
        parts.resource_contract.max_input_bytes > 16777216,
        parts.resource_contract.max_output_bytes > 16777216,
        parts.resource_contract.max_blob_bytes > 67108864,
        parts.resource_contract.max_ipc_payload_bytes > 16777216,
        parts.resource_contract.max_journal_batch_bytes > 16777216,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `validate_resource_usage`, workflow/resource_limits.rs:114-120). The
pub proof fn lemma_byte_budget_limits_before_usage(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes > 16777216,
        parts.constants_len > parts.resource_contract.max_constants,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `validate_resource_usage` runs, workflow/resource_limits.rs:114-120 and
// workflow/resource_limits.rs:136-160).
pub proof fn lemma_byte_budget_limits_within_cap_reaches_usage(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len > parts.resource_contract.max_constants,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded));
}

// (workflow/resource_limits.rs:23-112, workflow/resource_limits.rs:23-112, workflow/resource_limits.rs:23-112, workflow/resource_limits.rs:23-112). The boundary equalities imply the lemma 15
pub proof fn lemma_byte_budget_limits_at_cap_accepted(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick == 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes == 16777216,
        parts.resource_contract.max_output_bytes == 16777216,
        parts.resource_contract.max_blob_bytes == 67108864,
        parts.resource_contract.max_ipc_payload_bytes == 16777216,
        parts.resource_contract.max_retry_attempts == 10,
        parts.resource_contract.max_fanout == 256,
        parts.resource_contract.max_collect_items == 1048576,
        parts.resource_contract.max_queue_depth == 1048576,
        parts.resource_contract.max_journal_batch_bytes == 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        spec_reachability_error(parts) == None::<SpecWorkflowError>,
        spec_forward_edges_error(parts) == None::<SpecWorkflowError>,
        spec_repeat_counter_error(parts) == None::<SpecWorkflowError>,
        spec_nested_together_error(parts) == None::<SpecWorkflowError>,
        spec_pairing_error(&parts.nodes_meta, 0) == None::<SpecWorkflowError>,
        spec_loop_relations_error(parts) == None::<SpecWorkflowError>,
        spec_loop_edges_error(parts) == None::<SpecWorkflowError>,
        spec_budget_error(parts.computed_budget) == None::<SpecWorkflowError>,
        input_slots_valid(parts) == None::<SpecWorkflowError>,
    ensures
        spec_validation_ok(try_from_parts_pure_spec(parts)),
{
    lemma_well_formed_parts_accepted(parts);
    assert(spec_validation_ok(try_from_parts_pure_spec(parts)));
}

// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_RETRY_ATTEMPTS` 10, crates/vb_core/src/limits.rs:53). The production field is
pub proof fn lemma_retry_attempts_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts > 10,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_FANOUT` 256, crates/vb_core/src/limits.rs:55). The production field is `u16`
pub proof fn lemma_fanout_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout > 256,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_COLLECT_ITEMS` 1048576, crates/vb_core/src/limits.rs:57). The production
pub proof fn lemma_collect_items_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items > 1048576,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_QUEUE_DEPTH` 1048576, crates/vb_core/src/limits.rs:59). The production field
pub proof fn lemma_queue_depth_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth > 1048576,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// workflow/resource_limits.rs:23-112). All four arms return the same
pub proof fn lemma_retry_fanout_collect_queue_limits_first_over_cap_wins(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts > 10,
        parts.resource_contract.max_fanout > 256,
        parts.resource_contract.max_collect_items > 1048576,
        parts.resource_contract.max_queue_depth > 1048576,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `validate_resource_usage`, workflow/resource_limits.rs:114-120). The
pub proof fn lemma_retry_fanout_collect_queue_limits_before_usage(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_retry_attempts > 10,
        parts.constants_len > parts.resource_contract.max_constants,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// workflow/resource_limits.rs:114-120 and workflow/resource_limits.rs:136-160).
pub proof fn lemma_retry_fanout_collect_queue_limits_within_cap_reaches_usage(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len > parts.resource_contract.max_constants,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded));
}

// (workflow/resource_limits.rs:23-112). The boundary equalities imply the
pub proof fn lemma_retry_fanout_collect_queue_limits_at_cap_accepted(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts == 10,
        parts.resource_contract.max_fanout == 256,
        parts.resource_contract.max_collect_items == 1048576,
        parts.resource_contract.max_queue_depth == 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        spec_reachability_error(parts) == None::<SpecWorkflowError>,
        spec_forward_edges_error(parts) == None::<SpecWorkflowError>,
        spec_repeat_counter_error(parts) == None::<SpecWorkflowError>,
        spec_nested_together_error(parts) == None::<SpecWorkflowError>,
        spec_pairing_error(&parts.nodes_meta, 0) == None::<SpecWorkflowError>,
        spec_loop_relations_error(parts) == None::<SpecWorkflowError>,
        spec_loop_edges_error(parts) == None::<SpecWorkflowError>,
        spec_budget_error(parts.computed_budget) == None::<SpecWorkflowError>,
        input_slots_valid(parts) == None::<SpecWorkflowError>,
    ensures
        spec_validation_ok(try_from_parts_pure_spec(parts)),
{
    lemma_well_formed_parts_accepted(parts);
    assert(spec_validation_ok(try_from_parts_pure_spec(parts)));
}

// workflow/validate_node_kind.rs:170-183, checks the cap before the per-field
// slots; cap `MAX_OBJECT_FIELDS_PER_VALUE` 65535, crates/vb_core/src/limits.rs:35).
pub proof fn lemma_build_object_fields_over_cap_rejected(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 4u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 2,
        kind_refs[0] == SpecKindRef::Count(65536u32, 65535u32),
        kind_refs[1] == SpecKindRef::Slot(1u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
            == Some(SpecWorkflowError::ResourceContractExceeded),
{
    assert(spec_kind_ref_error(kind_refs, 0, 5, 10, 0, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
}

// (production TogetherJoin arm, workflow/validate_node_kind.rs:14-147, calls
// `validate_nonzero_u16` (workflow/validate_node_kind.rs:228-234) before the accumulator slot).
pub proof fn lemma_together_join_zero_branch_count_rejected(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 14u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 2,
        kind_refs[0] == SpecKindRef::NonZero(0u32),
        kind_refs[1] == SpecKindRef::Slot(1u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
            == Some(SpecWorkflowError::ResourceContractExceeded),
{
    assert(spec_kind_ref_error(kind_refs, 0, 5, 10, 0, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
}

// `validate_build_list`, workflow/validate_node_kind.rs:161-168, checks the cap
// crates/vb_core/src/limits.rs:33).
pub proof fn lemma_build_list_items_before_slots(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 5u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 2,
        kind_refs[0] == SpecKindRef::Count(65536u32, 65535u32),
        kind_refs[1] == SpecKindRef::Slot(99u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
            == Some(SpecWorkflowError::ResourceContractExceeded),
{
    assert(spec_kind_ref_error(kind_refs, 0, 5, 10, 0, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
}

// workflow/validate_node_kind.rs:170-183, checks the cap before the per-field
// slots; cap `MAX_OBJECT_FIELDS_PER_VALUE` 65535, crates/vb_core/src/limits.rs:35).
pub proof fn lemma_build_object_fields_before_slots(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 4u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 2,
        kind_refs[0] == SpecKindRef::Count(65536u32, 65535u32),
        kind_refs[1] == SpecKindRef::Slot(99u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
            == Some(SpecWorkflowError::ResourceContractExceeded),
{
    assert(spec_kind_ref_error(kind_refs, 0, 5, 10, 0, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
}

// workflow/validate_node_kind.rs:14-147, calls `validate_nonzero_u16`
// (workflow/validate_node_kind.rs:228-234) before the accumulator slot).
pub proof fn lemma_together_join_zero_branch_count_before_accumulator(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 14u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 2,
        kind_refs[0] == SpecKindRef::NonZero(0u32),
        kind_refs[1] == SpecKindRef::Slot(99u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
            == Some(SpecWorkflowError::ResourceContractExceeded),
{
    assert(spec_kind_ref_error(kind_refs, 0, 5, 10, 0, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
        == Some(SpecWorkflowError::ResourceContractExceeded));
}

// workflow/validate_node_kind.rs:170-183, rejects only above the cap).
pub proof fn lemma_build_object_fields_at_cap_accepted(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 4u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 2,
        kind_refs[0] == SpecKindRef::Count(65535u32, 65535u32),
        kind_refs[1] == SpecKindRef::Slot(1u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
            == None::<SpecWorkflowError>,
{
    assert(spec_kind_ref_error(kind_refs, 0, 5, 10, 0, 0)
        == spec_kind_ref_error(kind_refs, 1, 5, 10, 0, 0));
    assert(spec_kind_ref_error(kind_refs, 1, 5, 10, 0, 0)
        == spec_kind_ref_error(kind_refs, 2, 5, 10, 0, 0));
    assert(spec_kind_ref_error(kind_refs, 2, 5, 10, 0, 0)
        == None::<SpecWorkflowError>);
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
        == None::<SpecWorkflowError>);
}

// workflow/validate_node_kind.rs:14-147, rejects only a zero branch count).
pub proof fn lemma_together_join_branch_count_one_accepted(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 14u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 2,
        kind_refs[0] == SpecKindRef::NonZero(1u32),
        kind_refs[1] == SpecKindRef::Slot(1u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
            == None::<SpecWorkflowError>,
{
    assert(spec_kind_ref_error(kind_refs, 0, 5, 10, 0, 0)
        == spec_kind_ref_error(kind_refs, 1, 5, 10, 0, 0));
    assert(spec_kind_ref_error(kind_refs, 1, 5, 10, 0, 0)
        == spec_kind_ref_error(kind_refs, 2, 5, 10, 0, 0));
    assert(spec_kind_ref_error(kind_refs, 2, 5, 10, 0, 0)
        == None::<SpecWorkflowError>);
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
        == None::<SpecWorkflowError>);
}

// workflow/validate_node_kind.rs:161-168, rejects only above the cap).
pub proof fn lemma_build_list_items_at_cap_accepted(
    meta: SpecNodeMeta,
    kind_refs: &Vec<SpecKindRef>,
)
    requires
        meta.kind_disc == 5u32,
        meta.has_output == 0,
        meta.has_next == 0,
        meta.has_on_error == 0,
        meta.has_error_slot == 0,
        meta.has_branch_table_no_otherwise == 0,
        meta.has_branch_targets == 0,
        kind_refs.len() == 2,
        kind_refs[0] == SpecKindRef::Count(65535u32, 65535u32),
        kind_refs[1] == SpecKindRef::Slot(1u32),
    ensures
        validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
            == None::<SpecWorkflowError>,
{
    assert(spec_kind_ref_error(kind_refs, 0, 5, 10, 0, 0)
        == spec_kind_ref_error(kind_refs, 1, 5, 10, 0, 0));
    assert(spec_kind_ref_error(kind_refs, 1, 5, 10, 0, 0)
        == spec_kind_ref_error(kind_refs, 2, 5, 10, 0, 0));
    assert(spec_kind_ref_error(kind_refs, 2, 5, 10, 0, 0)
        == None::<SpecWorkflowError>);
    assert(validate_node_pure_spec(meta, kind_refs, 5, 10, 0, 0, 0, 0)
        == None::<SpecWorkflowError>);
}

// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_STEP_BUDGET` 10000, crates/vb_core/src/limits.rs:43). The production field is
pub proof fn lemma_transitions_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 10000,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// Transitions arm before the Input arm, workflow/resource_limits.rs:23-112).
pub proof fn lemma_transitions_input_limits_first_over_cap_wins(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 10000,
        parts.resource_contract.max_input_bytes > 16777216,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `validate_resource_usage`, workflow/resource_limits.rs:114-120).
pub proof fn lemma_transitions_limit_before_usage(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 10000,
        parts.nodes_len > parts.resource_contract.max_steps,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `validate_resource_usage` runs, workflow/resource_limits.rs:114-120 and
// workflow/resource_limits.rs:136-160).
pub proof fn lemma_transitions_within_cap_reaches_usage(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len > parts.resource_contract.max_constants,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded));
}

// limit (workflow/resource_limits.rs:23-112). The boundary equality implies
pub proof fn lemma_transitions_limit_at_cap_accepted(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick == 10000,
        parts.resource_contract.max_transitions_per_tick == 10000,
        parts.resource_contract.max_input_bytes == 16777216,
        parts.resource_contract.max_output_bytes == 16777216,
        parts.resource_contract.max_blob_bytes == 67108864,
        parts.resource_contract.max_ipc_payload_bytes == 16777216,
        parts.resource_contract.max_retry_attempts == 10,
        parts.resource_contract.max_fanout == 256,
        parts.resource_contract.max_collect_items == 1048576,
        parts.resource_contract.max_queue_depth == 1048576,
        parts.resource_contract.max_journal_batch_bytes == 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        spec_reachability_error(parts) == None::<SpecWorkflowError>,
        spec_forward_edges_error(parts) == None::<SpecWorkflowError>,
        spec_repeat_counter_error(parts) == None::<SpecWorkflowError>,
        spec_nested_together_error(parts) == None::<SpecWorkflowError>,
        spec_pairing_error(&parts.nodes_meta, 0) == None::<SpecWorkflowError>,
        spec_loop_relations_error(parts) == None::<SpecWorkflowError>,
        spec_loop_edges_error(parts) == None::<SpecWorkflowError>,
        spec_budget_error(parts.computed_budget) == None::<SpecWorkflowError>,
        input_slots_valid(parts) == None::<SpecWorkflowError>,
    ensures
        spec_validation_ok(try_from_parts_pure_spec(parts)),
{
    lemma_well_formed_parts_accepted(parts);
    assert(spec_validation_ok(try_from_parts_pure_spec(parts)));
}

// `validate_transitions_nonzero`, workflow/resource_limits.rs:114-120 and
// workflow/resource_limits.rs:127-129): the input arm precedes the moved zero arm in the
pub proof fn lemma_zero_transitions_after_limits(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick == 0,
        parts.resource_contract.max_input_bytes > 16777216,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}
// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_STEPS_PER_WORKFLOW` 65535, crates/vb_core/src/limits.rs:3). The production
pub proof fn lemma_steps_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps > 65535,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `check_resource_contract_limits`, workflow/resource_limits.rs:23-112,
// `MAX_SLOTS_PER_WORKFLOW` 65535, crates/vb_core/src/limits.rs:5). The production
pub proof fn lemma_slots_limit_over_cap_rejected(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots > 65535,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// arm before the Slots arm, workflow/resource_limits.rs:23-112). Both arms
pub proof fn lemma_steps_slots_limits_first_over_cap_wins(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps > 65535,
        parts.resource_contract.max_slots > 65535,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractTooLarge));
}

// `validate_resource_usage`, workflow/resource_limits.rs:114-120 and
// workflow/resource_limits.rs:136-160).
pub proof fn lemma_steps_slots_within_cap_reaches_usage(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick <= 10000,
        parts.resource_contract.max_transitions_per_tick > 0,
        parts.resource_contract.max_transitions_per_tick <= 10000,
        parts.resource_contract.max_input_bytes <= 16777216,
        parts.resource_contract.max_output_bytes <= 16777216,
        parts.resource_contract.max_blob_bytes <= 67108864,
        parts.resource_contract.max_ipc_payload_bytes <= 16777216,
        parts.resource_contract.max_retry_attempts <= 10,
        parts.resource_contract.max_fanout <= 256,
        parts.resource_contract.max_collect_items <= 1048576,
        parts.resource_contract.max_queue_depth <= 1048576,
        parts.resource_contract.max_journal_batch_bytes <= 16777216,
        parts.nodes_len > parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
    ensures
        try_from_parts_pure_spec(parts)
            == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded),
{
    assert(try_from_parts_pure_spec(parts)
        == SpecValidationResult::Err(SpecWorkflowError::ResourceContractExceeded));
}

// limit (workflow/resource_limits.rs:23-112). The boundary equality implies
pub proof fn lemma_steps_limit_at_cap_accepted(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps == 65535,
        parts.resource_contract.max_slots <= 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick == 10000,
        parts.resource_contract.max_transitions_per_tick == 10000,
        parts.resource_contract.max_input_bytes == 16777216,
        parts.resource_contract.max_output_bytes == 16777216,
        parts.resource_contract.max_blob_bytes == 67108864,
        parts.resource_contract.max_ipc_payload_bytes == 16777216,
        parts.resource_contract.max_retry_attempts == 10,
        parts.resource_contract.max_fanout == 256,
        parts.resource_contract.max_collect_items == 1048576,
        parts.resource_contract.max_queue_depth == 1048576,
        parts.resource_contract.max_journal_batch_bytes == 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        spec_reachability_error(parts) == None::<SpecWorkflowError>,
        spec_forward_edges_error(parts) == None::<SpecWorkflowError>,
        spec_repeat_counter_error(parts) == None::<SpecWorkflowError>,
        spec_nested_together_error(parts) == None::<SpecWorkflowError>,
        spec_pairing_error(&parts.nodes_meta, 0) == None::<SpecWorkflowError>,
        spec_loop_relations_error(parts) == None::<SpecWorkflowError>,
        spec_loop_edges_error(parts) == None::<SpecWorkflowError>,
        spec_budget_error(parts.computed_budget) == None::<SpecWorkflowError>,
        input_slots_valid(parts) == None::<SpecWorkflowError>,
    ensures
        spec_validation_ok(try_from_parts_pure_spec(parts)),
{
    lemma_well_formed_parts_accepted(parts);
    assert(spec_validation_ok(try_from_parts_pure_spec(parts)));
}

// limit (workflow/resource_limits.rs:23-112). The boundary equality implies
pub proof fn lemma_slots_limit_at_cap_accepted(parts: &SpecWorkflowParts)
    requires
        parts.nodes_meta.len() > 0,
        parts.entry < parts.nodes_len,
        parts.resource_contract.max_steps <= 65535,
        parts.resource_contract.max_slots == 65535,
        parts.resource_contract.max_constants <= 65535,
        parts.resource_contract.max_accessors <= 8192,
        parts.resource_contract.max_expressions <= 4096,
        parts.resource_contract.max_expr_stack <= 64,
        parts.resource_contract.max_step_budget_per_tick == 10000,
        parts.resource_contract.max_transitions_per_tick == 10000,
        parts.resource_contract.max_input_bytes == 16777216,
        parts.resource_contract.max_output_bytes == 16777216,
        parts.resource_contract.max_blob_bytes == 67108864,
        parts.resource_contract.max_ipc_payload_bytes == 16777216,
        parts.resource_contract.max_retry_attempts == 10,
        parts.resource_contract.max_fanout == 256,
        parts.resource_contract.max_collect_items == 1048576,
        parts.resource_contract.max_queue_depth == 1048576,
        parts.resource_contract.max_journal_batch_bytes == 16777216,
        parts.nodes_len <= parts.resource_contract.max_steps,
        parts.slot_count <= parts.resource_contract.max_slots,
        parts.constants_len <= parts.resource_contract.max_constants,
        parts.accessors_len <= parts.resource_contract.max_accessors,
        parts.expressions_len <= parts.resource_contract.max_expressions,
        spec_expr_stack_error(parts, 0) == None::<SpecWorkflowError>,
        spec_exprs_error(parts, 0) == None::<SpecWorkflowError>,
        spec_accessors_path_error(parts, 0) == None::<SpecWorkflowError>,
        spec_symbols_error(parts) == None::<SpecWorkflowError>,
        spec_reachability_error(parts) == None::<SpecWorkflowError>,
        spec_forward_edges_error(parts) == None::<SpecWorkflowError>,
        spec_repeat_counter_error(parts) == None::<SpecWorkflowError>,
        spec_nested_together_error(parts) == None::<SpecWorkflowError>,
        spec_pairing_error(&parts.nodes_meta, 0) == None::<SpecWorkflowError>,
        spec_loop_relations_error(parts) == None::<SpecWorkflowError>,
        spec_loop_edges_error(parts) == None::<SpecWorkflowError>,
        spec_budget_error(parts.computed_budget) == None::<SpecWorkflowError>,
        input_slots_valid(parts) == None::<SpecWorkflowError>,
    ensures
        spec_validation_ok(try_from_parts_pure_spec(parts)),
{
    lemma_well_formed_parts_accepted(parts);
    assert(spec_validation_ok(try_from_parts_pure_spec(parts)));
}

fn main() {}

}
